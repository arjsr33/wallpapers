use super::{
    App, Event,
    widgets::{card, note, title},
};
use crate::{library, platform, providers::Provider};
use egui::*;

// Baseline JPEGs can be downsampled in the inverse DCT before allocating
// RGB pixels. Avoid full-sized 4K/8K buffers for ordinary camera photos.
fn scaled_jpeg(path: &std::path::Path) -> anyhow::Result<(image::DynamicImage, (u32, u32))> {
    use jpeg_decoder::{CodingProcess, Decoder, PixelFormat};
    let mut decoder = Decoder::new(std::io::BufReader::new(std::fs::File::open(path)?));
    decoder.read_info()?;
    let info = decoder
        .info()
        .ok_or_else(|| anyhow::anyhow!("Missing JPEG dimensions"))?;
    let dims = (u32::from(info.width), u32::from(info.height));
    anyhow::ensure!(
        info.coding_process == CodingProcess::DctSequential
            && info.pixel_format == PixelFormat::RGB24
            && u64::from(dims.0) * u64::from(dims.1) <= 64_000_000,
        "Use the standard decoder"
    );
    let (w, h) = decoder.scale(800, 520)?;
    decoder.set_max_decoding_buffer_size(8 * 1024 * 1024);
    let rgb = image::RgbImage::from_raw(w.into(), h.into(), decoder.decode()?)
        .ok_or_else(|| anyhow::anyhow!("Invalid JPEG data"))?;
    Ok((rgb.into(), dims))
}

pub(super) fn local_preview(
    path: &std::path::Path,
) -> anyhow::Result<(image::RgbaImage, (u32, u32))> {
    let (img, dims) = match scaled_jpeg(path) {
        Ok(scaled) => scaled,
        Err(_) => {
            let img = platform::decode(path)?;
            let dims = (img.width(), img.height());
            (img, dims)
        }
    };
    Ok((img.thumbnail(800, 520).into_rgba8(), dims))
}

#[cfg(test)]
#[test]
fn jpeg_preview_limits_pixels_preserves_dimensions_and_falls_back_for_png() {
    let temp = tempfile::tempdir().unwrap();
    let jpg = temp.path().join("picture.jpg");
    image::RgbImage::new(1920, 1080).save(&jpg).unwrap();
    let (intermediate, dims) = scaled_jpeg(&jpg).unwrap();
    assert_eq!(dims, (1920, 1080));
    assert!(intermediate.width() < dims.0);
    let (thumb, original) = local_preview(&jpg).unwrap();
    assert_eq!(original, dims);
    assert_eq!(thumb.dimensions(), (800, 450));
    let png = temp.path().join("picture.png");
    image::RgbImage::new(120, 180).save(&png).unwrap();
    assert_eq!(local_preview(&png).unwrap().1, (120, 180));
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum LibrarySort {
    Newest,
    Oldest,
    Largest,
    Name,
}
impl LibrarySort {
    const ALL: [Self; 4] = [Self::Newest, Self::Oldest, Self::Largest, Self::Name];
    fn label(self) -> &'static str {
        match self {
            Self::Newest => "Newest",
            Self::Oldest => "Oldest",
            Self::Largest => "Largest",
            Self::Name => "Name",
        }
    }
}

