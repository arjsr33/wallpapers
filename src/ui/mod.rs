mod browse;
mod daily;
mod jobs;
mod library;
mod system;
mod widgets;

use crate::{
    bing::{self, Photo, REGIONS, SizeReport},
    config::*,
    platform,
    providers::{self, Category},
};
use anyhow::{Result, ensure};
use chrono::{Datelike, Duration, NaiveDate};
use egui::*;
use egui_software_backend::{SoftwareBackend, SoftwareBackendAppConfiguration};
use jobs::Latest;
use library::LibrarySort;
use std::{
    collections::VecDeque,
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
};
use widgets::{Palette, apply_theme, note, palette, quality, texture};

// Bound retained pixels and compressed bytes independently of download quality.
const THUMB_MAX_W: u32 = 112;
const THUMB_MAX_H: u32 = 74;
const HERO_MAX_W: u32 = 704;
const HERO_MAX_H: u32 = 400;
const PREVIEW_CACHE_MAX_BYTES: usize = 512 * 1024;

fn icon() -> image::RgbaImage {
    image::load_from_memory(include_bytes!("../../assets/App.png"))
        .expect("Bundled PNG icon is valid")
        .into_rgba8()
}
pub fn open() -> Result<()> {
    #[cfg(windows)]
    {
        // SAFETY: static, NUL-terminated UTF-16 identifier, before any window opens.
        let status = unsafe {
            windows_sys::Win32::UI::Shell::SetCurrentProcessExplicitAppUserModelID(
                windows_sys::core::w!("io.github.arjsr33.Wallpapers"),
            )
        };
        ensure!(status >= 0, "Windows could not register the app ID");
    }
    let img = icon();
    let settings = SoftwareBackendAppConfiguration::new()
        // Render on demand into the window surface. Keeping an extra tiled
        // canvas and cached primitives is costly for a mostly static picker.
        .caching(false)
        .inner_size(Some(vec2(960., 680.)))
        .min_inner_size(Some(vec2(850., 620.)))
        .app_id(Some("io.github.arjsr33.Wallpapers".into()))
        .icon(Some(Arc::new(IconData {
            width: img.width(),
            height: img.height(),
            rgba: img.into_raw(),
        })))
        .title(Some("Wallpapers".into()));
    egui_software_backend::run_app_with_software_backend(settings, App::new)
        .map_err(|e| anyhow::anyhow!("{e:?}"))
}

#[derive(Default)]
struct PreviewCache {
    entries: VecDeque<(usize, Arc<Vec<u8>>)>,
    bytes: usize,
}
impl PreviewCache {
    fn clear(&mut self) {
        self.entries.clear();
        self.bytes = 0;
    }
    fn get(&self, index: usize) -> Option<Arc<Vec<u8>>> {
        self.entries
            .iter()
            .find(|(i, _)| *i == index)
            .map(|(_, b)| Arc::clone(b))
    }
    fn insert(&mut self, index: usize, data: Vec<u8>) {
        if data.len() > PREVIEW_CACHE_MAX_BYTES / 2 {
            return;
        }
        if let Some(pos) = self.entries.iter().position(|(i, _)| *i == index)
            && let Some((_, old)) = self.entries.remove(pos)
        {
            self.bytes = self.bytes.saturating_sub(old.len());
        }
        while self.bytes + data.len() > PREVIEW_CACHE_MAX_BYTES {
            let Some((_, old)) = self.entries.pop_front() else {
                break;
            };
            self.bytes = self.bytes.saturating_sub(old.len());
        }
        self.bytes += data.len();
        self.entries.push_back((index, Arc::new(data)));
    }
}

pub(super) enum Event {
    Catalog(u64, Result<bing::Collection>),
    Preview(
        Arc<AtomicBool>,
        usize,
        Result<(image::RgbaImage, Option<image::RgbaImage>, Vec<u8>)>,
    ),
    Hero(HeroRequest, Result<image::RgbaImage>),
    Cleanup(Arc<AtomicBool>, String),
    Sizes(SizeReport),
    Folder(bool, Option<PathBuf>),
    Files(Vec<crate::library::Item>),
    LocalPreview(u64, PathBuf, Result<(image::RgbaImage, (u32, u32))>),
    Progress(String),
    Message(String),
}
#[derive(PartialEq, Eq, Clone, Copy)]
enum Page {
    Browse,
    Library,
    Daily,
    System,
}
pub(super) struct HeroRequest {
    catalog: u64,
    revision: u64,
    index: usize,
    key: String,
}
impl HeroRequest {
    fn current(&self, catalog: u64, revision: u64, index: usize, key: &str) -> bool {
        self.catalog == catalog
            && self.revision == revision
            && self.index == index
            && self.key == key
    }
}

