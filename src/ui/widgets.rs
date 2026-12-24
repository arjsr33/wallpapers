use crate::{
    bing::Photo,
    config::{Source, Theme},
    providers::{Category, Feeds, Provider},
};
use egui::{Color32 as Color, *};
use std::path::PathBuf;

#[derive(Clone, Copy)]
pub(super) struct Palette {
    pub bg: Color,
    pub card: Color,
    pub raised: Color,
    pub accent: Color,
    pub danger: Color,
    pub danger_bg: Color,
    pub fg: Color,
    pub muted: Color,
    pub hovered: Color,
    pub active: Color,
    pub selection_bg: Color,
    pub badge_bg: Color,
}

pub(super) fn palette(theme: Theme) -> Palette {
    match theme {
        Theme::Dark => Palette {
            bg: Color::from_rgb(18, 21, 26),
            card: Color::from_rgb(32, 37, 44),
            raised: Color::from_rgb(49, 56, 66),
            accent: Color::from_rgb(255, 161, 99),
            danger: Color::from_rgb(248, 128, 128),
            danger_bg: Color::from_rgb(56, 30, 34),
            fg: Color::from_rgb(244, 245, 247),
            muted: Color::from_rgb(173, 186, 201),
            hovered: Color::from_rgb(68, 77, 90),
            active: Color::from_rgb(100, 72, 54),
            selection_bg: Color::from_rgb(107, 65, 40),
            badge_bg: Color::from_rgb(44, 51, 61),
        },
        Theme::Light => Palette {
            bg: Color::from_rgb(244, 246, 249),
            card: Color::from_rgb(255, 255, 255),
            raised: Color::from_rgb(232, 236, 242),
            accent: Color::from_rgb(194, 88, 26),
            danger: Color::from_rgb(185, 38, 38),
            danger_bg: Color::from_rgb(254, 236, 236),
            fg: Color::from_rgb(24, 29, 36),
            muted: Color::from_rgb(92, 104, 120),
            hovered: Color::from_rgb(218, 224, 233),
            active: Color::from_rgb(242, 214, 196),
            selection_bg: Color::from_rgb(247, 224, 207),
            badge_bg: Color::from_rgb(235, 239, 245),
        },
    }
}

pub(super) fn apply_theme(ctx: &Context, theme: Theme) {
    let p = palette(theme);
    ctx.set_visuals(match theme {
        Theme::Dark => Visuals::dark(),
        Theme::Light => Visuals::light(),
    });
    ctx.global_style_mut(|s| {
        s.visuals.panel_fill = p.bg;
        s.visuals.window_fill = p.card;
        s.visuals.override_text_color = Some(p.fg);
        s.visuals.widgets.inactive.bg_fill = p.raised;
        s.visuals.widgets.hovered.bg_fill = p.hovered;
        s.visuals.widgets.active.bg_fill = p.active;
        s.visuals.widgets.inactive.weak_bg_fill = p.raised;
        s.visuals.selection.bg_fill = p.selection_bg;
        s.visuals.selection.stroke = Stroke::new(1.5_f32, p.accent);
        s.spacing.button_padding = vec2(12., 7.);
        s.spacing.item_spacing = vec2(9., 9.);
        s.spacing.interact_size.y = 30.;
        s.text_styles
            .insert(TextStyle::Button, FontId::proportional(15.));
        s.text_styles
            .insert(TextStyle::Body, FontId::proportional(15.));
    });
}

pub(super) fn texture(ctx: &Context, name: &str, img: image::RgbaImage) -> TextureHandle {
    let data =
        ColorImage::from_rgba_unmultiplied([img.width() as usize, img.height() as usize], &img);
    ctx.load_texture(name, data, TextureOptions::LINEAR)
}

// Keep the original captions in JSON. The bundled font does not cover every
// writing system, so use the photo ID when a caption cannot be rendered.
pub(super) fn caption<'a>(ui: &Ui, p: &'a Photo) -> &'a str {
    if ui.fonts_mut(|fonts| fonts.has_glyphs(&FontId::proportional(14.), &p.title)) {
        &p.title
    } else {
        &p.id
    }
}
pub(super) fn credit<'a>(ui: &Ui, p: &'a Photo) -> &'a str {
    if ui.fonts_mut(|fonts| fonts.has_glyphs(&FontId::proportional(14.), &p.credit)) {
        &p.credit
    } else {
        p.credit
            .find('©')
            .map(|i| p.credit[i..].trim_end_matches(')'))
            .unwrap_or(&p.credit)
    }
}