impl App {
    pub(super) fn library(&mut self, ui: &mut Ui) {
        let pal = self.pal();
        ui.horizontal(|ui| {
            title(ui, pal, "Library");
            ui.add_enabled_ui(self.busy.is_none(), |ui| {
                let old = self.daily_folder;
                ui.selectable_value(&mut self.daily_folder, false, "Picker folder");
                ui.selectable_value(&mut self.daily_folder, true, "Daily folder");
                if ui.button("Reload").clicked() || old != self.daily_folder {
                    self.rescan();
                }
                if ui
                    .checkbox(&mut self.prefs.include_subfolders, "Subfolders")
                    .on_hover_text("Also scan visible subdirectories (up to 4 levels deep)")
                    .changed()
                {
                    self.remember();
                    self.rescan();
                }
            });
            if ui.button("Open").clicked() {
                self.show(platform::open_folder(&self.folder()), "Folder opened");
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                note(
                    ui,
                    pal,
                    format!(
                        "{} images  ·  {}",
                        self.files.len(),
                        platform::mib(self.files.iter().map(|f| f.size).sum())
                    ),
                );
            });
        });
        note(ui, pal, self.folder().display().to_string());
        ui.horizontal_top(|ui| {
            let w = ui.available_width() * 0.45;
            let height = ui.available_height().max(340.) - 38.;
            card(pal).show(ui, |ui| {
                ui.vertical(|ui| {
                    ui.set_width(w - 32.);
                    ui.set_height(height);
                    ui.horizontal(|ui| {
                        for (i, n) in ["All", "Favorites", "Excluded"].iter().enumerate() {
                            ui.selectable_value(&mut self.filter, i, *n);
                        }
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ComboBox::from_id_salt("lib-sort")
                                .width(88.)
                                .selected_text(self.library_sort.label())
                                .show_ui(ui, |ui| {
                                    for s in LibrarySort::ALL {
                                        ui.selectable_value(&mut self.library_sort, s, s.label());
                                    }
                                });
                        });
                    });
                    ui.add(
                        TextEdit::singleline(&mut self.library_search)
                            .desired_width(ui.available_width())
                            .hint_text("Filter by filename, date or source…"),
                    );
                    let query = self.library_search.trim().to_ascii_lowercase();
                    let mut visible: Vec<&library::Item> = self
                        .files
                        .iter()
                        .filter(|f| {
                            let key = library::key(&f.path);
                            let tab_ok = match self.filter {
                                1 => self.picks.favorites.contains(&key),
                                2 => self.picks.hidden.contains(&key),
                                _ => true,
                            };
                            if !tab_ok {
                                return false;
                            }
                            if query.is_empty() {
                                return true;
                            }
                            let name = f
                                .path
                                .file_name()
                                .unwrap_or_default()
                                .to_string_lossy()
                                .to_ascii_lowercase();
                            name.contains(&query) || key.to_ascii_lowercase().contains(&query)
                        })
                        .collect();
                    match self.library_sort {
                        LibrarySort::Newest => {}
                        LibrarySort::Oldest => visible.reverse(),
                        LibrarySort::Largest => {
                            visible.sort_unstable_by_key(|a| std::cmp::Reverse(a.size))
                        }
                        LibrarySort::Name => visible.sort_unstable_by(|a, b| {
                            a.path.file_name().cmp(&b.path.file_name())
                        }),
                    }
                    if visible.is_empty() {
                        note(ui, pal, "No matching photos in this folder.");
                    }
                    let mut clicked_path = None;
                    ScrollArea::vertical().show_rows(ui, 32., visible.len(), |ui, range| {
                        for i in range {
                            let item = visible[i];
                            let name = item.path.file_name().unwrap_or_default().to_string_lossy();
                            if ui
                                .add_sized(
                                    [ui.available_width() - 8., 32.],
                                    Button::selectable(
                                        self.local.as_ref() == Some(&item.path),
                                        name.as_ref(),
                                    )
                                    .truncate(),
                                )
                                .on_hover_text(format!(
                                    "{}\n{}  ·  {}",
                                    item.path.display(),
                                    item.day,
                                    platform::mib(item.size)
                                ))
                                .clicked()
                            {
                                clicked_path = Some(item.path.clone());
                            }
                        }
                    });
                    if let Some(path) = clicked_path {
                        self.select_local(path);
                    }
                });
            });
            ui.vertical(|ui| {
                ui.set_width(ui.available_width());
                if let Some(file) = self.local.clone() {
                    if let Some(t) = &self.local_image {
                        ui.add(
                            Image::new(t)
                                .max_size(vec2(ui.available_width(), height - 125.))
                                .corner_radius(12),
                        );
                    } else if self.local_loading {
                        note(ui, pal, "Decoding local preview…");
                    }
                    ui.label(
                        RichText::new(file.file_name().unwrap_or_default().to_string_lossy().as_ref())
                            .strong(),
                    );
                    let item_meta = self.files.iter().find(|f| f.path == file);
                    let key_str = library::key(&file);
                    let provider_label = key_str
                        .split_once(':')
                        .map(|(p, id)| {
                            let detected = Provider::for_id(id);
                            if detected.label().eq_ignore_ascii_case(p) {
                                detected.label()
                            } else {
                                "Local photo"
                            }
                        })
                        .unwrap_or("Local photo");
                    let mut meta_parts = vec![provider_label.to_owned()];
                    if let Some((w, h)) = self.local_dims {
                        meta_parts.push(format!("{w} × {h}"));
                    }
                    if let Some(it) = item_meta {
                        meta_parts.push(platform::mib(it.size));
                        meta_parts.push(it.day.to_string());
                    }
                    note(ui, pal, meta_parts.join("  ·  "));
                    ui.horizontal_wrapped(|ui| {
                        self.flags(ui, &key_str);
                        if ui.button("Set wallpaper").clicked() {
                            let target = file.clone();
                            self.task("Updating desktop…", move || {
                                platform::apply(&[target])?;
                                Ok(Event::Message("Wallpaper set".into()))
                            });
                        }
                        if let Some(parent) = file.parent()
                            && ui.button("Open folder").clicked()
                        {
                            self.show(platform::open_folder(parent), "Folder opened");
                        }
                    });
                } else {
                    ui.add_space(44.);
                    title(ui, pal, "Your collection");
                    note(
                        ui,
                        pal,
                        "Select a photo to preview it, inspect dimensions, mark it as a favorite or exclude it from rotation.",
                    );
                }
            });
        });
    }
}
