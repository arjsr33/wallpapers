use super::{
    App, Event,
    widgets::{apply_theme, card, note, title},
};
use crate::{config::*, library::Ledger, platform, update, worker};
use egui::*;

impl App {
    pub(super) fn system(&mut self, ui: &mut Ui) {
        let pal = self.pal();
        self.ctx
            .request_repaint_after(std::time::Duration::from_secs(2));
        ScrollArea::vertical().id_salt("status").show(ui, |ui| {
            card(pal).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    let running = Plan::load().is_some();
                    let status = worker::status();
                    let paused = worker::paused();
                    title(
                        ui,
                        pal,
                        if !running {
                            "Daily downloads off"
                        } else if paused {
                            "Paused"
                        } else if status.battery {
                            "On battery"
                        } else {
                            "Daily downloads on"
                        },
                    );
                    if running
                        && ui
                            .button(if paused { "Resume" } else { "Pause" })
                            .clicked()
                    {
                        self.show(worker::toggle(), "Updated");
                    }
                    for (d, label) in [(-1, "Previous wallpaper"), (1, "Next wallpaper")] {
                        if ui
                            .add_enabled(self.busy.is_none(), Button::new(label))
                            .clicked()
                        {
                            self.task("Updating desktop…", move || {
                                Ok(Event::Message(format!(
                                    "Showing {}",
                                    worker::step(d)?.display()
                                )))
                            });
                        }
                    }
                });
                let status = worker::status();
                if Plan::load().is_some() && !worker::paused() {
                    if let Ok(error) = std::fs::read_to_string(root().join("schedule-error.txt")) {
                        ui.colored_label(pal.accent, error);
                    } else if platform::worker_ram("task.pid").is_some() {
                        note(ui, pal, "A scheduled job is running");
                    } else if let Some(w) = crate::schedule::pending()
                        && w.at >= now() - 60
                    {
                        let next = chrono::DateTime::from_timestamp(w.at, 0)
                            .unwrap_or_default()
                            .with_timezone(&chrono::Local);
                        note(
                            ui,
                            pal,
                            format!(
                                "Next scheduled job   ·   {}",
                                next.format("%a, %d %b %H:%M:%S")
                            ),
                        );
                    } else {
                        note(
                            ui,
                            pal,
                            "No upcoming job found. Save Daily settings to restart scheduling.",
                        );
                    }
                }
                if status.checked != 0 {
                    let time = chrono::DateTime::from_timestamp(status.checked, 0)
                        .unwrap_or_default()
                        .with_timezone(&chrono::Local);
                    note(
                        ui,
                        pal,
                        format!(
                            "Last check {}   ·   {}",
                            time.format("%d %b %H:%M"),
                            status.message
                        ),
                    );
                    if !status.display.is_empty() {
                        note(ui, pal, status.display);
                    }
                }
                if let Ok(last_err) = std::fs::read_to_string(root().join("last-error.txt"))
                    && !last_err.trim().is_empty()
                {
                    ui.colored_label(pal.danger, format!("Last background error: {}", last_err.trim()));
                }
            });
            card(pal).show(ui, |ui| {
                ui.set_width(ui.available_width());
                title(ui, pal, "Memory");
                Grid::new("memory")
                    .num_columns(3)
                    .min_col_width(150.)
                    .show(ui, |ui| {
                        for label in ["Process", "RAM now", "Peak"] {
                            note(ui, pal, label);
                        }
                        ui.end_row();
                        let mut total = 0;
                        for (label, measurement) in [
                            ("Picker", platform::ram(std::process::id())),
                            ("Tray", platform::worker_ram("tray.pid")),
                            ("Active task", platform::worker_ram("task.pid")),
                        ] {
                            ui.label(label);
                            if let Some((rss, peak)) = measurement {
                                total += rss;
                                ui.label(platform::mib(rss));
                                ui.label(platform::mib(peak));
                            } else {
                                note(ui, pal, "Inactive");
                                ui.label("—");
                            }
                            ui.end_row();
                        }
                        ui.strong("Total now");
                        ui.colored_label(pal.accent, platform::mib(total));
                        ui.end_row();
                    });
                note(
                    ui,
                    pal,
                    "The scheduler uses no idle app process. Shared memory can appear in multiple rows.",
                );
            });
            card(pal).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal_wrapped(|ui| {
                    title(ui, pal, &format!("Wallpapers  {}", update::VERSION));
                    ui.label(RichText::new(platform::os_summary()).color(pal.muted).size(14.));
                    if ui
                        .add_enabled(self.busy.is_none(), Button::new("Check and download update"))
                        .clicked()
                    {
                        self.task("Checking GitHub…", || Ok(Event::Message(update::run()?)));
                    }
                    let state = get::<update::Update>("update.json");
                    if let Some(file) = state.file
                        && let Some(dir) = file.parent()
                        && ui.button("Show download").clicked()
                    {
                        self.show(platform::open_folder(dir), "Folder opened");
                    }
                });
                let state = get::<update::Update>("update.json");
                if !state.message.is_empty() {
                    note(ui, pal, state.message);
                }
                ui.horizontal_wrapped(|ui| {
                    note(ui, pal, "Appearance:");
                    let mut theme = self.prefs.theme;
                    ui.selectable_value(&mut theme, crate::config::Theme::Dark, "Dark");
                    ui.selectable_value(&mut theme, crate::config::Theme::Light, "Light");
                    if theme != self.prefs.theme {
                        self.prefs.theme = theme;
                        apply_theme(&self.ctx, theme);
                        self.remember();
                    }
                    ui.separator();
                    let data_dir = root();
                    if ui
                        .button("Open data folder")
                        .on_hover_text(data_dir.display().to_string())
                        .clicked()
                    {
                        self.show(platform::open_folder(&data_dir), "Data folder opened");
                    }
                    if ui.button("Export third-party notices").clicked() {
                        let dest = root().join("ThirdPartyNotices.txt");
                        let res = write(&dest, include_bytes!("../../ThirdPartyNotices.txt"));
                        self.show(
                            res,
                            &format!("Saved notices to {}", dest.display()),
                        );
                    }
                });
                let tracked = Ledger::load().map(|l| l.records.len()).unwrap_or(0);
                note(
                    ui,
                    pal,
                    format!(
                        "Data directory: {}  ·  Tracked daily downloads: {}",
                        root().display(),
                        tracked
                    ),
                );
                if let Some(conflict) = &self.launcher_warning {
                    ui.colored_label(pal.accent, conflict);
                }
                note(
                    ui,
                    pal,
                    "Updates come from GitHub. The app verifies the package digest and leaves installation to you.",
                );
                note(
                    ui,
                    pal,
                    "Independent Rust app. Photo rights belong to the credited photographers.",
                );
            });
        });
    }
}
