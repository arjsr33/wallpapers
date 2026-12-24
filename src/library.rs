use crate::{
    bing::{self, Save},
    config::*,
};
use anyhow::{Context, Result, ensure};
use chrono::{Local, NaiveDate};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeSet,
    fs,
    hash::{Hash, Hasher},
    io::Read,
    path::{Path, PathBuf},
};

const MAX_SCAN_DEPTH: usize = 4;
const MAX_SCAN_FILES: usize = 25_000;

pub fn digest(path: &Path) -> Result<String> {
    digest_while(path, &|| true)
}
fn digest_while(path: &Path, active: &dyn Fn() -> bool) -> Result<String> {
    let mut f = fs::File::open(path)?;
    let mut hash = Sha256::new();
    let mut buf = [0; 32768];
    loop {
        ensure!(active(), "Inspection cancelled");
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hash.update(&buf[..n]);
    }
    Ok(format!("{:x}", hash.finalize()))
}
pub fn key(path: &Path) -> String {
    let name = path.file_stem().unwrap_or_default().to_string_lossy();
    if name
        .get(0..10)
        .and_then(|s| bing::parse_date(s).ok())
        .is_some()
        && name.get(10..11) == Some("_")
    {
        let body = name[11..].trim_end_matches("_verified");
        if let Some((mut id, q)) = body.rsplit_once('_')
            && (q == "Original"
                || q == "UHD"
                || q == "4K"
                || q == "3840x2160"
                || bing::SIZES.contains(&q))
        {
            if let Some((locale, rest)) = id.split_once('_')
                && locale
                    .split_once('-')
                    .is_some_and(|(a, b)| (2..=3).contains(&a.len()) && b.len() == 2)
            {
                id = rest;
            }
            return crate::providers::photo_key(id);
        }
    }
    path.display().to_string()
}
#[derive(Clone, Debug)]
pub struct Item {
    pub path: PathBuf,
    pub day: NaiveDate,
    pub size: u64,
    pub modified: u64,
}
pub fn scan(folder: &Path) -> Result<Vec<Item>> {
    scan_opts(folder, false)
}
pub fn scan_opts(folder: &Path, include_subfolders: bool) -> Result<Vec<Item>> {
    if !folder.exists() {
        return Ok(Vec::new());
    }
    let mut photos = Vec::new();
    let mut stack = vec![(folder.to_path_buf(), 0usize)];
    while let Some((dir, depth)) = stack.pop() {
        let Ok(entries) = fs::read_dir(&dir) else {
            if depth == 0 {
                return Err(fs::read_dir(&dir).unwrap_err().into());
            }
            continue;
        };
        for e in entries.flatten() {
            if photos.len() >= MAX_SCAN_FILES {
                break;
            }
            let name = e.file_name();
            let name = name.to_string_lossy();
            if name.starts_with('.') {
                continue;
            }
            let Ok(ft) = e.file_type() else { continue };
            let path = e.path();
            if ft.is_dir() {
                if include_subfolders && depth < MAX_SCAN_DEPTH {
                    stack.push((path, depth + 1));
                }
                continue;
            }
            if !ft.is_file() {
                continue;
            }
            if !matches!(
                path.extension()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .to_ascii_lowercase()
                    .as_str(),
                "jpg" | "jpeg" | "jfif" | "png" | "bmp" | "gif" | "webp"
            ) {
                continue;
            }
            let Ok(meta) = e.metadata() else { continue };
            #[cfg(windows)]
            {
                use std::os::windows::fs::MetadataExt;
                if meta.file_attributes() & (2 | 4 | 1024) != 0 {
                    continue;
                }
            }
            let Ok(time) = meta.modified() else { continue };
            let day = name
                .get(..10)
                .filter(|_| name.get(10..11) == Some("_"))
                .and_then(|s| bing::parse_date(s).ok())
                .unwrap_or_else(|| chrono::DateTime::<Local>::from(time).date_naive());
            photos.push(Item {
                path,
                day,
                size: meta.len(),
                modified: time
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_secs(),
            });
        }
    }
    photos.sort_unstable_by(|a, b| {
        b.day
            .cmp(&a.day)
            .then(b.modified.cmp(&a.modified))
            .then(a.path.cmp(&b.path))
    });
    Ok(photos)
}
#[derive(Serialize, Deserialize, Default, Debug)]
pub struct Record {
    pub path: PathBuf,
    pub id: String,
    pub day: NaiveDate,
    pub quality: String,
    pub saved: i64,
    pub modified: u64,
    pub hash: String,
    pub owned: bool,
}
#[derive(Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Ledger {
    pub records: Vec<Record>,
}
impl Ledger {
    pub fn load() -> Result<Self> {
        let p = root().join("downloads-v2.json");
        if p.try_exists()? {
            Ok(serde_json::from_reader(std::io::BufReader::new(
                fs::File::open(&p)?,
            ))?)
        } else {
            Ok(Self::default())
        }
    }
    fn save(&self) -> Result<()> {
        put("downloads-v2.json", self)
    }
    fn is_favorite(r: &Record, picks: &Picks) -> bool {
        picks.favorites.contains(&key(&r.path))
            || (!r.id.is_empty()
                && picks
                    .favorites
                    .contains(&crate::providers::photo_key(&r.id)))
    }
    fn matches_owned_file(r: &Record, folder: &Path, active: &dyn Fn() -> bool) -> Option<u64> {
        if r.hash.len() != 64 || r.modified == 0 || r.path.parent() != Some(folder) {
            return None;
        }
        if !r
            .path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("jpg") || e.eq_ignore_ascii_case("png"))
        {
            return None;
        }
        let meta = fs::symlink_metadata(&r.path).ok()?;
        if !meta.is_file() {
            return None;
        }
        if stamp(&r.path) != u128::from(r.modified) {
            return None;
        }
        if digest_while(&r.path, active).ok().as_deref() != Some(r.hash.as_str()) {
            return None;
        }
        Some(meta.len())
    }
    // Read-only. Count in place so even a large library doesn't need a second
    // collection of paths. A cancelled scan never returns a partial result.
    pub fn eligible_for_expiry(
        &self,
        p: &Plan,
        picks: &Picks,
        active: &dyn Fn() -> bool,
    ) -> Option<(usize, u64)> {
        let days = p.delete_after_days?;
        if !fs::symlink_metadata(&p.folder).is_ok_and(|d| d.is_dir()) {
            return Some((0, 0));
        }
        let cutoff = now() - 86400 * i64::from(days);
        let mut count = 0;
        let mut total = 0;
        for r in &self.records {
            if !active() {
                return None;
            }
            if !r.owned || r.saved > cutoff || Self::is_favorite(r, picks) {
                continue;
            }
            if let Some(bytes) = Self::matches_owned_file(r, &p.folder, active) {
                count += 1;
                total += bytes;
            }
        }
        active().then_some((count, total))
    }
    pub(crate) fn expire(
        &mut self,
        p: &Plan,
        picks: &Picks,
        active: &dyn Fn() -> bool,
    ) -> Result<usize> {
        let mut n = 0;
        if let Some(days) = p.delete_after_days
            && fs::symlink_metadata(&p.folder).is_ok_and(|d| d.is_dir())
        {
            let cutoff = now() - 86400 * i64::from(days);
            for r in &mut self.records {
                if !r.owned
                    || r.saved > cutoff
                    || r.path.parent() != Some(&p.folder)
                    || Self::is_favorite(r, picks)
                {
                    continue;
                }
                if !active() {
                    break;
                }
                if Self::matches_owned_file(r, &p.folder, &|| true).is_some() && active() {
                    if fs::remove_file(&r.path).is_ok() {
                        n += 1;
                        r.owned = false;
                    }
                    // If remove_file fails (e.g. read-only file), leave file intact and do not abort sync.
                } else if !r.path.exists()
                    || fs::symlink_metadata(&r.path).is_ok_and(|m| !m.is_file())
                    || stamp(&r.path) != u128::from(r.modified)
                {
                    r.owned = false;
                }
            }
        }
        self.records
            .retain(|r| r.day >= today() - chrono::Duration::days(8) || r.owned);
        Ok(n)
    }
    pub fn sync(&mut self, p: &Plan, active: &dyn Fn() -> bool) -> Result<(String, bool, i64)> {
        let picks = Picks::load();
        let expired = self.expire(p, &picks, active)?;
        self.save()?;
        let http = bing::client();
        let status = crate::worker::status();
        // Fetch missed dates on resume, and only today's feeds on a retry.
        let from = bing::parse_date(&status.sync_day)
            .ok()
            .and_then(|d| d.succ_opt())
            .unwrap_or(p.since)
            .max(p.since);
        let days = (1 + (today() - from).num_days()).clamp(1, 8) as usize;
        let c = crate::providers::catalog(&http, None, days, "all", false, p.feeds)?;
        let mut retry = c.retry;
        let mut feed_due = if p.feeds.earth
            && !c.photos.iter().any(|photo| {
                photo.provider == crate::providers::Provider::Earth && photo.day == today()
            }) {
            crate::providers::earth_check(today(), now())
        } else {
            0
        };
        let mut remaining = if let Some(mb) = p.cap_mib {
            Some(
                (mb * 1024 * 1024)
                    .saturating_sub(scan(&p.folder)?.iter().map(|f| f.size).sum::<u64>()),
            )
        } else {
            None
        };
        let mut saved = 0;
        let mut issues = c.errors;
        for photo in c.photos {
            if !active() {
                break;
            }
            if photo
                .dimensions
                .is_some_and(|d| !bing::matches_size(&p.quality, d))
                || photo.day < p.since
                || photo.day > today()
                || photo.day < today() - chrono::Duration::days(7)
                || picks.hidden.contains(&photo.key())
            {
                continue;
            }
            if self.records.iter().any(|r| {
                r.day == photo.day
                    && r.id == photo.id
                    && r.quality == p.quality
                    && r.path.parent() == Some(&p.folder)
            }) {
                continue;
            }
            let opts = Save {
                folder: &p.folder,
                quality: &p.quality,
                remaining,
                metadata: false,
                overwrite: false,
                regional: false,
            };
            match opts.run(&http, &photo, active) {
                Ok(s) => {
                    if s.new {
                        saved += 1;
                        if let Some(cap) = &mut remaining {
                            *cap = cap.saturating_sub(fs::metadata(&s.path)?.len());
                        }
                    }
                    let modified = stamp(&s.path) as u64;
                    let hash = if s.new {
                        digest(&s.path)?
                    } else {
                        String::new()
                    };
                    self.records.push(Record {
                        path: s.path,
                        id: photo.id,
                        day: photo.day,
                        quality: p.quality.clone(),
                        saved: now(),
                        modified,
                        hash,
                        owned: s.new,
                    });
                    self.save()?;
                }
                Err(e) => {
                    issues.push(e.to_string());
                    if e.to_string().contains("limit") || e.to_string().contains("disk space") {
                        // A full folder or disk is not a transient download error.
                        retry = false;
                        feed_due = 0;
                        break;
                    }
                    retry = true;
                }
            }
        }
        let extra = issues
            .first()
            .map(|e| format!(" · {} issue(s) · {e}", issues.len()))
            .unwrap_or_default();
        Ok((
            format!("{saved} saved · {expired} expired{extra}"),
            retry,
            feed_due,
        ))
    }
}

