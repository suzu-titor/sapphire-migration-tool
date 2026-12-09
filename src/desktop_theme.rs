use eframe::egui::{self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId};
use eframe::egui::{pos2, vec2, RichText, Shape, Stroke, TextStyle, Theme};
use std::f32::consts::{FRAC_PI_2, PI};
use std::path::PathBuf;
use std::sync::Arc;

#[derive(Clone, Copy)]
pub struct Palette {
    pub window: Color32,
    pub sidebar: Color32,
    pub surface: Color32,
    pub accent: Color32,
    pub secondary_accent: Color32,
    pub rose: Color32,
    pub selected: Color32,
    pub border: Color32,
    pub text: Color32,
    pub muted: Color32,
}

impl Palette {
    const DARK: Self = Self {
        window: rgb(0x1E1E2E),
        sidebar: rgb(0x181825),
        surface: rgb(0x313244),
        accent: rgb(0xCBA6F7),
        secondary_accent: rgb(0xB4BEFE),
        rose: rgb(0xF5C2E7),
        selected: rgb(0x313244),
        border: rgb(0x45475A),
        text: rgb(0xCDD6F4),
        muted: rgb(0xA6ADC8),
    };

    const LIGHT: Self = Self {
        window: rgb(0xEFF1F5),
        sidebar: rgb(0xE6E9EF),
        surface: rgb(0xFFFFFF),
        accent: rgb(0x6E32AD),
        secondary_accent: rgb(0x4B5593),
        rose: rgb(0x903873),
        selected: rgb(0xECE4F8),
        border: rgb(0xC7CBDA),
        text: rgb(0x292D42),
        muted: rgb(0x51576E),
    };
}

