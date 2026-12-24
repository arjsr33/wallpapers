// One per-user OS alarm, shared by downloads, desktop changes and updates.
// A generation number makes callbacks from superseded alarms harmless.
use crate::{config::*, platform, worker};
use anyhow::{Context, Result, ensure};
use chrono::{DateTime, Local, TimeZone, Timelike};
use serde::{Deserialize, Serialize};
use std::{fs, time::SystemTime};

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub struct Wake {
    pub at: i64,
    pub token: u64,
}
pub fn pending() -> Option<Wake> {
    read(&root().join("next-wake.json")).ok()
}

// Older tickets have no owner. The matching login command is the fallback
// for those installations. Keep Wake's on-disk fields compatible with 2.2.
#[derive(Serialize, Deserialize)]
pub(crate) struct Registration {
    #[serde(flatten)]
    pub wake: Wake,
    #[serde(default)]
    pub executable: Option<std::path::PathBuf>,
}

// Walk the real local timeline. This also finds the first valid minute after
// a skipped local hour, without assuming that every day is 86,400 seconds.
fn next_boundary<T: TimeZone>(p: &Plan, start: &DateTime<T>) -> i64 {
    let initial = start.date_naive();
    let phase = |h| (p.morning..p.evening).contains(&h);
    let current = phase(start.hour());
    let tz = start.timezone();
    let minute = start.timestamp().div_euclid(60);
    for i in 1..=26 * 60 {
        let time = (minute + i) * 60;
        let Some(local) = tz.timestamp_opt(time, 0).single() else {
            break;
        };
        if local.date_naive() != initial
            || (p.set_desktop && p.scheduled && current != phase(local.hour()))
        {
            return time;
        }
    }
    start.timestamp() + 3600
}

pub fn next<T: TimeZone>(
    p: &Plan,
    s: &worker::Status,
    clock: DateTime<T>,
    update_checked: i64,
) -> i64 {
    let t = clock.timestamp();
    let boundary = next_boundary(p, &clock);
    if s.battery {
        return boundary.min(t + 1800);
    }
    if s.checked == 0 || s.sync_day != clock.date_naive().to_string() || s.checked > t {
        return t;
    }
    let mut at = boundary;
    if s.feed_due > 0 {
        at = at.min(s.feed_due);
    }
    if s.retry_sync {
        at = at.min(s.checked.saturating_add(3600));
    }
    if p.set_desktop && s.due > 0 {
        at = at.min(s.due);
    }
    if p.auto_update {
        at = at.min(update_checked.saturating_add(86400));
    }
    at.max(t)
}

pub fn next_local(p: &Plan, s: &worker::Status) -> i64 {
    let checked = if p.auto_update {
        get::<crate::update::Update>("update.json").checked
    } else {
        0
    };
    next(p, s, Local::now(), checked)
}

// This lock is held only while changing the alarm, never during network I/O.
pub fn guard() -> Result<fs::File> {
    fs::create_dir_all(root())?;
    let f = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(root().join("schedule.lock"))?;
    f.lock()?;
    Ok(f)
}

pub fn arm(at: i64) -> Result<()> {
    let registration = read::<Registration>(&root().join("next-wake.json")).ok();
    let prior = registration.as_ref().map(|r| r.wake);
    let mut token = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)?
        .as_nanos() as u64;
    if token == 0 || Some(token) == prior.map(|w| w.token) {
        token = prior.map_or(1, |w| w.token.wrapping_add(1)).max(1);
    }
    let alarm = Wake {
        at: at.max(now() + 5),
        token,
    };
    // Write the ticket before registering, so a fast callback can see it.
    put(
        "next-wake.json",
        &Registration {
            wake: alarm,
            executable: Some(std::env::current_exe()?),
        },
    )?;
    if let Err(e) = install(alarm) {
        if let Some(old) = registration {
            put("next-wake.json", &old)?;
        } else {
            let _ = fs::remove_file(root().join("next-wake.json"));
        }
        return Err(e);
    }
    // schtasks replaces one fixed task in place. Linux transient timers
    // need a distinct name while the previous service is still finishing.
    #[cfg(target_os = "linux")]
    if let Some(old) = prior
        && old.token != alarm.token
    {
        let _ = cancel(old);
    }
    let _ = fs::remove_file(root().join("schedule-error.txt"));
    Ok(())
}
pub fn clear() -> Result<()> {
    if let Some(wake) = pending() {
        cancel(wake)?;
        fs::remove_file(root().join("next-wake.json"))?;
    }
    let _ = fs::remove_file(root().join("schedule-error.txt"));
    Ok(())
}

