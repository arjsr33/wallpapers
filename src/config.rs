use crate::{platform, schedule, worker};
use anyhow::{Context, Result, ensure};
use chrono::{Local, NaiveDate};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::{
    collections::BTreeSet,
    env, fs,
    io::Write,
    path::{Path, PathBuf},
    time::UNIX_EPOCH,
};

pub const CONFIG_SCHEMA_VERSION: u32 = 1;

pub fn today() -> NaiveDate {
    Local::now().date_naive()
}
pub fn now() -> i64 {
    Local::now().timestamp()
}
pub fn home() -> PathBuf {
    env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" })
        .map(PathBuf::from)
        .unwrap_or_default()
}
pub fn root() -> PathBuf {
    env::var_os(if cfg!(windows) {
        "LOCALAPPDATA"
    } else {
        "XDG_DATA_HOME"
    })
    .map(PathBuf::from)
    .filter(|p| p.is_absolute())
    .unwrap_or_else(|| home().join(".local/share"))
    .join("BingWallpapers")
}
pub fn read<T: DeserializeOwned>(path: &Path) -> Result<T> {
    Ok(serde_json::from_slice(
        &fs::read(path).with_context(|| path.display().to_string())?,
    )?)
}
pub fn get<T: DeserializeOwned + Default>(name: &str) -> T {
    read(&root().join(name)).unwrap_or_default()
}
pub fn write(path: &Path, data: &[u8]) -> Result<()> {
    let parent = path.parent().context("Missing parent directory")?;
    fs::create_dir_all(parent)?;
    let mut temp = tempfile::NamedTempFile::new_in(parent)?;
    temp.write_all(data)?;
    temp.flush()?;
    temp.persist(path)?;
    Ok(())
}
pub fn put(name: &str, data: &impl Serialize) -> Result<()> {
    let dir = root();
    fs::create_dir_all(&dir)?;
    let mut temp = tempfile::NamedTempFile::new_in(&dir)?;
    {
        let mut output = std::io::BufWriter::new(&mut temp);
        serde_json::to_writer_pretty(&mut output, data)?;
        output.flush()?;
    }
    temp.persist(dir.join(name))?;
    Ok(())
}
fn lock_file(name: &str) -> Result<fs::File> {
    fs::create_dir_all(root())?;
    let f = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(root().join(name))?;
    Ok(f)
}
pub fn wait_lock(name: &str) -> Result<fs::File> {
    let f = lock_file(name)?;
    f.lock()?;
    Ok(f)
}
pub fn try_lock(name: &str) -> Result<Option<fs::File>> {
    let f = lock_file(name)?;
    match f.try_lock() {
        Ok(()) => Ok(Some(f)),
        Err(fs::TryLockError::WouldBlock) => Ok(None),
        Err(fs::TryLockError::Error(e)) => Err(e.into()),
    }
}
pub fn lock(name: &str) -> Result<fs::File> {
    try_lock(name)?.context("Another wallpaper operation is already running")
}
pub fn stamp(path: &Path) -> u128 {
    fs::metadata(path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|v| v.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |v| v.as_nanos())
}
#[derive(Clone, Copy, Debug, Serialize, Deserialize, Default, PartialEq, Eq)]
pub enum Theme {
    #[default]
    Dark,
    Light,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default, rename_all = "PascalCase")]
pub struct Preferences {
    pub schema_version: u32,
    pub feeds: crate::providers::Feeds,
    pub folder: PathBuf,
    pub resolution: String,
    pub save_metadata: bool,
    pub theme: Theme,
    pub grid_view: bool,
    pub include_subfolders: bool,
}
impl Default for Preferences {
    fn default() -> Self {
        Self {
            schema_version: CONFIG_SCHEMA_VERSION,
            feeds: Default::default(),
            folder: home().join("Pictures/Wallpapers"),
            resolution: "highest".into(),
            save_metadata: false,
            theme: Theme::Dark,
            grid_view: false,
            include_subfolders: false,
        }
    }
}
impl Preferences {
    pub fn load() -> Self {
        let mut p: Self = get("preferences.json");
        p.schema_version = CONFIG_SCHEMA_VERSION;
        if !p.feeds.any() {
            p.feeds = Default::default();
        }
        if !p.folder.is_absolute() {
            p.folder = Self::default().folder;
        }
        let normalized = crate::bing::normalize(&p.resolution.to_lowercase()).to_owned();
        if crate::bing::quality_ok(&normalized) {
            p.resolution = normalized;
        } else {
            p.resolution = "highest".into();
        }
        p
    }
}
#[derive(Clone, Copy, Debug, Serialize, Deserialize, Default, PartialEq, Eq)]
pub enum Source {
    #[default]
    Today,
    Week,
    Month,
    Custom,
    Folder,
    Favorites,
}
impl Source {
    pub const ALL: [Self; 6] = [
        Self::Today,
        Self::Week,
        Self::Month,
        Self::Custom,
        Self::Folder,
        Self::Favorites,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Self::Today => "Today’s photos",
            Self::Week => "Last 7 days",
            Self::Month => "Last 30 days",
            Self::Custom => "Custom range",
            Self::Folder => "Entire folder",
            Self::Favorites => "Favorites only",
        }
    }
}
#[derive(Clone, Copy, Debug, Serialize, Deserialize, Default, PartialEq, Eq)]
pub enum Order {
    #[default]
    Newest,
    Oldest,
    Shuffle,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default, rename_all = "PascalCase")]
