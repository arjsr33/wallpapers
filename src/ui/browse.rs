use super::{
    App, Event,
    widgets::{
        caption, card, category_bar, credit, edit_path, feeds_menu, note, primary, quality,
        source_color, title,
    },
};
use crate::{
    bing::{self, REGIONS},
    config::today,
    library, platform,
    providers::Provider,
};
use chrono::{Datelike, Duration};
use egui::*;
use std::sync::atomic::Ordering;

impl App {
    pub(super) fn browse(&mut self, ui: &mut Ui) {
        let pal = self.pal();
        let theme = self.prefs.theme;
        let idle = self.busy.is_none();
        ui.horizontal(|ui| {
            let original = (self.day, self.region);
            // Allow changing date/source unless a download or folder dialog is active.
            let nav_enabled = self.busy.as_deref() != Some("Downloading…")
                && self.busy.as_deref() != Some("Choosing folder…");
            ui.add_enabled_ui(nav_enabled, |ui| {
                if ui
                    .button("‹")
                    .on_hover_text("Previous day (Alt+Left)")
                    .clicked()
                {
                    self.day = self.day.pred_opt().unwrap_or(self.day);
                }
                if ui
                    .button(self.day.format("%a, %d %b %Y").to_string())
                    .on_hover_text("Open calendar")
                    .clicked()
                {
                    self.month = self.day.with_day(1);
                }
                if ui
                    .add_enabled(self.day < today(), Button::new("›"))
                    .on_hover_text("Next day (Alt+Right)")
                    .clicked()
                {
                    self.day += Duration::days(1);
                }
                if ui.button("Today").clicked() {
                    self.day = today();
                }
                let changed = feeds_menu(ui, pal, theme, &mut self.prefs.feeds);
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
                if ui.button("Refresh").on_hover_text("Reload (R)").clicked()
                    || changed
                    || original != (self.day, self.region)
                {
                    self.refresh();
                }
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(
                    RichText::new(&self.coverage).color(if self.errors.is_empty() {
                        pal.muted
                    } else {
                        pal.accent
                    }),
                )
                .on_hover_text(if self.errors.is_empty() {
                    "All enabled feeds responded"
                } else {
                    &self.errors
                });
            });
        });
        let nav_enabled = self.busy.as_deref() != Some("Downloading…")
            && self.busy.as_deref() != Some("Choosing folder…");
        ui.horizontal(|ui| {
            ui.add_enabled_ui(nav_enabled, |ui| {
                if category_bar(ui, &mut self.prefs.feeds) {
                    self.remember();
                    self.refresh();
                }
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let mut grid = self.prefs.grid_view;
                if ui
                    .selectable_label(grid, "Grid")
                    .on_hover_text("Compact thumbnail grid")
                    .clicked()
                {
                    grid = true;
                }
                if ui
                    .selectable_label(!grid, "List")
                    .on_hover_text("Detailed list")
                    .clicked()
                {
                    grid = false;
                }
                if grid != self.prefs.grid_view {
                    self.prefs.grid_view = grid;
                    self.remember();
                }
            });
        });
        let w = ui.available_width();
        let height = (ui.available_height() - 76.).max(310.);
        let left = (w * 0.30).clamp(248., 365.);
        ui.horizontal_top(|ui| {
            card(pal).show(ui, |ui| {
                ui.vertical(|ui| {
                    ui.set_width(left - 32.);
                    ui.set_height(height - 32.);
                    ui.horizontal(|ui| {
                        title(ui, pal, &format!("Photos  ·  {}", self.photos.len()));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let all = !self.selected.is_empty() && self.selected.iter().all(|v| *v);
                            if ui
                                .add_enabled(
                                    !self.photos.is_empty(),
                                    Button::new(if all { "Clear" } else { "Select all" }).small(),
                                )
                                .clicked()
                            {
                                self.selected.fill(!all);
                            }
                        });
                    });
                    ui.add_space(3.);
                    ScrollArea::vertical().id_salt("thumbs").show(ui, |ui| {
                        if self.prefs.grid_view {
                            self.browse_grid(ui, pal, theme);
                        } else {
                            self.browse_list(ui, pal, theme);
                        }
                    });
                });
            });
            let right = ui.available_width();
            ui.vertical(|ui| {
                ui.set_width(right);
                let area = vec2(right, height - 115.);
                let (rect, _) = ui.allocate_exact_size(area, Sense::hover());
                ui.painter().rect_filled(rect, 14, pal.card);
                let hero_tex = self
                    .hero
                    .as_ref()
                    .filter(|(idx, _)| *idx == self.focus)
                    .map(|(_, t)| t)
                    .or_else(|| self.thumbs.get(self.focus).and_then(|t| t.as_ref()));
                if let Some(t) = hero_tex {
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
                        } else if self.photos.is_empty() {
                            "No photos for this selection"
                        } else {
                            "No preview"
                        }),
                        FontId::proportional(18.),
                        pal.muted,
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
                        Label::new(RichText::new(credit(ui, &p)).size(14.).color(pal.muted))
                            .truncate(),
                    )
                    .on_hover_text(credit(ui, &p));
                    ui.horizontal_wrapped(|ui| {
                        ui.label(
                            RichText::new(if p.provider.category().is_some() {
                                p.source_label()
                            } else {
                                p.provider.label().into()
                            })
                            .color(source_color(p.provider, theme))
                            .strong()
                            .size(14.),
                        )
                        .on_hover_text(p.provider.description());
                        Frame::new()
                            .fill(pal.badge_bg)
                            .corner_radius(5)
                            .inner_margin(Margin::symmetric(6, 2))
                            .show(ui, |ui| {
                                ui.label(
                                    RichText::new(p.provider.selection_kind())
                                        .size(11.5)
                                        .color(pal.muted),
                                )
                                .on_hover_text(if p.provider.is_editorial() {
                                    "Officially selected by this provider for this date."
                                } else {
                                    "Selected by Wallpapers from an open collection using the calendar date."
                                });
                            });
                        if let Some((w, h)) = p.dimensions {
                            note(ui, pal, format!("{w} × {h}"));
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
                                        .color(pal.muted)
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
                        let http = self.http.clone();
                        self.task("Checking available sizes…", move || {
                            Ok(Event::Sizes(bing::analyze_sizes(&http, &photos)))
                        });
                    }
                });
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if self.downloading {
                    if ui.button("Cancel").clicked() {
                        self.stop.store(true, Ordering::Relaxed);
                    }
                } else {
                    ui.add_enabled_ui(idle && count > 0, |ui| {
                        if primary(ui, pal, &format!("Download  ·  {count}")).clicked() {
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

    fn browse_list(
        &mut self,
        ui: &mut Ui,
        pal: super::widgets::Palette,
        theme: crate::config::Theme,
    ) {
        let mut new_focus = None;
        for (i, p) in self.photos.iter().enumerate() {
            let current = i == self.focus;
            let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 65.), Sense::hover());
            ui.painter()
                .rect_filled(rect, 9, if current { pal.raised } else { pal.card });
            if current {
                ui.painter().rect_filled(
                    Rect::from_min_size(rect.min + vec2(0., 10.), vec2(3., 45.)),
                    2,
                    pal.accent,
                );
            }
            let check = Rect::from_center_size(rect.left_center() + vec2(18., 0.), vec2(18., 24.));
            ui.place(check, Checkbox::without_text(&mut self.selected[i]));
            let tile = Rect::from_center_size(rect.left_center() + vec2(76., 0.), vec2(78., 50.));
            if let Some(t) = &self.thumbs[i] {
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
            } else {
                ui.painter().rect_filled(tile, 6, pal.badge_bg);
            }
            let label = Rect::from_min_max(rect.min + vec2(124., 4.), rect.max - vec2(3., 28.));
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
                    source_color(p.provider, theme),
                );
            if ui
                .interact(
                    Rect::from_min_max(rect.min + vec2(32., 0.), rect.max),
                    ui.id().with(("pic", i)),
                    Sense::click(),
                )
                .on_hover_text(format!(
                    "{}\n{}\n{}",
                    caption(ui, p),
                    p.provider.description(),
                    p.provider.selection_kind()
                ))
                .clicked()
            {
                new_focus = Some(i);
            }
        }
        if let Some(i) = new_focus {
            self.set_focus(i);
        }
    }

    fn browse_grid(
        &mut self,
        ui: &mut Ui,
        pal: super::widgets::Palette,
        theme: crate::config::Theme,
    ) {
        let mut new_focus = None;
        let cols = 2usize;
        let avail = ui.available_width();
        let cell_w = ((avail - 8.) / cols as f32).max(100.);
        let cell_h = 98.;
        let total = self.photos.len();
        for row in (0..total).step_by(cols) {
            ui.horizontal(|ui| {
                for i in row..(row + cols).min(total) {
                    let p = &self.photos[i];
                    let current = i == self.focus;
                    let (rect, _) = ui.allocate_exact_size(vec2(cell_w, cell_h), Sense::hover());
                    ui.painter()
                        .rect_filled(rect, 9, if current { pal.raised } else { pal.card });
                    if current {
                        ui.painter().rect_stroke(
                            rect,
                            9,
                            Stroke::new(1.5_f32, pal.accent),
                            StrokeKind::Inside,
                        );
                    }
                    let tile = Rect::from_min_max(
                        rect.min + vec2(6., 6.),
                        pos2(rect.max.x - 6., rect.min.y + 68.),
                    );
                    if let Some(t) = &self.thumbs[i] {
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
                    } else {
                        ui.painter().rect_filled(tile, 6, pal.badge_bg);
                    }
                    let check = Rect::from_min_size(rect.min + vec2(8., 72.), vec2(18., 20.));
                    ui.place(check, Checkbox::without_text(&mut self.selected[i]));
                    ui.painter()
                        .with_clip_rect(rect.intersect(ui.clip_rect()))
                        .text(
                            rect.min + vec2(30., 82.),
                            Align2::LEFT_CENTER,
                            p.provider.label(),
                            FontId::proportional(12.0),
                            source_color(p.provider, theme),
                        );
                    if ui
                        .interact(tile, ui.id().with(("grid-pic", i)), Sense::click())
                        .on_hover_text(format!("{}\n{}", caption(ui, p), p.provider.description()))
                        .clicked()
                    {
                        new_focus = Some(i);
                    }
                }
            });
        }
        if let Some(i) = new_focus {
            self.set_focus(i);
        }
    }
}