#[cfg(target_os = "linux")]
fn install(w: Wake) -> Result<()> {
    let mut cmd = platform::command("systemd-run");
    cmd.args([
        "--user",
        "--quiet",
        "--collect",
        "--timer-property=AccuracySec=1s",
        "--timer-property=RemainAfterElapse=no",
        "--timer-property=PartOf=graphical-session.target",
        "--property=PartOf=graphical-session.target",
    ])
    .arg(format!("--unit=wallpapers-{}", w.token))
    .arg(format!("--on-calendar=@{}", w.at));
    // Carry only the session and profile settings needed to reach this
    // user's desktop. No shell command, environment dump or login password.
    for name in [
        "HOME",
        "XDG_CONFIG_HOME",
        "XDG_DATA_HOME",
        "XDG_CURRENT_DESKTOP",
        "XDG_SESSION_TYPE",
        "DESKTOP_SESSION",
        "DBUS_SESSION_BUS_ADDRESS",
        "DISPLAY",
        "WAYLAND_DISPLAY",
        "XAUTHORITY",
        "GSETTINGS_BACKEND",
    ] {
        if let Some(value) = std::env::var_os(name) {
            let mut arg = std::ffi::OsString::from(format!("--setenv={name}="));
            arg.push(value);
            cmd.arg(arg);
        }
    }
    let output = cmd
        .arg("--")
        .arg(std::env::current_exe()?)
        .arg("--wake")
        .arg(w.token.to_string())
        .output()
        .context("Daily scheduling requires systemd-run and a user session")?;
    ensure!(
        output.status.success(),
        "Cannot schedule Daily. Check the systemd user session. {}",
        String::from_utf8_lossy(&output.stderr).trim()
    );
    Ok(())
}
#[cfg(target_os = "linux")]
fn cancel(w: Wake) -> Result<()> {
    let name = format!("wallpapers-{}.timer", w.token);
    let output = platform::command("systemctl")
        .args(["--user", "stop", &name])
        .output()?;
    if !output.status.success() {
        // A fired or logged-out transient timer has already disappeared.
        let check = platform::command("systemctl")
            .args(["--user", "show", "-p", "LoadState", "--value", &name])
            .output()?;
        ensure!(
            check.stdout.trim_ascii() == b"not-found",
            "Could not clear the Daily timer. {}",
            String::from_utf8_lossy(&output.stderr).trim()
        );
    }
    Ok(())
}