#[derive(Default)]
struct Workers {
    catalog: Latest,
    thumbnails: Latest,
    hero: Latest,
    local: Latest,
    cleanup: Latest,
}

enum Busy {
    Catalog,
    Task(String),
    Download(String),
}
impl Busy {
    fn label(&self) -> &str {
        match self {
            Self::Catalog => "Checking photo sources…",
            Self::Task(s) | Self::Download(s) => s,
        }
    }
}

struct App {
    jobs: Workers,
    cleanup: Option<daily::Cleanup>,
    trace: Option<std::time::Instant>,
    pub(super) ctx: Context,
    pub(super) http: crate::net::Client,
    logo: TextureHandle,
    tab: Page,
    rx: mpsc::Receiver<Result<Event>>,
    tx: mpsc::Sender<Result<Event>>,
    busy: Option<Busy>,
    pub(super) message: String,
    pub(super) stop: Arc<AtomicBool>,
    pub(super) prefs: Preferences,
    pub(super) plan: Plan,
    pub(super) picks: Picks,
    pub(super) day: NaiveDate,
    pub(super) month: Option<NaiveDate>,
    pub(super) region: usize,
    pub(super) photos: Vec<Photo>,
    pub(super) thumbs: Vec<Option<TextureHandle>>,
    pub(super) hero: Option<(usize, TextureHandle)>,
    preview_cache: PreviewCache,
    pub(super) selected: Vec<bool>,
    catalog_gen: u64,
    hero_gen: u64,
    preview_cancel: Arc<AtomicBool>,
    pub(super) preview_pending: usize,
    pub(super) focus: usize,
    pub(super) coverage: String,
    pub(super) errors: String,
    sizes: Option<SizeReport>,
    pub(super) files: Vec<crate::library::Item>,
    pub(super) daily_folder: bool,
    pending_scan: bool,
    pub(super) filter: usize,
    pub(super) library_search: String,
    library_sort: LibrarySort,
    pub(super) local: Option<PathBuf>,
    pub(super) local_image: Option<TextureHandle>,
    pub(super) local_dims: Option<(u32, u32)>,
    pub(super) local_loading: bool,
    local_gen: u64,

    pub(super) launcher_warning: Option<String>,
}