const fn rgb(hex: u32) -> Color32 {
    Color32::from_rgb((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
}

pub fn palette(ui: &egui::Ui) -> Palette {
    if ui.visuals().dark_mode {
        Palette::DARK
    } else {
        Palette::LIGHT
    }
}

pub fn install(ctx: &egui::Context) {
    install_fonts(ctx);
    ctx.set_style_of(Theme::Dark, style(Palette::DARK, true));
    ctx.set_style_of(Theme::Light, style(Palette::LIGHT, false));
    ctx.set_theme(egui::ThemePreference::Dark);
}

fn style(colors: Palette, dark: bool) -> egui::Style {
    let mut style = egui::Style {
        visuals: if dark {
            egui::Visuals::dark()
        } else {
            egui::Visuals::light()
        },
        ..Default::default()
    };

    for (text, size) in [
        (TextStyle::Small, 12.0),
        (TextStyle::Body, 14.0),
        (TextStyle::Button, 14.0),
        (TextStyle::Heading, 26.0),
    ] {
        style.text_styles.insert(text, FontId::proportional(size));
    }
    style.spacing.item_spacing = vec2(10.0, 10.0);
    style.spacing.button_padding = vec2(14.0, 8.0);
    style.spacing.interact_size = vec2(46.0, 32.0);
    style.spacing.indent = 18.0;
    style.spacing.icon_width = 16.0;
    style.spacing.icon_width_inner = 9.0;
    style.spacing.icon_spacing = 8.0;

    let visuals = &mut style.visuals;
    visuals.panel_fill = colors.window;
    visuals.window_fill = colors.surface;
    visuals.window_stroke = Stroke::new(1.0_f32, colors.border);
    visuals.window_corner_radius = CornerRadius::same(10);
    visuals.menu_corner_radius = CornerRadius::same(7);
    visuals.hyperlink_color = colors.accent;
    visuals.extreme_bg_color = colors.window;
    visuals.faint_bg_color = colors.sidebar;
    visuals.code_bg_color = colors.sidebar;
    visuals.selection.bg_fill = colors.selected;
    visuals.selection.stroke = Stroke::new(1.0_f32, colors.accent);
    visuals.warn_fg_color = if dark { rgb(0xFAB387) } else { rgb(0x794811) };
    visuals.error_fg_color = if dark { rgb(0xF38BA8) } else { rgb(0x9F2531) };

    let widgets = &mut visuals.widgets;
    for (widget, fill, border, foreground) in [
        (
            &mut widgets.noninteractive,
            colors.sidebar,
            colors.border,
            colors.text,
        ),
        (
            &mut widgets.inactive,
            colors.surface,
            colors.border,
            colors.text,
        ),
        (
            &mut widgets.hovered,
            colors.selected,
            colors.accent,
            colors.text,
        ),
        (
            &mut widgets.active,
            colors.selected,
            colors.rose,
            colors.text,
        ),
        (
            &mut widgets.open,
            colors.selected,
            colors.accent,
            colors.text,
        ),
    ] {
        widget.corner_radius = CornerRadius::same(6);
        widget.bg_fill = fill;
        widget.weak_bg_fill = fill;
        widget.bg_stroke = Stroke::new(1.0_f32, border);
        widget.fg_stroke = Stroke::new(1.25_f32, foreground);
        widget.expansion = 0.0;
    }

    style
}

fn install_fonts(ctx: &egui::Context) {
    let (regular_paths, semibold_paths) = system_fonts();
    let mut fonts = FontDefinitions::default();
    let fallback = fonts.families[&FontFamily::Proportional].clone();

    if let Some(font) = regular_paths
        .iter()
        .find_map(|path| std::fs::read(path).ok())
    {
        fonts.font_data.insert(
            "sapphire-native".into(),
            Arc::new(FontData::from_owned(font)),
        );
        fonts
            .families
            .entry(FontFamily::Proportional)
            .or_default()
            .insert(0, "sapphire-native".into());
    }

    let mut heading_fonts = fallback;
    if let Some(font) = semibold_paths
        .iter()
        .find_map(|path| std::fs::read(path).ok())
    {
        fonts.font_data.insert(
            "sapphire-semibold".into(),
            Arc::new(FontData::from_owned(font)),
        );
        heading_fonts.insert(0, "sapphire-semibold".into());
    } else if fonts.font_data.contains_key("sapphire-native") {
        heading_fonts.insert(0, "sapphire-native".into());
    }
    fonts.families.insert(display_family(), heading_fonts);
    ctx.set_fonts(fonts);
}

pub fn display_family() -> FontFamily {
    FontFamily::Name("sapphire-display".into())
}

#[cfg(windows)]
fn system_fonts() -> (Vec<PathBuf>, Vec<PathBuf>) {
    let fonts = std::env::var_os("WINDIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\Windows"))
        .join("Fonts");
    (
        vec![fonts.join("SegUIVar.ttf"), fonts.join("segoeui.ttf")],
        vec![fonts.join("seguisb.ttf"), fonts.join("segoeuib.ttf")],
    )
}

#[cfg(not(windows))]
fn system_fonts() -> (Vec<PathBuf>, Vec<PathBuf>) {
    let ubuntu = std::env::var("XDG_CURRENT_DESKTOP")
        .unwrap_or_default()
        .to_ascii_lowercase()
        .contains("ubuntu");
    let mut regular = vec![
        "/usr/share/fonts/opentype/cantarell/Cantarell-Regular.otf",
        "/usr/share/fonts/truetype/ubuntu/Ubuntu-R.ttf",
    ];
    let mut semibold = vec![
        "/usr/share/fonts/opentype/cantarell/Cantarell-SemiBold.otf",
        "/usr/share/fonts/truetype/ubuntu/Ubuntu-M.ttf",
    ];
    if ubuntu {
        regular.swap(0, 1);
        semibold.swap(0, 1);
    }
    regular.extend([
        "/usr/share/fonts/truetype/ubuntu/Ubuntu[wdth,wght].ttf",
        "/usr/share/fonts/opentype/cantarell/Cantarell-VF.otf",
        "/usr/share/fonts/truetype/noto/NotoSans-Regular.ttf",
        "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
    ]);
    semibold.extend([
        "/usr/share/fonts/truetype/noto/NotoSans-SemiBold.ttf",
        "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf",
    ]);
    (
        regular.into_iter().map(PathBuf::from).collect(),
        semibold.into_iter().map(PathBuf::from).collect(),
    )
}

pub fn primary_button(label: &str) -> egui::Button<'_> {
    egui::Button::new(
        RichText::new(label)
            .font(FontId::new(14.0, display_family()))
            .color(Palette::DARK.sidebar),
    )
    .fill(Palette::DARK.accent)
    .min_size(vec2(0.0, 38.0))
}

pub fn logo(ui: &mut egui::Ui, size: f32) {
    let (rect, _) = ui.allocate_exact_size(vec2(size, size), egui::Sense::hover());
    let scale = size / 64.0;
    for (x, y, start_angle, color) in [
        (29.0, 35.0, FRAC_PI_2, Palette::DARK.accent),
        (35.0, 29.0, -FRAC_PI_2, Palette::DARK.secondary_accent),
    ] {
        let points = (0..=32)
            .map(|step| {
                let angle = start_angle + PI * step as f32 / 32.0;
                pos2(
                    rect.left() + scale * (x + 22.0 * angle.cos()),
                    rect.top() + scale * (y + 22.0 * angle.sin()),
                )
            })
            .collect();
        ui.painter()
            .add(Shape::convex_polygon(points, color, Stroke::NONE));
    }
}