#[cfg(any(windows, test))]
fn task_xml(w: Wake, exe: &str, sid: &str) -> Result<String> {
    use chrono::{SecondsFormat, Utc};
    let time = |t| {
        DateTime::<Utc>::from_timestamp(t, 0)
            .map(|v| v.to_rfc3339_opts(SecondsFormat::Secs, true))
            .context("Invalid scheduled time")
    };
    let start = time(w.at)?;
    let end = time(w.at + 7 * 86400)?;
    ensure!(
        sid.starts_with("S-1-") && sid[4..].bytes().all(|b| b.is_ascii_digit() || b == b'-'),
        "Invalid Windows account identifier"
    );
    let path = exe
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;");
    let token = w.token;
    Ok(format!(
        r#"<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <Triggers><TimeTrigger><StartBoundary>{start}</StartBoundary><EndBoundary>{end}</EndBoundary><Enabled>true</Enabled></TimeTrigger></Triggers>
  <Principals><Principal id="User"><UserId>{sid}</UserId><LogonType>InteractiveToken</LogonType><RunLevel>LeastPrivilege</RunLevel></Principal></Principals>
  <Settings>
    <MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>
    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries><StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>
    <StartWhenAvailable>true</StartWhenAvailable><WakeToRun>false</WakeToRun><ExecutionTimeLimit>PT30M</ExecutionTimeLimit>
  </Settings>
  <Actions Context="User"><Exec><Command>{path}</Command><Arguments>--wake {token}</Arguments></Exec></Actions>
</Task>"#
    ))
}
#[cfg(windows)]
fn task_name() -> String {
    use sha2::{Digest, Sha256};
    let hash = Sha256::digest(root().as_os_str().as_encoded_bytes());
    format!(
        "Wallpapers-{:x}",
        u64::from_le_bytes(hash[..8].try_into().unwrap())
    )
}
#[cfg(windows)]
fn install(w: Wake) -> Result<()> {
    use std::io::Write;
    let out = platform::command("whoami.exe")
        .args(["/user", "/fo", "csv", "/nh"])
        .output()?;
    let output = String::from_utf8_lossy(&out.stdout);
    let sid = output
        .trim()
        .rsplit(',')
        .next()
        .unwrap_or("")
        .trim_matches('"');
    let xml = task_xml(w, &std::env::current_exe()?.to_string_lossy(), sid)?;
    let bytes = std::iter::once(0xfeffu16)
        .chain(xml.encode_utf16())
        .flat_map(u16::to_le_bytes)
        .collect::<Vec<_>>();
    let mut temp = tempfile::Builder::new()
        .suffix(".xml")
        .tempfile_in(root())?;
    temp.write_all(&bytes)?;
    let file = temp.into_temp_path();
    let output = platform::command("schtasks.exe")
        .args(["/Create", "/F", "/TN", &task_name(), "/XML"])
        .arg(&file)
        .output()
        .context("Cannot reach Windows Task Scheduler")?;
    ensure!(
        output.status.success(),
        "Cannot schedule Daily. {}",
        String::from_utf8_lossy(&output.stderr).trim()
    );
    Ok(())
}
#[cfg(windows)]
fn cancel(_: Wake) -> Result<()> {
    let name = task_name();
    let out = platform::command("schtasks.exe")
        .args(["/Delete", "/F", "/TN", &name])
        .output()?;
    if !out.status.success() {
        let query = platform::command("schtasks.exe")
            .args(["/Query", "/TN", &name])
            .output()?;
        ensure!(
            !query.status.success(),
            "Could not remove Daily task. {}",
            String::from_utf8_lossy(&out.stderr).trim()
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;
    fn start() -> DateTime<Utc> {
        Utc.with_ymd_and_hms(2026, 12, 21, 17, 12, 37).unwrap()
    }
    fn complete() -> worker::Status {
        worker::Status {
            checked: start().timestamp() - 90,
            sync_day: "2026-12-21".into(),
            ..Default::default()
        }
    }
    #[test]
    fn downloads_only_wait_for_local_midnight() {
        let p = Plan {
            enabled: true,
            ..Plan::default()
        };
        let mut s = complete();
        s.due = start().timestamp() + 20; // stale desktop state is ignored
        let midnight = Utc
            .with_ymd_and_hms(2026, 12, 22, 0, 0, 0)
            .unwrap()
            .timestamp();
        assert_eq!(next(&p, &s, start(), 0), midnight);
        s.feed_due = s.checked + 1800;
        assert_eq!(next(&p, &s, start(), 0), s.feed_due);
        s.feed_due = 0;
        s.retry_sync = true;
        assert_eq!(next(&p, &s, start(), 0), s.checked + 3600);
        s.sync_day = "2026-12-20".into();
        assert_eq!(next(&p, &s, start(), 0), start().timestamp());
    }
    #[test]
    fn one_alarm_uses_earliest_action() {
        let p = Plan {
            enabled: true,
            set_desktop: true,
            scheduled: true,
            evening: 19,
            rotation_minutes: Some(10),
            auto_update: true,
            ..Plan::default()
        };
        let mut s = complete();
        let t = start().timestamp();
        s.due = t + 300;
        assert_eq!(next(&p, &s, start(), t), t + 300);
        assert_eq!(next(&p, &s, start(), t - 86400 + 60), t + 60);
        s.due = t - 1;
        assert_eq!(next(&p, &s, start(), t), t);
        s.due = 0;
        assert_eq!(
            next(&p, &s, start(), t),
            Utc.with_ymd_and_hms(2026, 12, 21, 19, 0, 0)
                .unwrap()
                .timestamp()
        );
        s.battery = true;
        assert_eq!(next(&p, &s, start(), t), t + 1800);
    }
    #[test]
    fn fractional_timezone_preserves_local_midnight() {
        let t = start().with_timezone(&chrono::FixedOffset::east_opt(19800).unwrap());
        assert_eq!(
            next_boundary(&Plan::default(), &t),
            Utc.with_ymd_and_hms(2026, 12, 21, 18, 30, 0)
                .unwrap()
                .timestamp()
        );
    }
    #[test]
    fn windows_alarm_is_one_shot_and_uses_interactive_user() {
        let w = Wake {
            at: start().timestamp(),
            token: 97,
        };
        let xml = task_xml(w, r"C:\test & tools\Wallpaper.exe", "S-1-5-21-123").unwrap();
        assert!(xml.contains("test &amp; tools"));
        assert!(xml.contains("<Arguments>--wake 97</Arguments>"));
        assert!(xml.contains("2026-12-21T17:12:37Z"));
        assert!(xml.contains("InteractiveToken") && xml.contains("LeastPrivilege"));
        assert!(xml.contains("EndBoundary") && xml.contains("<StartWhenAvailable>true"));
        assert!(!xml.contains("Repetition"));
        assert!(task_xml(w, "a", "bad-id").is_err());
    }
}
