use crate::{
    config::*,
    library::{self, Cursor, Ledger},
    platform, update,
};
use anyhow::{Result, ensure};
use chrono::{Local, Timelike};
use serde::{Deserialize, Serialize};
use std::{fs, path::PathBuf, process::Child, thread, time::Duration};

#[derive(Serialize, Deserialize, Default, Clone)]
#[serde(default)]
pub struct Status {
    pub checked: i64,
    pub message: String,
    pub display: String,
    pub phase: String,
    pub due: i64,
    pub sync_day: String,
    pub last_try: i64,
    pub battery: bool,
    pub revision: u128,
}
pub fn paused() -> bool {
    root().join("paused").is_file()
}
pub fn toggle() -> Result<()> {
    ensure!(Plan::load().is_some(), "Daily downloads are off");
    if paused() {
        fs::remove_file(root().join("paused"))?;
    } else {
        write(&root().join("paused"), b"paused")?;
    }
    Ok(())
}
pub fn status() -> Status {
    get("service-v2.json")
}
fn phase(p: &Plan, hour: u32) -> String {
    let part = if !p.scheduled {
        "all"
    } else if (p.morning..p.evening).contains(&hour) {
        "day"
    } else {
        "night"
    };
    let source = p.source_at(hour);
    format!(
        "{}-{part}-{source:?}-{:?}-{}-{}-{}-{}",
        if source == Source::Today || p.scheduled {
            today().to_string()
        } else {
            String::new()
        },
        p.order,
        p.custom_days,
        p.folder.display(),
        p.quality,
        p.different
    )
}
fn needs_sync(s: &Status, t: i64) -> bool {
    s.checked == 0 || t - s.checked >= 3600 || t < s.checked || s.sync_day != today().to_string()
}
fn run_due(p: &Plan, s: &Status, hour: u32, t: i64) -> bool {
    needs_sync(s, t)
        || s.phase != phase(p, hour)
        || p.set_desktop && s.due <= t
        || s.revision != stamp(&root().join("daily.json"))
        || (p.auto_update && t - get::<update::Update>("update.json").checked >= 86400)
}
struct Marker(&'static str);
impl Marker {
    fn create(name: &'static str) -> Result<Self> {
        write(
            &root().join(name),
            std::process::id().to_string().as_bytes(),
        )?;
        Ok(Self(name))
    }
}
impl Drop for Marker {
    fn drop(&mut self) {
        let _ = fs::remove_file(root().join(self.0));
    }
}
fn stop(child: &mut Option<Child>) {
    if let Some(mut c) = child.take() {
        let _ = c.kill();
        let _ = c.wait();
    }
}
fn finished(child: &mut Option<Child>) -> bool {
    if child
        .as_mut()
        .is_some_and(|c| c.try_wait().ok().flatten().is_some())
    {
        *child = None;
        true
    } else {
        false
    }
}
// Only the timer stays resident. A separate short-lived process owns the HTTP
// pool, JPEG buffers and directory listings. No window or renderer is initialized here.
pub fn background() -> Result<()> {
    if Plan::load().is_none() {
        return Ok(());
    }
    let Ok(_lease) = lock("daily.lock") else {
        return Ok(());
    };
    let _pid = Marker::create("timer.pid")?;
    let mut job = None;
    let mut tray = None;
    let mut retry = 0;
    let mut tray_retry = 0;
    let mut check = 0;
    let mut on_battery = false;
    let mut revision = 0;
    let mut was_paused = false;
    while let Some(p) = Plan::load() {
        let t = now();
        let config = stamp(&root().join("daily.json"));
        if config != revision {
            check = 0;
            retry = 0;
            tray_retry = 0;
            revision = config;
        }
        if finished(&mut tray) {
            tray_retry = t + 300;
        }
        if p.tray && tray.is_none() && t >= tray_retry {
            tray = platform::job_command("--tray").ok();
            tray_retry = t + 300;
        }
        if !p.tray {
            stop(&mut tray);
        }
        if t >= check || check > t + 30 {
            on_battery = p.battery && platform::battery();
            check = t + 30;
        }
        let hold = paused() || on_battery;
        let _ = finished(&mut job);
        if hold != was_paused {
            let mut s = status();
            s.battery = on_battery;
            put("service-v2.json", &s)?;
            was_paused = hold;
            retry = 0;
        }
        if !hold
            && job.is_none()
            && (t >= retry || retry > t + 60)
            && run_due(&p, &status(), Local::now().hour(), t)
        {
            job = Some(platform::job_command("--job")?);
            retry = t + 10;
        }
        thread::sleep(Duration::from_secs(2));
    }
    stop(&mut tray);
    // Let an in-progress HTTP transfer discard its temporary file on cancellation.
    for _ in 0..30 {
        if job.is_none() || finished(&mut job) {
            break;
        }
        thread::sleep(Duration::from_secs(1))
    }
    stop(&mut job);
    for file in ["task.pid", "tray.pid", "paused"] {
        let _ = fs::remove_file(root().join(file));
    }
    Ok(())
}
pub fn tray() -> Result<()> {
    ensure!(Plan::load().is_some_and(|p| p.tray), "Tray is off");
    let _lease = lock("tray.lock")?;
    let _pid = Marker::create("tray.pid")?;
    platform::tray()
}
pub fn job() -> Result<()> {
    let Some(p) = Plan::load() else { return Ok(()) };
    let _lease = lock("job.lock")?;
    let _pid = Marker::create("task.pid")?;
    let active =
        || !paused() && Plan::load().as_ref() == Some(&p) && (!p.battery || !platform::battery());
    if !active() {
        return Ok(());
    }
    let mut s = status();
    let t = now();
    let hour = Local::now().hour();
    let current_phase = phase(&p, hour);
    let revision = stamp(&root().join("daily.json"));
    let changed = s.revision != revision;
    s.last_try = t;
    s.revision = revision;
    s.battery = false;
    let mut ledger = Ledger::load()?;
    let refresh = needs_sync(&s, t) || changed;
    if refresh {
        s.message = match ledger.sync(&p, &active) {
            Ok(m) => m,
            Err(e) => format!("Check failed · {e}"),
        };
        s.checked = t;
        s.sync_day = today().to_string();
    }
    if !active() {
        return Ok(());
    }
    if p.set_desktop && (s.phase != current_phase || s.due <= t || changed || refresh) {
        let prior: Cursor = get("display-v2.json");
        let elapsed = now() - prior.time;
        let interval = p.rotation_minutes.map(|m| i64::from(m) * 60);
        if prior.phase != current_phase
            || prior.time == 0
            || interval.is_some_and(|v| elapsed >= v || elapsed < 0)
            || changed
        {
            let result =
                library::rotate(&p, &ledger, 0, &current_phase, p.source_at(hour), &active);
            s.display = match result {
                Ok(Some(f)) => format!("Showing {}", file_name(&f)),
                Ok(None) if prior.phase == current_phase => s.display,
                Ok(None) => "Waiting for eligible photos".into(),
                Err(e) => format!("Desktop · {e}"),
            };
        }
        let last: Cursor = get("display-v2.json");
        s.due = if s.display.starts_with("Desktop ·") {
            now() + 300
        } else if let Some(interval) = interval {
            if last.time + interval > now() {
                last.time + interval
            } else {
                now() + interval
            }
        } else {
            now() + 3600
        };
    }
    if !p.set_desktop {
        s.display.clear();
    }
    s.phase = current_phase;
    if active() {
        put("service-v2.json", &s)?;
    }
    if p.auto_update && active() && now() - get::<update::Update>("update.json").checked >= 86400 {
        let _ = update::run();
    }
    Ok(())
}
fn file_name(path: &std::path::Path) -> String {
    path.file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}
pub fn step(direction: i32) -> Result<PathBuf> {
    if let Some(p) = Plan::load().filter(|p| p.set_desktop) {
        let h = Local::now().hour();
        let source = p.source_at(h);
        if let Some(file) = library::rotate(
            &p,
            &Ledger::load()?,
            direction,
            &phase(&p, h),
            source,
            &|| true,
        )? {
            let mut s = status();
            s.display = format!("Showing {}", file_name(&file));
            s.due = now() + i64::from(p.rotation_minutes.unwrap_or(60)) * 60;
            put("service-v2.json", &s)?;
            return Ok(file);
        }
        anyhow::bail!("No eligible photos for the selected rotation");
    }
    let prefs = Preferences::load();
    let path = if direction > 0 {
        library::next_bing(&prefs, "all", today())?.0
    } else {
        let plan = Plan {
            source: Source::Folder,
            folder: prefs.folder,
            rotation_minutes: Some(60),
            ..Plan::default()
        };
        return library::rotate(
            &plan,
            &Ledger::default(),
            direction,
            "manual",
            Source::Folder,
            &|| true,
        )?
        .ok_or_else(|| anyhow::anyhow!("No local wallpaper"));
    };
    platform::apply(std::slice::from_ref(&path))?;
    Ok(path)
}
