use crate::{
    config::*,
    library::{self, Cursor, Ledger},
    platform, schedule, update,
};
use anyhow::{Result, ensure};
use chrono::{Local, Timelike};
use serde::{Deserialize, Serialize};
use std::{fs, path::PathBuf};

#[derive(Serialize, Deserialize, Default, Clone)]
#[serde(default)]
pub struct Status {
    pub checked: i64,
    pub message: String,
    pub display: String,
    pub phase: String,
    pub due: i64,
    pub sync_day: String,
    pub retry_sync: bool,
    pub feed_due: i64,
    pub last_try: i64,
    pub battery: bool,
    pub revision: u128,
}
pub fn paused() -> bool {
    root().join("paused").is_file()
}
pub fn toggle() -> Result<()> {
    let _guard = schedule::guard()?;
    ensure!(Plan::load().is_some(), "Daily downloads are off");
    if paused() {
        schedule::arm(now())?;
        fs::remove_file(root().join("paused"))?;
    } else {
        write(&root().join("paused"), b"paused")?;
        schedule::clear()?;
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
        "{}-{part}-{source:?}-{:?}-{}-{}-{}-{}-{:?}-{}",
        if source == Source::Today || p.scheduled {
            today().to_string()
        } else {
            String::new()
        },
        p.order,
        p.custom_days,
        p.folder.display(),
        p.quality,
        p.different,
        p.feeds,
        p.include_subfolders
    )
}
fn needs_sync(s: &Status, t: i64) -> bool {
    s.checked == 0
        || (s.feed_due > 0 && s.feed_due <= t)
        || (s.retry_sync && t.saturating_sub(s.checked) >= 3600)
        || t < s.checked
        || s.sync_day != today().to_string()
}
fn run_due(p: &Plan, s: &Status, hour: u32, t: i64) -> bool {
    needs_sync(s, t)
        || p.set_desktop && (s.phase != phase(p, hour) || (s.due > 0 && s.due <= t))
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
// The sign-in entry restores the alarm after a restart. Scheduled launches
// perform work in this same process and exit after arming the next event.
pub fn background() -> Result<()> {
    let Some(p) = Plan::load() else { return Ok(()) };
    if p.tray {
        start_tray()?;
    }
    scheduled(None, schedule::pending().is_none_or(|w| w.at <= now()))
}
pub fn start_tray() -> Result<()> {
    if platform::worker_ram("tray.pid").is_none() {
        platform::launch("--tray")?;
    }
    Ok(())
}
pub fn wake(token: u64) -> Result<()> {
    if !schedule::pending().is_some_and(|w| w.token == token) {
        return Ok(());
    }
    scheduled(Some(token), true)
}
pub fn tray() -> Result<()> {
    ensure!(Plan::load().is_some_and(|p| p.tray), "Tray is off");
    let Ok(_lease) = lock("tray.lock") else {
        return Ok(());
    };
    let _pid = Marker::create("tray.pid")?;
    platform::tray()
}
pub fn job() -> Result<()> {
    scheduled(None, false)
}

fn scheduled(token: Option<u64>, wait: bool) -> Result<()> {
    if Plan::load().is_none() || paused() {
        return Ok(());
    }
    // Take locks in job -> schedule order. A consumed alarm must wait even
    // for a failed manual change, then revalidate its token. A redundant
    // launch with an outstanding future alarm can exit immediately.
    let _lease = if !wait {
        let Some(file) = try_lock("job.lock")? else {
            return Ok(());
        };
        file
    } else {
        wait_lock("job.lock")?
    };
    let (p, ticket, revision) = {
        let _guard = schedule::guard()?;
        let Some(p) = Plan::load() else { return Ok(()) };
        let ticket = schedule::pending();
        if paused() || token.is_some() && token != ticket.map(|w| w.token) {
            return Ok(());
        }
        (p, ticket, stamp(&root().join("daily.json")))
    };
    let active = || {
        !paused()
            && stamp(&root().join("daily.json")) == revision
            && Plan::load().as_ref() == Some(&p)
    };
    let result = run_once(&p, revision, &active);
    // Recheck after network I/O. A save or pause may have
    // installed a newer alarm while this job was running.
    let _guard = schedule::guard()?;
    if active() && schedule::pending() == ticket {
        let due = match &result {
            Ok(_) => schedule::next_local(&p, &status()),
            Err(_) => now() + 300,
        };
        if let Err(e) = schedule::arm(due) {
            let _ = write(&root().join("schedule-error.txt"), e.to_string().as_bytes());
            return Err(e);
        }
    }
    result
}
fn run_once(p: &Plan, revision: u128, current: &dyn Fn() -> bool) -> Result<()> {
    let _pid = Marker::create("task.pid")?;
    if !current() {
        return Ok(());
    }
    let mut s = status();
    let t = now();
    let hour = Local::now().hour();
    let battery = p.battery && platform::battery();
    if battery != s.battery {
        s.battery = battery;
        put("service-v2.json", &s)?;
    }
    if battery || !run_due(p, &s, hour, t) {
        return Ok(());
    }
    let active = || current() && (!p.battery || !platform::battery());
    let current_phase = phase(p, hour);
    let changed = s.revision != revision;
    s.last_try = t;
    s.revision = revision;
    s.battery = false;
    let refresh = needs_sync(&s, t) || changed;
    // Folder, favorites and rolling-date playlists read the directory directly.
    let mut ledger = if refresh || (p.set_desktop && p.source_at(hour) == Source::Today) {
        Ledger::load()?
    } else {
        Ledger::default()
    };
    if refresh {
        let sync_day = today().to_string();
        (s.message, s.retry_sync, s.feed_due) = match ledger.sync(p, &active) {
            Ok(m) => m,
            Err(e) => (format!("Check failed · {e}"), true, 0),
        };
        s.checked = t;
        s.sync_day = sync_day;
    }
    if !active() {
        return Ok(());
    }
    if p.set_desktop && (s.phase != current_phase || s.due <= t || changed || refresh) {
        let prior: Cursor = get("display-v2.json");
        let elapsed = now() - prior.time;
        let interval = p.rotation_minutes.map(|m| i64::from(m) * 60);
        let missing = !prior.current.as_os_str().is_empty() && !prior.current.is_file();
        if prior.phase != current_phase
            || prior.time == 0
            || missing
            || interval.is_some_and(|v| elapsed >= v || elapsed < 0)
            || changed
        {
            let result = library::rotate(p, &ledger, 0, &current_phase, p.source_at(hour), &active);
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
        } else {
            next_rotation(p, hour, &ledger, &Picks::load(), last.time, now())?
        };
    }
    if !p.set_desktop {
        s.due = 0;
        s.display.clear();
    }
    s.phase = current_phase;
    if active() {
        put("service-v2.json", &s)?;
    }
    if p.auto_update && active() && now() - get::<update::Update>("update.json").checked >= 86400 {
        update::run()?;
    }
    Ok(())
}
// Today's list changes only when another region is downloaded.
// Local collections can also be changed by other programs between jobs.
pub(crate) fn next_rotation(
    p: &Plan,
    hour: u32,
    ledger: &Ledger,
    picks: &Picks,
    last: i64,
    t: i64,
) -> Result<i64> {
    let Some(minutes) = p.rotation_minutes else {
        return Ok(0);
    };
    if p.source_at(hour) == Source::Today
        && library::playlist(p, Source::Today, ledger, picks, today(), 0)?.len() < 2
    {
        return Ok(0);
    }
    let interval = i64::from(minutes) * 60;
    let at = last.saturating_add(interval);
    Ok(if at > t { at } else { t + interval })
}
fn file_name(path: &std::path::Path) -> String {
    path.file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}
pub fn step(direction: i32) -> Result<PathBuf> {
    let _lease = lock("job.lock")?;
    if let Some(p) = Plan::load().filter(|p| p.set_desktop) {
        let revision = stamp(&root().join("daily.json"));
        let current =
            || stamp(&root().join("daily.json")) == revision && Plan::load().as_ref() == Some(&p);
        let h = Local::now().hour();
        let source = p.source_at(h);
        let ledger = if source == Source::Today {
            Ledger::load()?
        } else {
            Ledger::default()
        };
        if let Some(file) =
            library::rotate(&p, &ledger, direction, &phase(&p, h), source, &current)?
        {
            let mut s = status();
            s.display = format!("Showing {}", file_name(&file));
            s.due = next_rotation(&p, h, &ledger, &Picks::load(), now(), now())?;
            let _guard = schedule::guard()?;
            if current() {
                put("service-v2.json", &s)?;
                if !paused() {
                    schedule::arm(schedule::next_local(&p, &s))?;
                }
            }
            return Ok(file);
        }
        anyhow::bail!("No eligible photos for the selected rotation");
    }
    let prefs = Preferences::load();
    let path = if direction > 0 {
        library::next_photo(&prefs, "all", today())?.0
    } else {
        let plan = Plan {
            source: Source::Folder,
            folder: prefs.folder,
            rotation_minutes: Some(60),
            include_subfolders: prefs.include_subfolders,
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