pub struct Plan {
    pub schema_version: u32,
    // Preserve existing consent when loading a Bing-only schedule from 2.0.
    #[serde(default = "crate::providers::Feeds::bing_only")]
    pub feeds: crate::providers::Feeds,
    pub enabled: bool,
    pub folder: PathBuf,
    pub quality: String,
    pub since: NaiveDate,
    pub delete_after_days: Option<u32>,
    pub set_desktop: bool,
    pub rotation_minutes: Option<u32>,
    pub source: Source,
    pub custom_days: u32,
    pub order: Order,
    pub battery: bool,
    pub tray: bool,
    pub different: bool,
    pub scheduled: bool,
    pub morning: u32,
    pub evening: u32,
    pub evening_source: Source,
    pub cap_mib: Option<u64>,
    pub auto_update: bool,
    pub include_subfolders: bool,
}
impl Default for Plan {
    fn default() -> Self {
        Self::for_prefs(&Preferences::default())
    }
}
impl Plan {
    pub fn for_prefs(p: &Preferences) -> Self {
        Self {
            schema_version: CONFIG_SCHEMA_VERSION,
            feeds: p.feeds,
            enabled: false,
            folder: p.folder.clone(),
            quality: p.resolution.clone(),
            since: today(),
            delete_after_days: None,
            set_desktop: false,
            rotation_minutes: None,
            source: Source::Today,
            custom_days: 14,
            order: Order::Newest,
            battery: false,
            tray: false,
            different: false,
            scheduled: false,
            morning: 7,
            evening: 19,
            evening_source: Source::Favorites,
            cap_mib: None,
            auto_update: false,
            include_subfolders: p.include_subfolders,
        }
    }
    pub fn valid(&self) -> bool {
        self.folder.is_absolute()
            && self.feeds.any()
            && crate::bing::quality_ok(&self.quality)
            && (1..=3650).contains(&self.custom_days)
            && self
                .delete_after_days
                .is_none_or(|d| (1..=3650).contains(&d))
            && self
                .rotation_minutes
                .is_none_or(|m| (1..=1440).contains(&m))
            && self.cap_mib.is_none_or(|v| (1..=10_000_000).contains(&v))
            && self.morning < self.evening
            && self.evening < 24
    }
    pub fn load() -> Option<Self> {
        read::<Self>(&root().join("daily.json"))
            .ok()
            .filter(|p| p.enabled && p.valid())
    }
    pub fn source_at(&self, h: u32) -> Source {
        if self.scheduled && (h < self.morning || h >= self.evening) {
            self.evening_source
        } else if self.rotation_minutes.is_some() || self.scheduled {
            self.source
        } else {
            Source::Today
        }
    }
    pub fn save(&mut self) -> Result<()> {
        let path = root().join("daily.json");
        let paused_path = root().join("paused");
        if !self.enabled {
            let needs_cleanup = path.exists()
                || paused_path.exists()
                || schedule::pending().is_some()
                || platform::autostart_exists();
            if !needs_cleanup {
                return Ok(());
            }
            let _guard = schedule::guard()?;
            if path.exists() {
                fs::remove_file(&path)?;
            }
            let _ = fs::remove_file(&paused_path);
            let startup = platform::autostart(false);
            let cleared = schedule::clear();
            cleared?;
            return startup;
        }

        self.schema_version = CONFIG_SCHEMA_VERSION;
        ensure!(self.valid(), "Check the folder, hours, size and intervals.");
        let _guard = schedule::guard()?;
        fs::create_dir_all(&self.folder)?;
        let old = Self::load();
        if old.is_none() {
            self.since = today();
        }
        platform::autostart(true)?;
        let result = put("daily.json", self).and_then(|_| {
            if worker::paused() {
                schedule::clear()
            } else {
                schedule::arm(now())
            }
        });
        if let Err(error) = result {
            if let Some(previous) = old {
                put("daily.json", &previous)?;
            } else {
                let _ = fs::remove_file(&path);
                let _ = platform::autostart(false);
            }
            return Err(error);
        }
        if self.tray {
            worker::start_tray()?;
        }
        Ok(())
    }
}
#[derive(Clone, Default, Serialize, Deserialize)]
pub struct Picks {
    pub favorites: BTreeSet<String>,
    pub hidden: BTreeSet<String>,
}
impl Picks {
    pub fn load() -> Self {
        get("picks.json")
    }
    pub fn toggle(&mut self, key: &str, favorite: bool) -> Result<()> {
        let (add, remove) = if favorite {
            (&mut self.favorites, &mut self.hidden)
        } else {
            (&mut self.hidden, &mut self.favorites)
        };
        if !add.remove(key) {
            add.insert(key.into());
            remove.remove(key);
        }
        put("picks.json", self)
    }
}