pub fn playlist(
    plan: &Plan,
    source: Source,
    ledger: &Ledger,
    picks: &Picks,
    day: NaiveDate,
    seed: u64,
) -> Result<Vec<PathBuf>> {
    let mut paths: Vec<PathBuf> = if source == Source::Today {
        ledger
            .records
            .iter()
            .filter(|r| {
                r.day == day
                    && plan
                        .feeds
                        .enabled(crate::providers::Provider::for_id(&r.id))
                    && r.path.parent() == Some(&plan.folder)
                    && r.quality == plan.quality
            })
            .filter(|r| bing::verified_media(&r.path, &plan.quality).is_some())
            .map(|r| r.path.clone())
            .collect()
    } else {
        let days = match source {
            Source::Week => 7,
            Source::Month => 30,
            Source::Custom => plan.custom_days,
            _ => 0,
        };
        scan_opts(&plan.folder, plan.include_subfolders)?
            .into_iter()
            .filter(|f| {
                let age = (day - f.day).num_days();
                (days == 0 || (0..i64::from(days)).contains(&age))
                    && (source != Source::Favorites || picks.favorites.contains(&key(&f.path)))
            })
            .map(|f| f.path)
            .collect()
    };
    paths.retain(|path| !picks.hidden.contains(&key(path)));
    match plan.order {
        Order::Newest => {}
        Order::Oldest => paths.reverse(),
        Order::Shuffle => shuffle(&mut paths, seed),
    }
    Ok(paths)
}
fn shuffle(paths: &mut [PathBuf], seed: u64) {
    paths.sort_by_cached_key(|f| {
        let mut h = std::hash::DefaultHasher::new();
        (seed, f).hash(&mut h);
        h.finish()
    });
}

