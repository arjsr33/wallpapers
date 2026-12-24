use super::{
    App,
    widgets::{
        card, category_bar, danger_card, edit_path, feeds_menu, note, primary, quality,
        source_combo, title,
    },
};
use crate::{bing, config::*, library::Ledger, platform, schedule};
use egui::*;
use std::{
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

pub(super) struct Cleanup {
    pub folder: PathBuf,
    pub days: Option<u32>,
    pub cancel: Arc<AtomicBool>,
    pub summary: Option<String>,
}

impl Drop for Cleanup {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

impl App {
    pub(super) fn invalidate_cleanup(&mut self) {
        if self.cleanup.as_ref().is_some_and(|scan| {
            scan.folder != self.plan.folder || scan.days != self.plan.delete_after_days
        }) {
            self.cleanup = None;
        }
    }
    fn inspect_cleanup(&mut self) {
        let plan = self.plan.clone();
        let picks = self.picks.clone();
        let cancel = Arc::new(AtomicBool::new(false));
        self.cleanup = Some(Cleanup {
            folder: plan.folder.clone(),
            days: plan.delete_after_days,
            cancel: cancel.clone(),
            summary: None,
        });
        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        self.jobs.cleanup.submit(move || {
            let active = || !cancel.load(Ordering::Relaxed);
            if !active() {
                return;
            }
            let text = match Ledger::load() {
                Ok(ledger) => match ledger.eligible_for_expiry(&plan, &picks, &active) {
                    Some((count, bytes)) => format!(
                        "{count} owned file(s) ({}) currently qualify for deletion.",
                        platform::mib(bytes)
                    ),
                    None => return,
                },
                Err(e) => format!("Could not inspect ledger: {e}"),
            };
            let _ = tx.send(Ok(super::Event::Cleanup(cancel, text)));
            ctx.request_repaint();
        });
    }
    pub(super) fn daily(&mut self, ui: &mut Ui) {
        self.invalidate_cleanup();
        let mut inspect = false;
        let pal = self.pal();
        let theme = self.prefs.theme;
        ui.horizontal(|ui| {
            title(ui, pal, "Daily downloads");
            ui.checkbox(&mut self.plan.enabled, "Schedule daily downloads");
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if primary(ui, pal, "Save changes").clicked() {
                    let result = self.plan.save();
                    self.cleanup = None;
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
                    self.cleanup = None;
                }
            });
        });
        let saved_active = Plan::load().is_some();
        let summary = if saved_active {
            let next_str = schedule::pending()
                .filter(|w| w.at >= now() - 60)
                .and_then(|w| chrono::DateTime::from_timestamp(w.at, 0))
                .map(|t| {
                    t.with_timezone(&chrono::Local)
                        .format("%a, %d %b %H:%M")
                        .to_string()
                })
                .unwrap_or_else(|| "pending save".into());
            format!(
                "Active · {} source(s) · Next run: {} · Cleanup: {} · Tray: {} · Auto-update: {}",
                self.plan.feeds.count(),
                next_str,
                self.plan
                    .delete_after_days
                    .map_or_else(|| "Off".into(), |d| format!("{d}d")),
                if self.plan.tray { "On" } else { "Off" },
                if self.plan.auto_update { "On" } else { "Off" },
            )
        } else {
            "Off · No background task, timer or login entry is registered until you enable and save.".into()
        };
        note(ui, pal, summary);
        ui.add_space(4.);
        ScrollArea::vertical().id_salt("daily").show(ui, |ui| {
            ui.add_enabled_ui(self.plan.enabled, |ui| {
                ui.vertical(|ui| {
                    card(pal).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            title(ui, pal, "Save daily photos");
                            if ui.button("Use picker settings").clicked() {
                                self.plan.folder = self.prefs.folder.clone();
                                self.plan.quality = self.prefs.resolution.clone();
                                self.plan.feeds = self.prefs.feeds;
                                self.plan.include_subfolders = self.prefs.include_subfolders;
                            }
                            if ui
                                .add_enabled(self.busy.is_none(), Button::new("Choose folder…"))
                                .clicked()
                            {
                                self.pick(true);
                            }
                            ComboBox::from_id_salt("daily-size")
                                .selected_text(quality(&self.plan.quality))
                                .width(140.)
                                .show_ui(ui, |ui| {
                                    for q in ["4k", "highest", "original"]
                                        .into_iter()
                                        .chain(bing::SIZES)
                                    {
                                        ui.selectable_value(
                                            &mut self.plan.quality,
                                            q.to_string(),
                                            quality(q),
                                        );
                                    }
                                });
                        });
                        ui.horizontal(|ui| {
                            feeds_menu(ui, pal, theme, &mut self.plan.feeds);
                            note(
                                ui,
                                pal,
                                "Best available saves original photos and prefers 4K for Bing.",
                            );
                        });
                        category_bar(ui, &mut self.plan.feeds);
                        edit_path(ui, &mut self.plan.folder, ui.available_width() - 12.);
                    });
                    self.invalidate_cleanup();
                    let p = &mut self.plan;
                    card(pal).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            title(ui, pal, "Desktop");
                            ui.checkbox(&mut p.set_desktop, "Set wallpaper daily");
                            ui.add_enabled_ui(p.set_desktop, |ui| {
                                ui.checkbox(&mut p.different, "Different photo on each display");
                            });
                        });
                        ui.add_enabled_ui(p.set_desktop, |ui| {
                            ui.vertical(|ui| {
                                ui.horizontal(|ui| {
                                    let mut rotate = p.rotation_minutes.is_some();
                                    if ui.checkbox(&mut rotate, "Rotate every").changed() {
                                        p.rotation_minutes = rotate.then_some(30);
                                    }
                                    if let Some(value) = &mut p.rotation_minutes {
                                        ui.add(
                                            DragValue::new(value)
                                                .range(1..=1440)
                                                .suffix(" min"),
                                        );
                                    }
                                    ui.checkbox(&mut p.scheduled, "Morning and evening schedule");
                                });
                                if p.rotation_minutes.is_some() || p.scheduled {
                                    ui.horizontal_wrapped(|ui| {
                                        if p.scheduled {
                                            ui.label("From");
                                            ui.add(
                                                DragValue::new(&mut p.morning)
                                                    .range(0..=22)
                                                    .suffix(":00"),
                                            );
                                        }
                                        source_combo(ui, "day", &mut p.source);
                                        if p.scheduled {
                                            ui.label("From");
                                            ui.add(
                                                DragValue::new(&mut p.evening)
                                                    .range(1..=23)
                                                    .suffix(":00"),
                                            );
                                            source_combo(ui, "night", &mut p.evening_source);
                                        }
                                    });
                                    ui.horizontal_wrapped(|ui| {
                                        if p.source == Source::Custom
                                            || p.scheduled && p.evening_source == Source::Custom
                                        {
                                            ui.label("Last");
                                            ui.add(
                                                DragValue::new(&mut p.custom_days)
                                                    .range(1..=3650)
                                                    .suffix(" days"),
                                            );
                                        }
                                        ui.selectable_value(
                                            &mut p.order,
                                            crate::config::Order::Newest,
                                            "Newest first",
                                        );
                                        ui.selectable_value(
                                            &mut p.order,
                                            crate::config::Order::Oldest,
                                            "Oldest first",
                                        );
                                        ui.selectable_value(
                                            &mut p.order,
                                            crate::config::Order::Shuffle,
                                            "Shuffle",
                                        );
                                        ui.checkbox(&mut p.include_subfolders, "Include subfolders")
                                            .on_hover_text(
                                                "Include subdirectories when rotating folder collections",
                                            );
                                    });
                                }
                            });
                        });
                    });
                    let storage_frame = if p.delete_after_days.is_some() {
                        danger_card(pal)
                    } else {
                        card(pal)
                    };
                    storage_frame.show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        title(ui, pal, "Storage & automatic deletion");
                        ui.horizontal_wrapped(|ui| {
                            let mut cleanup = p.delete_after_days.is_some();
                            if ui
                                .checkbox(&mut cleanup, "Delete daily downloads after")
                                .changed()
                            {
                                p.delete_after_days = cleanup.then_some(30);
                                self.cleanup = None;
                            }
                            if let Some(days) = &mut p.delete_after_days
                                && ui
                                    .add(DragValue::new(days).range(1..=3650).suffix(" days"))
                                    .changed()
                            {
                                self.cleanup = None;
                            }
                            let mut cap = p.cap_mib.is_some();
                            if ui.checkbox(&mut cap, "Stop saving at").changed() {
                                p.cap_mib = cap.then_some(1024);
                            }
                            if let Some(limit) = &mut p.cap_mib {
                                ui.add(
                                    DragValue::new(limit)
                                        .range(1..=10_000_000)
                                        .suffix(" MiB"),
                                );
                            }
                            if p.delete_after_days.is_some()
                                && ui
                                    .button("Preview eligible files")
                                    .on_hover_text(
                                        "Check how many owned files currently qualify for deletion without deleting anything",
                                    )
                                    .clicked()
                            {
                                inspect = true;
                            }
                        });
                        if let Some(scan) = &self.cleanup {
                            if let Some(summary) = &scan.summary {
                                ui.colored_label(pal.danger, summary);
                            } else {
                                ui.horizontal(|ui| {
                                    ui.label("Checking daily files…");
                                    if ui.button("Cancel inspection").clicked() {
                                        self.cleanup = None;
                                    }
                                });
                            }
                        }
                        note(
                            ui,
                            pal,
                            "Deletion is permanent and disabled by default. Only unchanged daily files saved by Wallpapers in this folder are eligible. Personal photos, manual downloads, edited files and favorites are protected.",
                        );
                    });
                    card(pal).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        title(ui, pal, "Background options");
                        ui.horizontal_wrapped(|ui| {
                            ui.checkbox(&mut self.plan.battery, "Pause on battery");
                            ui.checkbox(&mut self.plan.tray, "Keep tray icon running")
                                .on_hover_text(
                                    "The optional tray stays in memory between scheduled jobs.",
                                );
                            ui.checkbox(
                                &mut self.plan.auto_update,
                                "Download verified app updates daily",
                            );
                        });
                    });
                });
            });
        });
        if inspect {
            self.inspect_cleanup();
        }
    }
}