pub(super) fn title(ui: &mut Ui, pal: Palette, label: &str) {
    ui.label(RichText::new(label).size(19.).strong().color(pal.fg));
}
pub(super) fn note(ui: &mut Ui, pal: Palette, label: impl Into<String>) {
    ui.label(RichText::new(label).color(pal.muted).size(14.));
}
pub(super) fn card(pal: Palette) -> Frame {
    Frame::new()
        .fill(pal.card)
        .inner_margin(16)
        .corner_radius(13)
}
pub(super) fn danger_card(pal: Palette) -> Frame {
    Frame::new()
        .fill(pal.danger_bg)
        .stroke(Stroke::new(1.0_f32, pal.danger))
        .inner_margin(14)
        .corner_radius(11)
}
pub(super) fn primary(ui: &mut Ui, pal: Palette, label: &str) -> Response {
    ui.add(
        Button::new(RichText::new(label).color(pal.bg).strong().size(16.))
            .fill(pal.accent)
            .corner_radius(8)
            .min_size(vec2(130., 38.)),
    )
}
pub(super) fn quality(q: &str) -> String {
    match q {
        "4k" => "4K UHD".into(),
        "highest" => "Best available".into(),
        "original" => "Original".into(),
        other => other.replace('x', " × "),
    }
}
pub(super) fn source_color(provider: Provider, theme: Theme) -> Color {
    match theme {
        Theme::Dark => match provider {
            Provider::Bing => Color::from_rgb(255, 161, 99),
            Provider::Nasa => Color::from_rgb(146, 199, 255),
            Provider::Earth => Color::from_rgb(176, 221, 150),
            Provider::Wikimedia => Color::from_rgb(107, 217, 206),
            Provider::Aapod => Color::from_rgb(204, 176, 255),
            Provider::Wikipedia => Color::from_rgb(222, 219, 213),
            Provider::OvNature => Color::from_rgb(160, 216, 138),
            Provider::OvWildlife | Provider::Inaturalist => Color::from_rgb(250, 198, 110),
            Provider::OvCities | Provider::Library => Color::from_rgb(112, 207, 245),
            Provider::Met | Provider::Cleveland | Provider::OpenArt => {
                Color::from_rgb(249, 155, 171)
            }
        },
        Theme::Light => match provider {
            Provider::Bing => Color::from_rgb(194, 88, 26),
            Provider::Nasa => Color::from_rgb(24, 96, 178),
            Provider::Earth => Color::from_rgb(47, 122, 54),
            Provider::Wikimedia => Color::from_rgb(15, 118, 110),
            Provider::Aapod => Color::from_rgb(112, 62, 186),
            Provider::Wikipedia => Color::from_rgb(78, 86, 98),
            Provider::OvNature => Color::from_rgb(43, 122, 68),
            Provider::OvWildlife | Provider::Inaturalist => Color::from_rgb(166, 98, 12),
            Provider::OvCities | Provider::Library => Color::from_rgb(14, 108, 158),
            Provider::Met | Provider::Cleveland | Provider::OpenArt => Color::from_rgb(175, 42, 74),
        },
    }
}
pub(super) fn source_box(ui: &mut Ui, theme: Theme, draft: &mut Feeds, p: Provider) {
    let mut enabled = draft.enabled(p);
    ui.push_id(p.description(), |ui| {
        if ui
            .checkbox(
                &mut enabled,
                RichText::new(p.label()).color(source_color(p, theme)),
            )
            .on_hover_text(p.description())
            .changed()
        {
            draft.set(p, enabled);
        }
    });
}
pub(super) fn category_boxes(
    ui: &mut Ui,
    pal: Palette,
    theme: Theme,
    draft: &mut Feeds,
    categories: &[Category],
) {
    for &category in categories {
        let mut on = Provider::ALL
            .iter()
            .filter(|p| p.category() == Some(category))
            .all(|&p| draft.enabled(p));
        if ui
            .checkbox(
                &mut on,
                RichText::new(category.label()).strong().color(pal.fg),
            )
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
                source_box(ui, theme, draft, p);
            }
        });
    }
}
pub(super) fn category_bar(ui: &mut Ui, feeds: &mut Feeds) -> bool {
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
pub(super) fn feeds_menu(ui: &mut Ui, pal: Palette, theme: Theme, feeds: &mut Feeds) -> bool {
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
        .height(460.)
        .selected_text(label)
        .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
        .show_ui(ui, |ui| {
            let mut draft = ui.data_mut(|d| d.get_temp::<Feeds>(id)).unwrap_or(old);
            ui.set_min_width(480.);
            ui.horizontal(|ui| {
                title(ui, pal, "Photo sources");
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
                    ui.set_width(222.);
                    note(ui, pal, "Provider daily picks");
                    for &p in Provider::ALL.iter().filter(|p| p.category().is_none()) {
                        source_box(ui, theme, &mut draft, p);
                    }
                    ui.add_space(4.);
                    note(ui, pal, "Date-based collections");
                    category_boxes(ui, pal, theme, &mut draft, &[Category::Nature]);
                });
                ui.vertical(|ui| {
                    ui.set_width(245.);
                    note(ui, pal, "Date-based & curated categories");
                    category_boxes(
                        ui,
                        pal,
                        theme,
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
pub(super) fn source_combo(ui: &mut Ui, id: &str, s: &mut Source) {
    ComboBox::from_id_salt(id)
        .width(167.)
        .selected_text(s.label())
        .show_ui(ui, |ui| {
            for item in Source::ALL {
                ui.selectable_value(s, item, item.label());
            }
        });
}
pub(super) fn edit_path(ui: &mut Ui, path: &mut PathBuf, width: f32) {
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