impl App {
    fn new(ctx: Context) -> Self {
        let prefs = Preferences::load();
        let plan = Plan::load().unwrap_or_else(|| Plan::for_prefs(&prefs));
        let mut app = Self::init(ctx, prefs, plan, Picks::load());
        app.refresh();
        app
    }
    fn init(ctx: Context, prefs: Preferences, plan: Plan, picks: Picks) -> Self {
        apply_theme(&ctx, prefs.theme);
        let (tx, rx) = mpsc::channel();
        let logo_img = image::DynamicImage::ImageRgba8(icon())
            .thumbnail(80, 80)
            .into_rgba8();
        Self {
            jobs: Default::default(),
            cleanup: None,
            trace: std::env::var_os("WALLPAPERS_BENCH").map(|_| std::time::Instant::now()),
            logo: texture(&ctx, "logo", logo_img),
            http: bing::client(),
            ctx,
            tab: Page::Browse,
            rx,
            tx,
            busy: None,
            message: String::new(),
            stop: Default::default(),
            prefs,
            plan,
            picks,
            day: today(),
            month: None,
            region: 0,
            photos: vec![],
            thumbs: vec![],
            hero: None,
            preview_cache: PreviewCache::default(),
            selected: vec![],
            catalog_gen: 0,
            hero_gen: 0,
            preview_cancel: Default::default(),
            preview_pending: 0,
            focus: 0,
            coverage: String::new(),
            errors: String::new(),
            sizes: None,
            files: vec![],
            daily_folder: false,
            pending_scan: false,
            filter: 0,
            library_search: String::new(),
            library_sort: LibrarySort::Newest,
            local: None,
            local_image: None,
            local_dims: None,
            local_loading: false,
            local_gen: 0,

            launcher_warning: platform::launcher_conflict(),
        }
    }
    fn pal(&self) -> Palette {
        palette(self.prefs.theme)
    }
    fn trim_memory() {
        #[cfg(all(target_os = "linux", target_env = "gnu"))]
        unsafe {
            libc::malloc_trim(0);
        }
    }
    pub(super) fn task(&mut self, label: &str, f: impl FnOnce() -> Result<Event> + Send + 'static) {
        if self.busy.is_some() {
            return;
        }
        self.busy = Some(Busy::Task(label.into()));
        self.message.clear();
        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(f());
            ctx.request_repaint();
        });
    }
    fn can_navigate(&self) -> bool {
        matches!(self.busy, None | Some(Busy::Catalog))
    }
    pub(super) fn refresh(&mut self) {
        if !self.can_navigate() {
            return;
        }
        self.hero_gen = self.hero_gen.wrapping_add(1);
        self.jobs.hero.clear();
        self.jobs.thumbnails.clear();
        self.catalog_gen = self.catalog_gen.wrapping_add(1);
        let rev = self.catalog_gen;
        self.preview_cancel.store(true, Ordering::Relaxed);
        self.preview_cancel = Default::default();
        self.preview_pending = 0;
        self.thumbs.clear();
        self.hero = None;
        self.preview_cache.clear();
        self.selected.clear();
        self.photos.clear();
        self.focus = 0;
        self.coverage.clear();
        self.errors.clear();
        self.busy = Some(Busy::Catalog);
        self.message.clear();
        let day = self.day;
        let market = REGIONS[self.region].0;
        let feeds = self.prefs.feeds;
        let http = self.http.clone();
        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        let cancel = self.preview_cancel.clone();
        self.jobs.catalog.submit(move || {
            let res = providers::catalog_while(&http, Some(day), 1, market, false, feeds, &|| {
                !cancel.load(Ordering::Relaxed)
            });
            let _ = tx.send(Ok(Event::Catalog(rev, res)));
            ctx.request_repaint();
        });
    }
    pub(super) fn set_focus(&mut self, index: usize) {
        if index >= self.photos.len() || index == self.focus {
            return;
        }
        self.focus = index;
        self.request_hero(index);
    }
    fn request_hero(&mut self, index: usize) {
        if self.hero.as_ref().is_some_and(|(i, _)| *i == index) {
            return;
        }
        let Some(photo) = self.photos.get(index).cloned() else {
            return;
        };
        self.hero_gen = self.hero_gen.wrapping_add(1);
        let request = HeroRequest {
            catalog: self.catalog_gen,
            revision: self.hero_gen,
            index,
            key: photo.key(),
        };
        let cached = self.preview_cache.get(index);
        let cancel = self.preview_cancel.clone();
        let http = self.http.clone();
        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        self.jobs.hero.submit(move || {
            if cancel.load(Ordering::Relaxed) {
                return;
            }
            let img = match cached {
                Some(bytes) => bing::decode_scaled(&bytes, HERO_MAX_W, HERO_MAX_H),
                None => bing::preview_bytes(&http, &photo)
                    .and_then(|bytes| bing::decode_scaled(&bytes, HERO_MAX_W, HERO_MAX_H)),
            };
            let _ = tx.send(Ok(Event::Hero(request, img)));
            ctx.request_repaint();
        });
    }
    pub(super) fn select_local(&mut self, path: PathBuf) {
        self.local = Some(path.clone());
        self.local_image = None;
        self.local_dims = None;
        self.local_loading = true;
        self.local_gen = self.local_gen.wrapping_add(1);
        let rev = self.local_gen;
        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        self.jobs.local.submit(move || {
            let res = library::local_preview(&path);
            let _ = tx.send(Ok(Event::LocalPreview(rev, path, res)));
            ctx.request_repaint();
        });
    }
    fn receive(&mut self) {
        self.invalidate_cleanup();
        let mut received = false;
        while let Ok(result) = self.rx.try_recv() {
            received = true;
            match &result {
                Ok(Event::Catalog(rev, _))
                    if *rev != self.catalog_gen || !matches!(self.busy, Some(Busy::Catalog)) =>
                {
                    continue;
                }
                Ok(
                    Event::Preview(..)
                    | Event::Hero(..)
                    | Event::Cleanup(..)
                    | Event::LocalPreview(..)
                    | Event::Progress(..),
                ) => {}
                _ => self.busy = None,
            }
            match result {
                Err(e) => {
                    self.message = format!("{e:#}");
                }
                Ok(Event::Progress(s)) => {
                    if let Some(Busy::Download(label)) = &mut self.busy {
                        *label = s;
                    }
                }
                Ok(Event::Message(s)) => {
                    self.message = s;
                }
                Ok(Event::Catalog(_, c)) => {
                    let c = match c {
                        Ok(c) => c,
                        Err(e) => {
                            self.message = format!("{e:#}");
                            continue;
                        }
                    };
                    if let Some(t) = self.trace {
                        eprintln!(
                            "catalog {:.3} {} {} {}",
                            t.elapsed().as_secs_f64(),
                            c.available,
                            c.count,
                            c.photos.len()
                        );
                    }
                    self.coverage = format!("{} / {} feeds", c.available, c.count);
                    self.errors = c
                        .errors
                        .into_iter()
                        .chain(c.notes)
                        .collect::<Vec<_>>()
                        .join("\n");
                    self.photos = c.photos;
                    // Keep the first daily feed at the top and show one entry per
                    // category before the remaining photos in their original order.
                    for (offset, category) in Category::ALL.into_iter().enumerate() {
                        let start = offset + 1;
                        if self
                            .photos
                            .first()
                            .is_some_and(|p| p.provider.category().is_none())
                            && let Some(index) = self
                                .photos
                                .iter()
                                .position(|p| p.provider.category() == Some(category))
                            && index > start
                        {
                            self.photos[start..=index].rotate_right(1);
                        }
                    }
                    self.thumbs = vec![None; self.photos.len()];
                    self.hero = None;
                    self.preview_cache.clear();
                    self.selected = self
                        .photos
                        .iter()
                        .map(|p| !self.picks.hidden.contains(&p.key()))
                        .collect();
                    if self.photos.is_empty() {
                        self.message = if self.errors.is_empty() {
                            "No photos found. Try another date or source.".into()
                        } else {
                            self.errors.clone()
                        };
                    } else {
                        self.previews();
                    }
                }
                Ok(Event::Preview(cancel, i, result)) => {
                    if !cancel.load(Ordering::Relaxed) && i < self.thumbs.len() {
                        self.preview_pending = self.preview_pending.saturating_sub(1);
                        if let Ok((thumb, maybe_hero, bytes)) = result {
                            if let Some(t) = self.trace {
                                eprintln!(
                                    "thumbnail {:.3} {i} {}",
                                    t.elapsed().as_secs_f64(),
                                    maybe_hero.is_some()
                                );
                            }
                            self.thumbs[i] = Some(texture(&self.ctx, &format!("thumb-{i}"), thumb));
                            self.preview_cache.insert(i, bytes);
                            if i == self.focus {
                                if let Some(hero_img) = maybe_hero {
                                    self.hero = Some((i, texture(&self.ctx, "hero", hero_img)));
                                } else {
                                    self.request_hero(i);
                                }
                            }
                        }
                    }
                }
                Ok(Event::Cleanup(cancel, summary)) => {
                    if let Some(scan) = &mut self.cleanup
                        && Arc::ptr_eq(&cancel, &scan.cancel)
                        && !cancel.load(Ordering::Relaxed)
                    {
                        scan.summary = Some(summary);
                    }
                }
                Ok(Event::Hero(request, result)) => {
                    if let Some(photo) = self.photos.get(self.focus)
                        && request.current(
                            self.catalog_gen,
                            self.hero_gen,
                            self.focus,
                            &photo.key(),
                        )
                        && let Ok(img) = result
                    {
                        self.hero = Some((self.focus, texture(&self.ctx, "hero", img)));
                    }
                }
                Ok(Event::Sizes(report)) => self.sizes = Some(report),
                Ok(Event::Folder(daily, Some(path))) => {
                    if daily {
                        self.plan.folder = path;
                    } else {
                        self.prefs.folder = path;
                        self.remember();
                    }
                }
                Ok(Event::Folder(_, None)) => {}
                Ok(Event::Files(files)) => {
                    if self.tab != Page::Library {
                        continue;
                    }
                    self.local_gen = self.local_gen.wrapping_add(1);
                    self.jobs.local.clear();
                    self.files = files;
                    self.local = None;
                    self.local_image = None;
                    self.local_dims = None;
                    self.local_loading = false;
                }
                Ok(Event::LocalPreview(rev, path, res)) => {
                    if rev == self.local_gen && self.local.as_ref() == Some(&path) {
                        self.local_loading = false;
                        match res {
                            Ok((img, dims)) => {
                                self.local_image = Some(texture(&self.ctx, "local-preview", img));
                                self.local_dims = Some(dims);
                            }
                            Err(e) => {
                                self.local_image = None;
                                self.message = e.to_string();
                            }
                        }
                    }
                }
            }
        }
        if received && self.busy.is_none() {
            Self::trim_memory();
            #[cfg(windows)]
            if self.preview_pending == 0 {
                platform::trim_heap();
            }
            if self.tab == Page::Library && self.pending_scan {
                self.rescan();
            }
        }
    }
    fn previews(&mut self) {
        self.preview_pending = self.photos.len();
        let photos = self.photos.clone();
        let focus = self.focus;
        let http = self.http.clone();
        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        let cancel = self.preview_cancel.clone();
        // Single sequential worker prioritizes the focused photo first and caps
        // peak decoder memory by decoding only one image at a time.
        self.jobs.thumbnails.submit(move || {
            let mut order: Vec<usize> = Vec::with_capacity(photos.len());
            if focus < photos.len() {
                order.push(focus);
            }
            for i in 0..photos.len() {
                if i != focus {
                    order.push(i);
                }
            }
            for i in order {
                if cancel.load(Ordering::Relaxed) {
                    break;
                }
                let result = bing::preview_bytes(&http, &photos[i]).and_then(|bytes| {
                    ensure!(!cancel.load(Ordering::Relaxed), "Cancelled");
                    let (thumb, hero) = if i == focus {
                        let hero = bing::decode_scaled(&bytes, HERO_MAX_W, HERO_MAX_H)?;
                        let thumb = image::imageops::thumbnail(
                            &hero,
                            (hero.width() * THUMB_MAX_H / hero.height()).clamp(1, THUMB_MAX_W),
                            (hero.height() * THUMB_MAX_W / hero.width()).clamp(1, THUMB_MAX_H),
                        );
                        (thumb, Some(hero))
                    } else {
                        (bing::decode_scaled(&bytes, THUMB_MAX_W, THUMB_MAX_H)?, None)
                    };
                    Ok((thumb, hero, bytes))
                });
                if tx
                    .send(Ok(Event::Preview(cancel.clone(), i, result)))
                    .is_err()
                {
                    break;
                }
                ctx.request_repaint();
            }
        });
    }
    pub(super) fn remember(&mut self) {
        if self.prefs.folder.is_absolute()
            && let Err(e) = put("preferences.json", &self.prefs)
        {
            self.message = e.to_string();
        }
    }
    pub(super) fn pick(&mut self, daily: bool) {
        let path = if daily {
            self.plan.folder.clone()
        } else {
            self.prefs.folder.clone()
        };
        self.task("Choosing folder…", move || {
            Ok(Event::Folder(daily, platform::pick(&path)?))
        });
    }
    pub(super) fn chosen(&self) -> Vec<Photo> {
        self.photos
            .iter()
            .zip(&self.selected)
            .filter(|(_, v)| **v)
            .map(|(p, _)| p.clone())
            .collect()
    }
    pub(super) fn download(&mut self) {
        if self.busy.is_some() {
            return;
        }
        let photos = self.chosen();
        let total = photos.len();
        let p = self.prefs.clone();
        let regional = self.region != 0;
        let stop = Arc::new(AtomicBool::new(false));
        self.stop = stop.clone();
        self.remember();
        self.busy = Some(Busy::Download(format!("Downloading 0 / {total}…")));
        self.message.clear();
        let http = self.http.clone();
        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        std::thread::spawn(move || {
            let work = || -> Result<Event> {
                ensure!(p.folder.is_absolute(), "Choose an absolute folder");
                let save = bing::Save {
                    folder: &p.folder,
                    quality: &p.resolution,
                    metadata: p.save_metadata,
                    overwrite: false,
                    remaining: None,
                    regional,
                };
                let mut count = 0;
                let mut skipped = 0;
                let mut errors = vec![];
                let active = || !stop.load(Ordering::Relaxed);
                for (idx, photo) in photos.into_iter().enumerate() {
                    if !active() {
                        break;
                    }
                    let _ = tx.send(Ok(Event::Progress(format!(
                        "Downloading {} / {total} · {}…",
                        idx + 1,
                        photo.title
                    ))));
                    ctx.request_repaint();
                    match save.run(&http, &photo, &active) {
                        Ok(f) => {
                            if f.new {
                                count += 1
                            } else {
                                skipped += 1
                            }
                        }
                        Err(_) if !active() => break,
                        Err(e) => errors.push(e.to_string()),
                    }
                }
                let state = if active() {
                    "Saved"
                } else {
                    "Cancelled · saved"
                };
                Ok(Event::Message(format!(
                    "{state} {count} · {skipped} already saved   {}",
                    errors.join(" · ")
                )))
            };
            let _ = tx.send(work());
            ctx.request_repaint();
        });
    }
    pub(super) fn flags(&mut self, ui: &mut Ui, key: &str) {
        for favorite in [true, false] {
            let on = if favorite {
                self.picks.favorites.contains(key)
            } else {
                self.picks.hidden.contains(key)
            };
            let label = match (favorite, on) {
                (true, true) => "★ Favorite",
                (true, false) => "☆ Favorite",
                (false, true) => "Excluded",
                (false, false) => "Exclude",
            };
            if ui
                .selectable_label(on, label)
                .on_hover_text(if favorite {
                    "Keep in favorites and protect from automatic deletion (F)"
                } else {
                    "Skip in daily downloads and rotation"
                })
                .clicked()
            {
                if let Err(e) = self.picks.toggle(key, favorite) {
                    self.message = e.to_string();
                }
                if !favorite && self.tab == Page::Browse && self.focus < self.selected.len() {
                    self.selected[self.focus] = on;
                }
            }
        }
    }
    pub(super) fn show(&mut self, r: Result<()>, success: &str) {
        self.message = r
            .map(|_| success.to_string())
            .unwrap_or_else(|e| format!("{e:#}"));
    }
    pub(super) fn folder(&self) -> PathBuf {
        if self.daily_folder {
            self.plan.folder.clone()
        } else {
            self.prefs.folder.clone()
        }
    }
    pub(super) fn rescan(&mut self) {
        self.pending_scan = self.busy.is_some();
        let dir = self.folder();
        let subfolders = self.prefs.include_subfolders;
        self.task("Reading folder…", move || {
            Ok(Event::Files(crate::library::scan_opts(&dir, subfolders)?))
        });
    }
    fn handle_shortcuts(&mut self) {
        if self.ctx.egui_wants_keyboard_input() {
            return;
        }
        let mut next_focus = None;
        let mut toggle_sel = false;
        let mut toggle_fav = false;
        let mut do_refresh = false;
        let mut day_delta = 0i64;
        let mut close_popups = false;
        self.ctx.input(|i| {
            if i.key_pressed(Key::Escape) {
                close_popups = true;
            }
            if self.tab == Page::Browse {
                if i.modifiers.alt && i.key_pressed(Key::ArrowLeft) {
                    day_delta = -1;
                } else if i.modifiers.alt && i.key_pressed(Key::ArrowRight) {
                    day_delta = 1;
                } else if !self.photos.is_empty() {
                    if i.key_pressed(Key::ArrowDown)
                        || (self.prefs.grid_view && i.key_pressed(Key::ArrowRight))
                    {
                        next_focus = Some((self.focus + 1).min(self.photos.len() - 1));
                    } else if i.key_pressed(Key::ArrowUp)
                        || (self.prefs.grid_view && i.key_pressed(Key::ArrowLeft))
                    {
                        next_focus = Some(self.focus.saturating_sub(1));
                    } else if i.key_pressed(Key::Space) {
                        toggle_sel = true;
                    } else if i.key_pressed(Key::F) {
                        toggle_fav = true;
                    }
                }
                if i.key_pressed(Key::R) && self.can_navigate() {
                    do_refresh = true;
                }
            }
        });
        if close_popups {
            self.month = None;
            self.sizes = None;
        }
        if let Some(idx) = next_focus {
            self.set_focus(idx);
        }
        if toggle_sel && self.focus < self.selected.len() {
            self.selected[self.focus] = !self.selected[self.focus];
        }
        if toggle_fav && let Some(p) = self.photos.get(self.focus) {
            let key = p.key();
            if let Err(e) = self.picks.toggle(&key, true) {
                self.message = e.to_string();
            }
        }
        if day_delta < 0 && self.can_navigate() {
            self.day = self.day.pred_opt().unwrap_or(self.day);
            self.refresh();
        } else if day_delta > 0 && self.day < today() && self.can_navigate() {
            self.day += Duration::days(1);
            self.refresh();
        } else if do_refresh {
            self.refresh();
        }
    }
    fn popups(&mut self) {
        let pal = self.pal();
        let ctx = self.ctx.clone();
        if let Some(month) = self.month {
            let mut open = true;
            Window::new("Choose date")
                .open(&mut open)
                .collapsible(false)
                .resizable(false)
                .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
                .show(&ctx, |ui| {
                    ui.horizontal(|ui| {
                        if ui.button("‹").clicked() {
                            self.month = month.checked_sub_months(chrono::Months::new(1));
                        }
                        let mut year = month.year();
                        ui.label(month.format("%B").to_string());
                        if ui
                            .add(DragValue::new(&mut year).range(2009..=today().year()))
                            .changed()
                        {
                            self.month = month.with_year(year);
                        }
                        if ui
                            .add_enabled(month < today().with_day(1).unwrap(), Button::new("›"))
                            .clicked()
                        {
                            self.month = month.checked_add_months(chrono::Months::new(1));
                        }
                    });
                    Grid::new("calendar").spacing(vec2(4., 4.)).show(ui, |ui| {
                        for s in ["Mo", "Tu", "We", "Th", "Fr", "Sa", "Su"] {
                            ui.label(s);
                        }
                        ui.end_row();
                        let start = month.weekday().num_days_from_monday() as i64;
                        for i in 0..42 {
                            let d = month + Duration::days(i - start);
                            if month.month() != d.month() {
                                ui.label(" ");
                            } else if ui
                                .add_enabled(
                                    d <= today() && self.can_navigate(),
                                    Button::selectable(self.day == d, d.day().to_string())
                                        .min_size(vec2(41., 31.)),
                                )
                                .clicked()
                            {
                                self.day = d;
                                self.month = None;
                                self.refresh();
                            }
                            if i % 7 == 6 {
                                ui.end_row();
                            }
                        }
                    });
                });
            if !open {
                self.month = None;
            }
        }
        if let Some(report) = self.sizes.clone() {
            let mut open = true;
            Window::new("Available sizes")
                .open(&mut open)
                .collapsible(false)
                .resizable(false)
                .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
                .show(&ctx, |ui| {
                    ui.set_max_width(420.);
                    if report.options.is_empty() {
                        note(
                            ui,
                            pal,
                            "No common size could be verified. Try again or select fewer photos.",
                        );
                    } else {
                        note(ui, pal, "Best available keeps each source’s native resolution without upscaling.");
                        Grid::new("sizes").show(ui, |ui| {
                            for (i, q) in report.options.iter().enumerate() {
                                if ui
                                    .selectable_label(*q == self.prefs.resolution, quality(q))
                                    .clicked()
                                {
                                    self.prefs.resolution = q.clone();
                                    self.remember();
                                    self.sizes = None;
                                }
                                if i % 3 == 2 {
                                    ui.end_row();
                                }
                            }
                        });
                        if !report.excluded_4k.is_empty() {
                            ui.separator();
                            ui.colored_label(
                                pal.accent,
                                format!(
                                    "4K UHD: {} of {} selected photo(s) meet 3840 × 2160.",
                                    report.qualified_4k, report.total
                                ),
                            );
                            note(ui, pal, "Unavailable in strict 4K:");
                            ScrollArea::vertical()
                                .id_salt("excluded-4k")
                                .max_height(110.)
                                .show(ui, |ui| {
                                    for (name, reason) in &report.excluded_4k {
                                        note(ui, pal, format!("• {name} — {reason}"));
                                    }
                                });
                            if self.prefs.resolution != "highest"
                                && ui.button("Switch to Best available").clicked()
                            {
                                self.prefs.resolution = "highest".into();
                                self.remember();
                                self.sizes = None;
                            }
                        }
                    }
                });
            if !open {
                self.sizes = None;
            }
        }
    }
}
impl egui_software_backend::App for App {
    fn ui(&mut self, ui: &mut Ui, _: &mut SoftwareBackend) {
        self.receive();
        self.handle_shortcuts();
        let pal = self.pal();
        CentralPanel::default()
            .frame(
                Frame::new()
                    .fill(pal.bg)
                    .inner_margin(Margin::symmetric(24, 17)),
            )
            .show_inside(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.add(Image::new(&self.logo).fit_to_exact_size(vec2(39., 39.)));
                    ui.label(RichText::new("Wallpapers").strong().size(24.));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        for (page, label) in [
                            (Page::System, "System"),
                            (Page::Daily, "Daily"),
                            (Page::Library, "Library"),
                            (Page::Browse, "Browse"),
                        ] {
                            let current = self.tab == page;
                            if ui
                                .add(
                                    Button::new(RichText::new(label).size(16.).color(if current {
                                        pal.bg
                                    } else {
                                        pal.muted
                                    }))
                                    .fill(if current { pal.accent } else { pal.bg })
                                    .corner_radius(9),
                                )
                                .clicked()
                                && !current
                            {
                                // Release local preview texture when leaving Library to keep idle RSS minimal.
                                if self.tab == Page::Library && page != Page::Library {
                                    self.jobs.local.clear();
                                    self.local_gen = self.local_gen.wrapping_add(1);
                                    self.local = None;
                                    self.local_loading = false;
                                    self.files = Vec::new();
                                    self.local_image = None;
                                    self.local_dims = None;
                                    Self::trim_memory();
                                }
                                self.cleanup = None;
                                self.tab = page;
                                self.message.clear();
                                if page == Page::Library {
                                    self.rescan();
                                }
                                if page == Page::Daily
                                    && !self.plan.enabled
                                    && Plan::load().is_none()
                                {
                                    self.plan = Plan::for_prefs(&self.prefs);
                                }
                            }
                        }
                    });
                });
                ui.separator();
                let content = vec2(ui.available_width(), ui.available_height() - 30.);
                ui.allocate_ui(content, |ui| match self.tab {
                    Page::Browse => self.browse(ui),
                    Page::Library => self.library(ui),
                    Page::Daily => self.daily(ui),
                    Page::System => self.system(ui),
                });
                let status = self.busy.as_ref().map(Busy::label).unwrap_or(if self.message.is_empty() {
                    match self.tab {
                        Page::Daily => "Changes take effect when you save.",
                        Page::Browse => {
                            if self.prefs.feeds.has_openverse() {
                                providers::OPENVERSE_NOTICE
                            } else {
                                "Select photos with checkboxes. Use arrows to browse, Space to toggle, F to favorite."
                            }
                        }
                        _ => "",
                    }
                } else {
                    &self.message
                });
                ui.add(
                    Label::new(
                        RichText::new(status)
                            .color(if self.message.is_empty() {
                                pal.muted
                            } else {
                                pal.accent
                            })
                            .size(14.),
                    )
                    .truncate(),
                )
                .on_hover_text(status);
            });
        self.popups();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app() -> App {
        App::init(
            Context::default(),
            Preferences::default(),
            Plan::default(),
            Picks::default(),
        )
    }

    #[test]
    fn progress_cancel_and_stale_failure_do_not_unlock_navigation() {
        let mut app = app();
        app.catalog_gen = 3;
        app.busy = Some(Busy::Download(String::new()));
        for step in 0..=3 {
            app.tx
                .send(Ok(Event::Progress(format!("Downloading {step} / 3…"))))
                .unwrap();
            app.tx
                .send(Ok(Event::Catalog(2, Err(anyhow::anyhow!("stale")))))
                .unwrap();
            if step == 2 {
                app.stop.store(true, Ordering::Relaxed);
            }
            app.receive();
            assert!(!app.can_navigate());
            app.refresh();
            assert_eq!(app.catalog_gen, 3);
            assert!(app.message.is_empty());
            assert!(app.busy.is_some());
        }
        app.tx.send(Ok(Event::Message("Cancelled".into()))).unwrap();
        app.receive();
        assert!(app.can_navigate());
        app.task("Choosing folder…", || Ok(Event::Message("Done".into())));
        app.refresh();
        assert_eq!(app.catalog_gen, 3);
        assert!(!app.can_navigate());
        let result = app
            .rx
            .recv_timeout(std::time::Duration::from_secs(5))
            .unwrap();
        app.tx.send(result).unwrap();
        app.receive();
        assert!(app.can_navigate());
        assert_eq!(app.message, "Done");
    }

    #[test]
    fn same_index_requires_live_catalog_revision_and_photo() {
        let r = HeroRequest {
            catalog: 3,
            revision: 7,
            index: 0,
            key: "bing:lake".into(),
        };
        assert!(r.current(3, 7, 0, "bing:lake"));
        assert!(!r.current(4, 7, 0, "bing:lake"));
        assert!(!r.current(3, 8, 0, "bing:lake"));
        assert!(!r.current(3, 7, 0, "bing:sea"));
        assert!(!r.current(3, 7, 1, "bing:lake"));
    }

    #[test]
    fn compressed_cache_evicts_and_shares_storage() {
        let mut cache = PreviewCache::default();
        let half = PREVIEW_CACHE_MAX_BYTES / 2;
        cache.insert(0, vec![1; half]);
        let bytes = cache.get(0).unwrap();
        assert!(Arc::ptr_eq(&bytes, &cache.get(0).unwrap()));
        for i in 1..=4 {
            cache.insert(i, vec![2; half]);
            assert!(cache.bytes <= PREVIEW_CACHE_MAX_BYTES);
        }
        assert!(cache.get(0).is_none());
        assert_eq!(bytes[0], 1);
    }

    #[test]
    fn cleanup_results_expire_on_folder_or_retention_edits() {
        let mut app = app();
        for change_folder in [false, true] {
            let cancel = Arc::new(AtomicBool::new(false));
            app.plan.delete_after_days = Some(10);
            app.cleanup = Some(daily::Cleanup {
                folder: app.plan.folder.clone(),
                days: Some(10),
                cancel: cancel.clone(),
                summary: None,
            });
            app.tx
                .send(Ok(Event::Cleanup(cancel.clone(), "obsolete".into())))
                .unwrap();
            if change_folder {
                app.plan.folder.push("another");
            } else {
                app.plan.delete_after_days = Some(7);
            }
            app.receive();
            assert!(cancel.load(Ordering::Relaxed));
            assert!(app.cleanup.is_none());
        }
    }
}