#[derive(Serialize, Deserialize, Default, Clone)]
#[serde(default)]
pub struct Cursor {
    pub current: PathBuf,
    pub time: i64,
    pub phase: String,
    pub seed: u64,
}
pub fn rotate(
    p: &Plan,
    ledger: &Ledger,
    direction: i32,
    phase: &str,
    source: Source,
    active: &dyn Fn() -> bool,
) -> Result<Option<PathBuf>> {
    let picks = Picks::load();
    let mut cursor: Cursor = get("display-v2.json");
    let prev_current = cursor.current.clone();
    let reset = cursor.phase != phase;
    if reset {
        cursor.seed = now() as u64;
        cursor.current = PathBuf::new();
    }
    let current_missing_or_hidden = !cursor.current.as_os_str().is_empty()
        && (!cursor.current.is_file() || picks.hidden.contains(&key(&cursor.current)));
    if direction == 0
        && !reset
        && p.rotation_minutes.is_none()
        && !cursor.current.as_os_str().is_empty()
        && !current_missing_or_hidden
    {
        return Ok(None);
    }
    let mut items = playlist(p, source, ledger, &picks, today(), cursor.seed)?;
    let len = items.len();
    if len == 0 {
        return Ok(None);
    }
    let index = items.iter().position(|x| *x == cursor.current);
    if len == 1 && index.is_some() && direction == 0 {
        return Ok(None);
    }
    let mut start = match (index, direction < 0) {
        (Some(i), true) => (i + len - 1) % len,
        (Some(i), false) => (i + 1) % len,
        (None, true) => len - 1,
        _ => 0,
    };
    // Re-seed when a shuffle cycle wraps so playlists do not repeat in identical order,
    // and avoid immediately re-showing the previous wallpaper across wraps or phase changes.
    if p.order == Order::Shuffle && len > 1 && direction >= 0 && index == Some(len - 1) {
        cursor.seed = cursor
            .seed
            .wrapping_add(1)
            .wrapping_mul(6364136223846793005);
        shuffle(&mut items, cursor.seed);
        start = usize::from(items.first() == Some(&prev_current));
    } else if reset && len > 1 && items.first() == Some(&prev_current) {
        start = 1;
    }
    let mut selected = vec![];
    let screens = if p.different {
        crate::platform::screens()?
    } else {
        vec![]
    };
    let displays = screens.len().max(1);
    for offset in 0..len {
        let file = &items[(start + offset) % len];
        if fs::symlink_metadata(file).is_ok_and(|m| m.is_file())
            && image::ImageReader::open(file)
                .and_then(|r| r.with_guessed_format())
                .is_ok_and(|r| r.into_dimensions().is_ok())
        {
            selected.push(file.clone());
        }
        if selected.len() >= displays {
            break;
        }
    }
    drop(items);
    ensure!(!selected.is_empty(), "No readable images in this rotation");
    ensure!(active(), "Rotation stopped");
    crate::platform::apply_on(&selected, &screens)?;
    cursor.current = selected[0].clone();
    cursor.time = now();
    cursor.phase = phase.into();
    put("display-v2.json", &cursor)?;
    Ok(Some(cursor.current))
}

