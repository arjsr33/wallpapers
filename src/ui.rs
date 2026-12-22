use crate::{
    bing::{self, Photo, REGIONS},
    config::*,
    library, platform,
    providers::{self, Category, Feeds, Provider},
    update, worker,
};
use anyhow::{Result, ensure};
use chrono::{Datelike, Duration, NaiveDate};
use egui::{Color32 as Color, *};
use egui_software_backend::{SoftwareBackend, SoftwareBackendAppConfiguration};
use std::{
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
};

const BG: Color = Color::from_rgb(18, 21, 26);
const CARD: Color = Color::from_rgb(32, 37, 44);
const RAISED: Color = Color::from_rgb(49, 56, 66);
const ACCENT: Color = Color::from_rgb(255, 161, 99);
const FG: Color = Color::from_rgb(244, 245, 247);
const MUTED: Color = Color::from_rgb(173, 186, 201);
fn icon() -> image::RgbaImage {
    image::load_from_memory(include_bytes!("../assets/App.png"))
        .unwrap()
        .into_rgba8()
}
pub fn open() -> Result<()> {
    let img = icon();
    let settings = SoftwareBackendAppConfiguration::new()
        .inner_size(Some(vec2(1060., 760.)))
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
fn texture(ctx: &Context, img: image::RgbaImage) -> TextureHandle {
    let data =
        ColorImage::from_rgba_unmultiplied([img.width() as usize, img.height() as usize], &img);
    ctx.load_texture("photo", data, TextureOptions::LINEAR)
}
// Keep the original captions in JSON. The bundled font does not cover every
// writing system, so use the photo ID when a caption cannot be rendered.
fn caption<'a>(ui: &Ui, p: &'a Photo) -> &'a str {
    if ui.fonts_mut(|fonts| fonts.has_glyphs(&FontId::proportional(14.), &p.title)) {
        &p.title
    } else {
        &p.id
    }
}
fn credit<'a>(ui: &Ui, p: &'a Photo) -> &'a str {
    if ui.fonts_mut(|fonts| fonts.has_glyphs(&FontId::proportional(14.), &p.credit)) {
        &p.credit
    } else {
        p.credit
            .find('©')
            .map(|i| p.credit[i..].trim_end_matches(')'))
            .unwrap_or(&p.credit)
    }
}
fn title(ui: &mut Ui, label: &str) {
    ui.label(RichText::new(label).size(19.).strong().color(FG));
}
fn note(ui: &mut Ui, label: impl Into<String>) {
    ui.label(RichText::new(label).color(MUTED).size(14.));
}
fn card() -> Frame {
    Frame::new().fill(CARD).inner_margin(16).corner_radius(13)
}
fn primary(ui: &mut Ui, label: &str) -> Response {
    ui.add(
        Button::new(RichText::new(label).color(BG).strong().size(16.))
            .fill(ACCENT)
            .corner_radius(8)
            .min_size(vec2(130., 38.)),
    )
}
fn quality(q: &str) -> String {
    match q {
        "4k" => "4K UHD".into(),
        "highest" => "Best available".into(),
        "original" => "Original".into(),
        other => other.replace("x", " × "),
    }
}
fn source_color(provider: Provider) -> Color {
    match provider {
        Provider::Bing => ACCENT,
        Provider::Nasa => Color::from_rgb(146, 199, 255),
        Provider::Earth => Color::from_rgb(176, 221, 150),
        Provider::Wikimedia => Color::from_rgb(107, 217, 206),
        Provider::Aapod => Color::from_rgb(204, 176, 255),
        Provider::Wikipedia => Color::from_rgb(222, 219, 213),
        Provider::OvNature => Color::from_rgb(160, 216, 138),
        Provider::OvWildlife | Provider::Inaturalist => Color::from_rgb(250, 198, 110),
        Provider::OvCities | Provider::Library => Color::from_rgb(112, 207, 245),
        Provider::Met | Provider::Cleveland | Provider::OpenArt => Color::from_rgb(249, 155, 171),
    }
}
fn source_box(ui: &mut Ui, draft: &mut Feeds, p: Provider) {
    let mut enabled = draft.enabled(p);
    ui.push_id(p.description(), |ui| {
        if ui
            .checkbox(
                &mut enabled,
                RichText::new(p.label()).color(source_color(p)),
            )
            .on_hover_text(p.description())
            .changed()
        {
            draft.set(p, enabled);
        }
    });
}
fn category_boxes(ui: &mut Ui, draft: &mut Feeds, categories: &[Category]) {
    for &category in categories {
        let mut on = Provider::ALL
            .iter()
            .filter(|p| p.category() == Some(category))
            .all(|&p| draft.enabled(p));
        if ui
            .checkbox(&mut on, RichText::new(category.label()).strong().color(FG))
            .changed()
        {
            for &p in Provider::ALL
                .iter()
                .filter(|p| p.category() == Some(category))
            {
                draft.set(p, on);
            }
        }
        ui.indent(category.label(), |ui| {
            for &p in Provider::ALL
                .iter()
                .filter(|p| p.category() == Some(category))
            {
                source_box(ui, draft, p);
            }
        });
    }
}
fn category_bar(ui: &mut Ui, feeds: &mut Feeds) -> bool {
    let old = *feeds;
    ui.horizontal(|ui| {
        ui.spacing_mut().interact_size.y = 24.;
        ui.spacing_mut().button_padding = vec2(10., 4.);
        if ui
            .selectable_label(*feeds == Feeds::default(), "All photos")
            .clicked()
        {
            *feeds = Feeds::default();
        }
        ui.separator();
        for c in Category::ALL {
            let group = Feeds::category(c);
            if ui
                .selectable_label(*feeds == group, c.label())
                .on_hover_text(format!("Show all {} sources", c.label().to_lowercase()))
                .clicked()
            {
                *feeds = group;
            }
        }
    });
    old != *feeds
}
fn feeds_menu(ui: &mut Ui, feeds: &mut Feeds) -> bool {
    let old = *feeds;
    let active: Vec<_> = Provider::ALL
        .iter()
        .copied()
        .filter(|p| feeds.enabled(*p))
        .collect();
    let label = match active.as_slice() {
        [p] => match p {
            Provider::Cleveland => "Cleveland",
            Provider::Library => "Library",
            _ => p.label(),
        }
        .to_owned(),
        v if v.len() == Provider::ALL.len() => "All sources".into(),
        v => format!("{} sources", v.len()),
    };
    let id = ui.id().with("draft-sources");
    let popup = ComboBox::from_id_salt("sources")
        .width(126.)
        .height(446.)
        .selected_text(label)
        .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
        .show_ui(ui, |ui| {
            let mut draft = ui.data_mut(|d| d.get_temp::<Feeds>(id)).unwrap_or(old);
            ui.set_min_width(470.);
            ui.horizontal(|ui| {
                title(ui, "Photo sources");
                if ui.small_button("All").clicked() {
                    draft = Feeds::default();
                }
                if ui.small_button("Clear").clicked() {
                    draft = Feeds::none();
                }
            });
            ui.separator();
            ui.spacing_mut().interact_size.y = 22.;
            ui.spacing_mut().item_spacing.y = 4.;
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(217.);
                    note(ui, "Daily feeds");
                    for &p in Provider::ALL.iter().filter(|p| p.category().is_none()) {
                        source_box(ui, &mut draft, p);
                    }
                    category_boxes(ui, &mut draft, &[Category::Nature]);
                });
                ui.vertical(|ui| {
                    ui.set_width(240.);
                    category_boxes(
                        ui,
                        &mut draft,
                        &[Category::Wildlife, Category::Cities, Category::Art],
                    );
                });
            });
            ui.separator();
            if ui
                .add_enabled(draft.any(), Button::new("Apply sources"))
                .clicked()
            {
                *feeds = draft;
                ui.close();
            }
            ui.data_mut(|d| d.insert_temp(id, draft));
        });
    if popup.inner.is_none() {
        ui.data_mut(|d| d.remove::<Feeds>(id));
    }
    old != *feeds
}
fn source(ui: &mut Ui, id: &str, s: &mut Source) {
    ComboBox::from_id_salt(id)
        .width(167.)
        .selected_text(s.label())
        .show_ui(ui, |ui| {
            for item in Source::ALL {
                ui.selectable_value(s, item, item.label());
            }
        });
}
fn edit_path(ui: &mut Ui, path: &mut PathBuf, width: f32) {
    let mut value = path.to_string_lossy().into_owned();
    if ui
        .add(
            TextEdit::singleline(&mut value)
                .desired_width(width)
                .hint_text("Absolute folder path"),
        )
        .changed()
    {
        *path = value.into();
    }
}
enum Event {
    Catalog(bing::Collection),
    Preview(Arc<AtomicBool>, usize, Result<image::RgbaImage>),
    Sizes(Vec<String>),
    Folder(bool, Option<PathBuf>),
    Files(Vec<library::Item>),
    Message(String),
}
#[derive(PartialEq, Eq, Clone, Copy)]
enum Page {
    Browse,
    Library,
    Daily,
    System,
}
struct App {
    ctx: Context,
    logo: TextureHandle,
    tab: Page,
    rx: mpsc::Receiver<Result<Event>>,
    tx: mpsc::Sender<Result<Event>>,
    busy: Option<String>,
    message: String,
    stop: Arc<AtomicBool>,
    prefs: Preferences,
    plan: Plan,
    picks: Picks,
    day: NaiveDate,
    month: Option<NaiveDate>,
    region: usize,
    photos: Vec<Photo>,
    images: Vec<Option<TextureHandle>>,
    selected: Vec<bool>,
    preview_cancel: Arc<AtomicBool>,
    preview_pending: usize,
    focus: usize,
    coverage: String,
    errors: String,
    sizes: Option<Vec<String>>,
    files: Vec<library::Item>,
    daily_folder: bool,
    pending_scan: bool,
    filter: usize,
    local: Option<PathBuf>,
    local_image: Option<TextureHandle>,
}
impl App {
    fn new(ctx: Context) -> Self {
        ctx.set_visuals(Visuals::dark());
        ctx.global_style_mut(|s| {
            s.visuals.panel_fill = BG;
            s.visuals.window_fill = CARD;
            s.visuals.override_text_color = Some(FG);
            s.visuals.widgets.inactive.bg_fill = RAISED;
            s.visuals.widgets.hovered.bg_fill = Color::from_rgb(68, 77, 90);
            s.visuals.widgets.active.bg_fill = Color::from_rgb(100, 72, 54);
            s.visuals.widgets.inactive.weak_bg_fill = RAISED;
            s.visuals.selection.bg_fill = Color::from_rgb(107, 65, 40);
            s.visuals.selection.stroke = Stroke::new(1.5_f32, ACCENT);
            s.spacing.button_padding = vec2(12., 7.);
            s.spacing.item_spacing = vec2(9., 9.);
            s.spacing.interact_size.y = 30.;
            s.text_styles
                .insert(TextStyle::Button, FontId::proportional(15.));
            s.text_styles
                .insert(TextStyle::Body, FontId::proportional(15.));
        });
        let (tx, rx) = mpsc::channel();
        let prefs = Preferences::load();
        let plan = Plan::load().unwrap_or_else(|| Plan::for_prefs(&prefs));
        let mut app = Self {
            logo: texture(&ctx, icon()),
            ctx,
            tab: Page::Browse,
            rx,
            tx,
            busy: None,
            message: String::new(),
            stop: Default::default(),
            prefs,
            plan,
            picks: Picks::load(),
            day: today(),
            month: None,
            region: 0,
            photos: vec![],
            images: vec![],
            selected: vec![],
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
            local: None,
            local_image: None,
        };
        app.refresh();
        app
    }
    fn task(&mut self, label: &str, f: impl FnOnce() -> Result<Event> + Send + 'static) {
        if self.busy.is_some() {
            return;
        }
        self.busy = Some(label.into());
        self.message.clear();
        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(f());
            ctx.request_repaint();
        });
    }
    fn refresh(&mut self) {
        self.preview_cancel.store(true, Ordering::Relaxed);
        self.preview_cancel = Default::default();
        self.preview_pending = 0;
        self.images.clear();
        self.selected.clear();
        self.photos.clear();
        self.focus = 0;
        self.coverage.clear();
        self.errors.clear();
        let day = self.day;
        let market = REGIONS[self.region].0;
        let feeds = self.prefs.feeds;
        self.task("Checking photo sources…", move || {
            Ok(Event::Catalog(providers::catalog(
                &bing::client(),
                Some(day),
                1,
                market,
                false,
                feeds,
            )?))
        });
    }
    fn receive(&mut self) {
        let mut received = false;
        while let Ok(result) = self.rx.try_recv() {
            received = true;
            if !matches!(&result, Ok(Event::Preview(..))) {
                self.busy = None;
            }
            match result {
                Err(e) => self.message = format!("{e:#}"),
                Ok(Event::Message(s)) => self.message = s,
                Ok(Event::Catalog(c)) => {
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
                    self.images = vec![None; self.photos.len()];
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
                Ok(Event::Preview(cancel, i, img)) => {
                    if !cancel.load(Ordering::Relaxed) {
                        self.preview_pending = self.preview_pending.saturating_sub(1);
                        if let Ok(img) = img {
                            self.images[i] = Some(texture(&self.ctx, img));
                        }
                    }
                }
                Ok(Event::Sizes(list)) => self.sizes = Some(list),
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
                    self.files = files;
                    self.local = None;
                    self.local_image = None;
                }
            }
        }
        if received && self.busy.is_none() {
            // Return large decoder and network buffers after a batch of work.
            #[cfg(all(target_os = "linux", target_env = "gnu"))]
            unsafe {
                libc::malloc_trim(0);
            }
            if self.tab == Page::Library && self.pending_scan {
                self.rescan();
            }
        }
    }
    fn previews(&mut self) {
        self.preview_pending = self.photos.len();
        let photos = Arc::new(self.photos.clone());
        for start in 0..2 {
            let (photos, tx, ctx, cancel) = (
                photos.clone(),
                self.tx.clone(),
                self.ctx.clone(),
                self.preview_cancel.clone(),
            );
            std::thread::spawn(move || {
                let http = bing::client();
                for i in (start..photos.len()).step_by(2) {
                    if cancel.load(Ordering::Relaxed) {
                        break;
                    }
                    let image = bing::preview(&http, &photos[i]);
                    if tx
                        .send(Ok(Event::Preview(cancel.clone(), i, image)))
                        .is_err()
                    {
                        break;
                    }
                    ctx.request_repaint();
                }
            });
        }
    }
    fn remember(&mut self) {
        if self.prefs.folder.is_absolute()
            && let Err(e) = put("preferences.json", &self.prefs)
        {
            self.message = e.to_string();
        }
    }
    fn pick(&mut self, daily: bool) {
        let path = if daily {
            self.plan.folder.clone()
        } else {
            self.prefs.folder.clone()
        };
        self.task("Choosing folder…", move || {
            Ok(Event::Folder(daily, platform::pick(&path)?))
        });
    }
    fn chosen(&self) -> Vec<Photo> {
        self.photos
            .iter()
            .zip(&self.selected)
            .filter(|(_, v)| **v)
            .map(|(p, _)| p.clone())
            .collect()
    }
    fn download(&mut self) {
        let photos = self.chosen();
        let p = self.prefs.clone();
        let regional = self.region != 0;
        let stop = Arc::new(AtomicBool::new(false));
        self.stop = stop.clone();
        self.remember();
        self.task("Downloading…", move || {
            ensure!(p.folder.is_absolute(), "Choose an absolute folder");
            let save = bing::Save {
                folder: &p.folder,
                quality: &p.resolution,
                metadata: p.save_metadata,
                overwrite: false,
                remaining: None,
                regional,
            };
            let http = bing::client();
            let mut count = 0;
            let mut skipped = 0;
            let mut errors = vec![];
            let active = || !stop.load(Ordering::Relaxed);
            for photo in photos {
                if !active() {
                    break;
                }
                match save.run(&http, &photo, &active) {
                    Ok(f) => {
                        if f.new {
                            count += 1
                        } else {
                            skipped += 1
                        }
                    }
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
        });
    }
    fn flags(&mut self, ui: &mut Ui, key: &str) {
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
                    "Keep in favorites and protect from automatic deletion"
                } else {
                    "Skip in daily downloads and rotation"
                })
                .clicked()
            {
                if let Err(e) = self.picks.toggle(key, favorite) {
                    self.message = e.to_string();
                }
                if !favorite && self.tab == Page::Browse {
                    self.selected[self.focus] = on;
                }
            }
        }
    }
    fn browse(&mut self, ui: &mut Ui) {
        let idle = self.busy.is_none();
        ui.horizontal(|ui| {
            ui.add_enabled_ui(idle, |ui| {
                let original = (self.day, self.region);
                if ui.button("‹").on_hover_text("Previous day").clicked() {
                    self.day = self.day.pred_opt().unwrap_or(self.day);
                }
                if ui
                    .button(self.day.format("%a, %d %b %Y").to_string())
                    .clicked()
                {
                    self.month = self.day.with_day(1);
                }
                if ui
                    .add_enabled(self.day < today(), Button::new("›"))
                    .on_hover_text("Next day")
                    .clicked()
                {
                    self.day += Duration::days(1);
                }
                if ui.button("Today").clicked() {
                    self.day = today();
                }
                let changed = feeds_menu(ui, &mut self.prefs.feeds);
                if changed {
                    self.remember();
                }
                if self.prefs.feeds.bing {
                    ComboBox::from_id_salt("region")
                        .width(127.)
                        .selected_text(REGIONS[self.region].1)
                        .show_ui(ui, |ui| {
                            for (i, (_, name)) in REGIONS.iter().enumerate() {
                                ui.selectable_value(&mut self.region, i, *name);
                            }
                        });
                }
                if ui.button("Refresh").clicked() || changed || original != (self.day, self.region)
                {
                    self.refresh();
                }
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(
                    RichText::new(&self.coverage).color(if self.errors.is_empty() {
                        MUTED
                    } else {
                        ACCENT
                    }),
                )
                .on_hover_text(&self.errors);
            });
        });
        ui.add_enabled_ui(idle, |ui| {
            if category_bar(ui, &mut self.prefs.feeds) {
                self.remember();
                self.refresh();
            }
        });
        let w = ui.available_width();
        let height = (ui.available_height() - 76.).max(310.);
        let left = (w * 0.28).clamp(235., 345.);
        ui.horizontal_top(|ui| {
            card().show(ui, |ui| {
                ui.vertical(|ui| {
                    ui.set_width(left - 32.);
                    ui.set_height(height - 32.);
                    ui.horizontal(|ui| {
                        title(ui, &format!("Photos  ·  {}", self.photos.len()));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let all = self.selected.iter().all(|v| *v);
                            if ui
                                .small_button(if all { "Clear" } else { "Select all" })
                                .clicked()
                            {
                                self.selected.fill(!all);
                            }
                        });
                    });
                    ui.add_space(3.);
                    ScrollArea::vertical().id_salt("thumbs").show(ui, |ui| {
                        for (i, p) in self.photos.iter().enumerate() {
                            let current = i == self.focus;
                            let (rect, _) = ui.allocate_exact_size(
                                vec2(ui.available_width(), 65.),
                                Sense::hover(),
                            );
                            ui.painter()
                                .rect_filled(rect, 9, if current { RAISED } else { CARD });
                            if current {
                                ui.painter().rect_filled(
                                    Rect::from_min_size(rect.min + vec2(0., 10.), vec2(3., 45.)),
                                    2,
                                    ACCENT,
                                );
                            }
                            let check = Rect::from_center_size(
                                rect.left_center() + vec2(18., 0.),
                                vec2(18., 24.),
                            );
                            ui.place(check, Checkbox::without_text(&mut self.selected[i]));
                            let tile = Rect::from_center_size(
                                rect.left_center() + vec2(76., 0.),
                                vec2(78., 50.),
                            );
                            if let Some(t) = &self.images[i] {
                                Image::new(t)
                                    .uv({
                                        let ratio = t.aspect_ratio() / tile.aspect_ratio();
                                        Rect::from_center_size(
                                            pos2(0.5, 0.5),
                                            vec2((1. / ratio).min(1.), ratio.min(1.)),
                                        )
                                    })
                                    .fit_to_exact_size(tile.size())
                                    .corner_radius(6)
                                    .paint_at(ui, tile);
                            }
                            let label = Rect::from_min_max(
                                rect.min + vec2(124., 4.),
                                rect.max - vec2(3., 28.),
                            );
                            ui.place(
                                label,
                                Label::new(RichText::new(caption(ui, p)).size(14.)).truncate(),
                            );
                            ui.painter()
                                .with_clip_rect(rect.intersect(ui.clip_rect()))
                                .text(
                                    rect.min + vec2(124., 45.),
                                    Align2::LEFT_CENTER,
                                    match p.provider {
                                        Provider::Library => "Cities · LoC".into(),
                                        Provider::Cleveland => "Art · Cleveland".into(),
                                        Provider::OpenArt => "Art · Open Art".into(),
                                        _ => p.source_label(),
                                    },
                                    FontId::proportional(12.5),
                                    source_color(p.provider),
                                );
                            if ui
                                .interact(
                                    Rect::from_min_max(rect.min + vec2(32., 0.), rect.max),
                                    ui.id().with(("pic", i)),
                                    Sense::click(),
                                )
                                .on_hover_text(format!(
                                    "{}\n{}",
                                    caption(ui, p),
                                    p.provider.description()
                                ))
                                .clicked()
                            {
                                self.focus = i;
                            }
                        }
                    });
                });
            });
            let right = ui.available_width();
            ui.vertical(|ui| {
                ui.set_width(right);
                let area = vec2(right, height - 109.);
                let (rect, _) = ui.allocate_exact_size(area, Sense::hover());
                ui.painter().rect_filled(rect, 14, CARD);
                if let Some(Some(t)) = self.images.get(self.focus) {
                    let size = t.size_vec2();
                    let scale = (area.x / size.x).min(area.y / size.y);
                    let target = Rect::from_center_size(rect.center(), size * scale);
                    Image::new(t).corner_radius(13).paint_at(ui, target);
                } else {
                    ui.painter().text(
                        rect.center(),
                        Align2::CENTER_CENTER,
                        self.busy.as_deref().unwrap_or(if self.preview_pending > 0 {
                            "Loading previews…"
                        } else {
                            "No preview"
                        }),
                        FontId::proportional(18.),
                        MUTED,
                    );
                }
                if let Some(p) = self.photos.get(self.focus).cloned() {
                    ui.horizontal(|ui| {
                        ui.add_sized(
                            [right - 215., 30.],
                            Label::new(RichText::new(caption(ui, &p)).size(21.).strong())
                                .truncate(),
                        )
                        .on_hover_text(caption(ui, &p));
                        self.flags(ui, &p.key());
                    });
                    ui.add(
                        Label::new(RichText::new(credit(ui, &p)).size(14.).color(MUTED)).truncate(),
                    )
                    .on_hover_text(credit(ui, &p));
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(if p.provider.category().is_some() {
                                p.source_label()
                            } else {
                                p.provider.label().into()
                            })
                            .color(source_color(p.provider))
                            .strong()
                            .size(14.),
                        )
                        .on_hover_text(p.provider.description());
                        if let Some((w, h)) = p.dimensions {
                            note(ui, format!("{w} × {h}"));
                        }
                        if !p.page.is_empty()
                            && ui.link("Source & credits").on_hover_text(&p.page).clicked()
                        {
                            self.show(platform::open_page(&p.page), "Opened source page");
                        }
                        if !p.regions.is_empty() {
                            ui.add(
                                Label::new(
                                    RichText::new(p.regions.join("   ·   "))
                                        .color(MUTED)
                                        .size(13.),
                                )
                                .truncate(),
                            )
                            .on_hover_text(p.regions.join(", "));
                        }
                    });
                }
            });
        });
        ui.separator();
        let count = self.selected.iter().filter(|&&v| v).count();
        ui.horizontal(|ui| {
            ui.add_enabled_ui(idle, |ui| {
                if ui.button("Save to…").clicked() {
                    self.pick(false);
                }
                let old = self.prefs.folder.clone();
                edit_path(ui, &mut self.prefs.folder, (w - 751.).max(100.));
                if old != self.prefs.folder {
                    self.remember();
                }
                if ui.button("Open").clicked() {
                    self.show(platform::open_folder(&self.prefs.folder), "Folder opened");
                }
                if ui
                    .checkbox(&mut self.prefs.save_metadata, "JSON")
                    .on_hover_text("Save photo details next to each image")
                    .changed()
                {
                    self.remember();
                }
                ui.add_enabled_ui(count > 0, |ui| {
                    if ui
                        .button(format!("Size · {}", quality(&self.prefs.resolution)))
                        .on_hover_text("Find sizes available for the selected photos")
                        .clicked()
                    {
                        let photos = self.chosen();
                        self.task("Checking available sizes…", move || {
                            Ok(Event::Sizes(bing::sizes(&bing::client(), &photos)))
                        });
                    }
                });
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if self.busy.as_deref() == Some("Downloading…") {
                    if ui.button("Cancel").clicked() {
                        self.stop.store(true, Ordering::Relaxed);
                    }
                } else {
                    ui.add_enabled_ui(idle && count > 0, |ui| {
                        if primary(ui, &format!("Download  ·  {count}")).clicked() {
                            self.download();
                        }
                    });
                }
                ui.add_enabled_ui(idle, |ui| {
                    if ui
                        .button("Next wallpaper")
                        .on_hover_text("Save and set the next photo from the chosen sources")
                        .clicked()
                    {
                        let prefs = self.prefs.clone();
                        let m = REGIONS[self.region].0;
                        let d = self.day;
                        self.task("Looking for the next wallpaper…", move || {
                            let (path, _) = library::next_photo(&prefs, m, d)?;
                            platform::apply(std::slice::from_ref(&path))?;
                            Ok(Event::Message(format!("Showing {}", path.display())))
                        });
                    }
                });
            });
        });
    }
    fn show(&mut self, r: Result<()>, success: &str) {
        self.message = r
            .map(|_| success.to_string())
            .unwrap_or_else(|e| format!("{e:#}"));
    }
    fn daily(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            title(ui, "Daily downloads");
            ui.checkbox(&mut self.plan.enabled, "Schedule daily downloads");
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if primary(ui, "Save changes").clicked() {
                    let result = self.plan.save();
                    self.show(
                        result,
                        if self.plan.enabled {
                            "Daily settings saved"
                        } else {
                            "Daily downloads are off"
                        },
                    );
                }
                if ui.button("Reset edits").clicked() {
                    self.plan = Plan::load().unwrap_or_else(|| Plan::for_prefs(&self.prefs));
                }
            });
        });
        note(
            ui,
            "The system starts each job when due. Close the picker and leave the tray off for zero idle app memory.",
        );
        ui.add_space(4.);
        ScrollArea::vertical().id_salt("daily").show(ui,|ui|{
            ui.add_enabled_ui(self.plan.enabled,|ui|{
                ui.vertical(|ui|{
                    card().show(ui,|ui|{
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui|{
                            title(ui,"Save daily photos");
                            if ui.button("Use picker settings").clicked(){
                                self.plan.folder=self.prefs.folder.clone();self.plan.quality=self.prefs.resolution.clone();self.plan.feeds=self.prefs.feeds;
                            }
                            if ui.add_enabled(self.busy.is_none(),Button::new("Choose folder…")).clicked(){self.pick(true);}
                            ComboBox::from_id_salt("daily-size").selected_text(quality(&self.plan.quality)).width(140.).show_ui(ui,|ui|{
                                for q in ["4k","highest","original"].into_iter().chain(bing::SIZES){ui.selectable_value(&mut self.plan.quality,q.to_string(),quality(q));}
                            });
                        });
                        ui.horizontal(|ui|{
                            feeds_menu(ui,&mut self.plan.feeds);
                            note(ui,"Best available saves original photos and prefers 4K for Bing.");
                        });
                        category_bar(ui,&mut self.plan.feeds);
                        edit_path(ui,&mut self.plan.folder,ui.available_width()-12.);
                    });
                    let p=&mut self.plan;
                    card().show(ui,|ui|{
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui|{
                            title(ui,"Desktop");
                            ui.checkbox(&mut p.set_desktop,"Set wallpaper daily");
                            ui.add_enabled_ui(p.set_desktop,|ui|{
                                ui.checkbox(&mut p.different,"Different photo on each display");
                            });
                        });
                        ui.add_enabled_ui(p.set_desktop,|ui|{
                            ui.vertical(|ui|{
                                ui.horizontal(|ui|{
                                    let mut rotate=p.rotation_minutes.is_some();
                                    if ui.checkbox(&mut rotate,"Rotate every").changed(){p.rotation_minutes=rotate.then_some(30);}
                                    if let Some(value)=&mut p.rotation_minutes{
                                        ui.add(DragValue::new(value).range(1..=1440).suffix(" min"));
                                    }
                                    ui.checkbox(&mut p.scheduled,"Morning and evening schedule");
                                });
                                if p.rotation_minutes.is_some()||p.scheduled{
                                    ui.horizontal_wrapped(|ui|{
                                        if p.scheduled{ui.label("From");ui.add(DragValue::new(&mut p.morning).range(0..=22).suffix(":00"));}
                                        source(ui,"day",&mut p.source);
                                        if p.scheduled{
                                            ui.label("From");ui.add(DragValue::new(&mut p.evening).range(1..=23).suffix(":00"));
                                            source(ui,"night",&mut p.evening_source);
                                        }
                                    });
                                    ui.horizontal_wrapped(|ui|{
                                        if p.source==Source::Custom||p.scheduled&&p.evening_source==Source::Custom{
                                            ui.label("Last");ui.add(DragValue::new(&mut p.custom_days).range(1..=3650).suffix(" days"));
                                        }
                                        ui.selectable_value(&mut p.order,crate::config::Order::Newest,"Newest first");
                                        ui.selectable_value(&mut p.order,crate::config::Order::Oldest,"Oldest first");
                                        ui.selectable_value(&mut p.order,crate::config::Order::Shuffle,"Shuffle");
                                    });
                                }
                            });
                        });
                    });
                    card().show(ui,|ui|{
                        ui.set_width(ui.available_width());
                        title(ui,"Storage");
                        ui.horizontal_wrapped(|ui|{
                            let mut cleanup=p.delete_after_days.is_some();
                            if ui.checkbox(&mut cleanup,"Delete daily downloads after").changed(){p.delete_after_days=cleanup.then_some(30);}
                            if let Some(days)=&mut p.delete_after_days{ui.add(DragValue::new(days).range(1..=3650).suffix(" days"));}
                            let mut cap=p.cap_mib.is_some();
                            if ui.checkbox(&mut cap,"Stop saving at").changed(){p.cap_mib=cap.then_some(1024);}
                            if let Some(limit)=&mut p.cap_mib{ui.add(DragValue::new(limit).range(1..=10_000_000).suffix(" MiB"));}
                        });
                        note(ui,"Deletion is permanent. Only unchanged daily files saved by this version are eligible. Favorites are protected.");
                    });
                    card().show(ui,|ui|{
                        ui.set_width(ui.available_width());
                        title(ui,"Background options");
                        ui.horizontal_wrapped(|ui|{
                            ui.checkbox(&mut p.battery,"Pause on battery");
                            ui.checkbox(&mut p.tray,"Keep tray icon running").on_hover_text("The optional tray stays in memory between scheduled jobs.");
                            ui.checkbox(&mut p.auto_update,"Download verified app updates daily");
                        });
                    });
                });
            });
        });
    }
    fn folder(&self) -> PathBuf {
        if self.daily_folder {
            self.plan.folder.clone()
        } else {
            self.prefs.folder.clone()
        }
    }
    fn rescan(&mut self) {
        self.pending_scan = self.busy.is_some();
        let dir = self.folder();
        self.task("Reading folder…", move || {
            Ok(Event::Files(library::scan(&dir)?))
        });
    }
    fn library(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            title(ui, "Library");
            ui.add_enabled_ui(self.busy.is_none(), |ui| {
                let old = self.daily_folder;
                ui.selectable_value(&mut self.daily_folder, false, "Picker folder");
                ui.selectable_value(&mut self.daily_folder, true, "Daily folder");
                if ui.button("Reload").clicked() || old != self.daily_folder {
                    self.rescan();
                }
            });
            if ui.button("Open").clicked() {
                self.show(platform::open_folder(&self.folder()), "Folder opened");
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                note(
                    ui,
                    format!(
                        "{} images  ·  {}",
                        self.files.len(),
                        platform::mib(self.files.iter().map(|f| f.size).sum())
                    ),
                );
            });
        });
        note(ui, self.folder().display().to_string());
        ui.horizontal_top(|ui|{
            let w=ui.available_width()*0.45;
            let height=ui.available_height().max(340.)-38.;
            card().show(ui,|ui|{
                ui.vertical(|ui|{
                ui.set_width(w-32.);ui.set_height(height);
                ui.horizontal(|ui|{
                    for (i,n) in ["All","Favorites","Excluded"].iter().enumerate(){ui.selectable_value(&mut self.filter,i,*n);}
                });
                let visible=self.files.iter().filter(|f|{
                    let key=library::key(&f.path);
                    match self.filter{1=>self.picks.favorites.contains(&key),2=>self.picks.hidden.contains(&key),_=>true}
                }).collect::<Vec<_>>();
                if visible.is_empty(){note(ui,"No matching photos in this folder.");}
                ScrollArea::vertical().show_rows(ui,32.,visible.len(),|ui,range|{
                    for i in range{
                        let item=visible[i];
                        let name=item.path.file_name().unwrap_or_default().to_string_lossy();
                        if ui.add_sized([ui.available_width()-8.,32.],Button::selectable(self.local.as_ref()==Some(&item.path),name.as_ref()).truncate()).on_hover_text(item.path.display().to_string()).clicked(){
                            self.local=Some(item.path.clone());
                            self.local_image=match crate::platform::decode(&item.path){
                                Ok(img)=>Some(texture(&self.ctx,img.thumbnail(600,400).into_rgba8())),
                                Err(e)=>{self.message=e.to_string();None}
                            };
                        }
                    }
                });
            });
            });
            ui.vertical(|ui|{
                ui.set_width(ui.available_width());
                if let Some(file)=self.local.clone(){
                    if let Some(t)=&self.local_image{ui.add(Image::new(t).max_size(vec2(ui.available_width(),height-100.)).corner_radius(12));}
                    ui.label(file.file_name().unwrap_or_default().to_string_lossy().as_ref());
                    ui.horizontal_wrapped(|ui|{
                        self.flags(ui,&library::key(&file));
                        if ui.button("Set wallpaper").clicked(){self.task("Updating desktop…",move||{platform::apply(&[file])?;Ok(Event::Message("Wallpaper set".into()))});}
                    });
                }else{
                    ui.add_space(44.);title(ui,"Your collection");
                    note(ui,"Select a photo to preview it, mark it as a favorite or exclude it from rotation.");
                }
            });
        });
    }
    fn system(&mut self, ui: &mut Ui) {
        self.ctx
            .request_repaint_after(std::time::Duration::from_secs(2));
        ScrollArea::vertical().id_salt("status").show(ui,|ui|{
            card().show(ui,|ui|{
                ui.set_width(ui.available_width());
                ui.horizontal(|ui|{
                    let running=Plan::load().is_some();
                    let status=worker::status();
                    let paused=worker::paused();
                    title(ui,if !running{"Daily downloads off"}else if paused{"Paused"}else if status.battery{"On battery"}else{"Daily downloads on"});
                    if running&&ui.button(if paused{"Resume"}else{"Pause"}).clicked(){self.show(worker::toggle(),"Updated");}
                    for (d,label) in [(-1,"Previous wallpaper"),(1,"Next wallpaper")]{
                        if ui.add_enabled(self.busy.is_none(),Button::new(label)).clicked(){
                            self.task("Updating desktop…",move||Ok(Event::Message(format!("Showing {}",worker::step(d)?.display()))));
                        }
                    }
                });
                let status=worker::status();
                if Plan::load().is_some() && !worker::paused(){
                    if let Ok(error)=std::fs::read_to_string(root().join("schedule-error.txt")){
                        ui.colored_label(ACCENT,error);
                    }else if platform::worker_ram("task.pid").is_some(){
                        note(ui,"A scheduled job is running");
                    }else if let Some(w)=crate::schedule::pending() && w.at>=now()-60 {
                        let next=chrono::DateTime::from_timestamp(w.at,0).unwrap_or_default().with_timezone(&chrono::Local);
                        note(ui,format!("Next scheduled job   ·   {}",next.format("%a, %d %b %H:%M:%S")));
                    }else{
                        note(ui,"No upcoming job found. Save Daily settings to restart scheduling.");
                    }
                }
                if status.checked!=0{
                    let time=chrono::DateTime::from_timestamp(status.checked,0).unwrap_or_default().with_timezone(&chrono::Local);
                    note(ui,format!("Last check {}   ·   {}",time.format("%d %b %H:%M"),status.message));
                    if !status.display.is_empty(){note(ui,status.display);}
                }
            });
            card().show(ui,|ui|{
                ui.set_width(ui.available_width());
                title(ui,"Memory");
                Grid::new("memory").num_columns(3).min_col_width(150.).show(ui,|ui|{
                    for label in ["Process","RAM now","Peak"]{note(ui,label);}ui.end_row();
                    let mut total=0;
                    for (label,measurement) in [("Picker",platform::ram(std::process::id())),("Tray",platform::worker_ram("tray.pid")),("Active task",platform::worker_ram("task.pid"))]{
                        ui.label(label);
                        if let Some((rss,peak))=measurement{total+=rss;ui.label(platform::mib(rss));ui.label(platform::mib(peak));}
                        else{note(ui,"Inactive");ui.label("—");}
                        ui.end_row();
                    }
                    ui.strong("Total now");ui.colored_label(ACCENT,platform::mib(total));ui.end_row();
                });
                note(ui,"The scheduler uses no idle app process. Shared memory can appear in multiple rows.");
            });
            card().show(ui,|ui|{
                ui.set_width(ui.available_width());
                ui.horizontal_wrapped(|ui|{
                    title(ui,&format!("Wallpapers  {}",update::VERSION));
                    if ui.add_enabled(self.busy.is_none(),Button::new("Check and download update")).clicked(){
                        self.task("Checking GitHub…",||Ok(Event::Message(update::run()?)));
                    }
                    let state=get::<update::Update>("update.json");
                    if let Some(file)=state.file&&let Some(dir)=file.parent()&&ui.button("Show download").clicked(){self.show(platform::open_folder(dir),"Folder opened");}
                });
                note(ui,"Updates come from GitHub. The app verifies the package and leaves installation to you.");
                note(ui,"Independent Rust app. Photo rights belong to the credited photographers.");
            });
        });
    }
    fn popups(&mut self) {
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
                                    d <= today() && self.busy.is_none(),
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
        if let Some(sizes) = self.sizes.clone() {
            let mut open = true;
            Window::new("Available sizes")
                .open(&mut open)
                .collapsible(false)
                .resizable(false)
                .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
                .show(&ctx, |ui| {
                    if sizes.is_empty() {
                        note(
                            ui,
                            "No common size could be verified. Try again or select fewer photos.",
                        );
                    } else {
                        note(ui, "Best available keeps each source’s native resolution.");
                        Grid::new("sizes").show(ui, |ui| {
                            for (i, q) in sizes.iter().enumerate() {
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
        CentralPanel::default()
            .frame(
                Frame::new()
                    .fill(BG)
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
                                        BG
                                    } else {
                                        MUTED
                                    }))
                                    .fill(if current { ACCENT } else { BG })
                                    .corner_radius(9),
                                )
                                .clicked()
                                && !current
                            {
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
                let status = self.busy.as_deref().unwrap_or(if self.message.is_empty() {
                    match self.tab {
                        Page::Daily => "Changes take effect when you save.",
                        Page::Browse => {
                            if self.prefs.feeds.has_openverse() {
                                providers::OPENVERSE_NOTICE
                            } else {
                                "Select photos with the checkboxes. Click a photo to preview it."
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
                                MUTED
                            } else {
                                ACCENT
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