#[derive(Default, Serialize, Deserialize)]
struct Manual {
    folder: PathBuf,
    quality: String,
    market: String,
    shown: BTreeSet<String>,
    older: Option<NaiveDate>,
}
pub fn next_photo(
    p: &Preferences,
    market: &str,
    start: NaiveDate,
) -> Result<(PathBuf, bing::Photo)> {
    ensure!(p.folder.is_absolute(), "Choose an absolute folder");
    let _guard = lock("next.lock")?;
    let http = bing::client();
    let picks = Picks::load();
    let mut state: Manual = get("next-v2.json");
    let filter = format!("{market}-{:?}", p.feeds);
    if state.folder != p.folder || state.quality != p.resolution || state.market != filter {
        state = Manual {
            folder: p.folder.clone(),
            quality: p.resolution.clone(),
            market: filter,
            ..Default::default()
        };
    }
    let mut day = start;
    for _ in 0..8 {
        let collection = crate::providers::catalog(&http, Some(day), 1, market, false, p.feeds)?;
        ensure!(
            collection.available > 0 || collection.errors.is_empty(),
            "Cannot reach the selected sources"
        );
        for photo in collection.photos {
            if photo.day > day
                || state.shown.contains(&photo.id)
                || picks.hidden.contains(&photo.key())
            {
                continue;
            }
            let save = Save {
                folder: &p.folder,
                quality: &p.resolution,
                remaining: None,
                metadata: p.save_metadata,
                regional: false,
                overwrite: false,
            };
            let Ok(s) = save.run(&http, &photo, &|| true) else {
                continue;
            };
            state.older = Some(day);
            state.shown.insert(photo.id.clone());
            put("next-v2.json", &state)?;
            return Ok((s.path, photo));
        }
        let prior = day.pred_opt().context("No earlier date")?;
        day = if day == start {
            state.older.unwrap_or(prior).min(prior)
        } else {
            prior
        };
    }
    anyhow::bail!("No more photos nearby. Try a different date or size.")
}
