use eframe::egui::{
    self, pos2, vec2, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId,
    RichText, Shape, Stroke, TextStyle, Theme,
};
use std::f32::consts::{FRAC_PI_2, PI};
use std::path::PathBuf;
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Palette {
    pub window: Color32,
    pub sidebar: Color32,
    pub surface: Color32,
    pub surface_hover: Color32,
    pub surface_subtle: Color32,
    pub border: Color32,
    pub border_strong: Color32,
    pub text: Color32,
    pub text_secondary: Color32,
    pub muted: Color32,
    pub accent: Color32,
    pub accent_hover: Color32,
    pub accent_subtle: Color32,
    pub accent_border: Color32,
    pub accent_ink: Color32,
    pub logo: Color32,
    pub success: Color32,
    pub success_bg: Color32,
    pub success_border: Color32,
    pub warning: Color32,
    pub warning_bg: Color32,
    pub warning_border: Color32,
    pub danger: Color32,
    pub danger_bg: Color32,
    pub danger_border: Color32,
}

impl Palette {
    pub const DARK: Self = Self {
        window: rgb(0x0B0B0F),
        sidebar: rgb(0x111218),
        surface: rgb(0x171922),
        surface_hover: rgb(0x1D202B),
        surface_subtle: rgb(0x13151D),
        border: rgb(0x242733),
        border_strong: rgb(0x323748),
        text: rgb(0xF3F4F6),
        text_secondary: rgb(0xB4B8C3),
        muted: rgb(0x8A8F9C),
        accent: rgb(0x7C8EFF),
        accent_hover: rgb(0x91A0FF),
        accent_subtle: rgb(0x171C2E),
        accent_border: rgb(0x4A59B8),
        accent_ink: rgb(0x0B0B0F),
        logo: rgb(0xF3F4F6),
        success: rgb(0x34D399),
        success_bg: rgb(0x10211B),
        success_border: rgb(0x1E4537),
        warning: rgb(0xD4A054),
        warning_bg: rgb(0x221B12),
        warning_border: rgb(0x4A371E),
        danger: rgb(0xE06C75),
        danger_bg: rgb(0x251519),
        danger_border: rgb(0x4F252C),
    };

    pub const LIGHT: Self = Self {
        window: rgb(0xF7F7F5),
        sidebar: rgb(0xEFECE6),
        surface: rgb(0xFFFFFF),
        surface_hover: rgb(0xF2EFE9),
        surface_subtle: rgb(0xF5F3EE),
        border: rgb(0xDCD9D0),
        border_strong: rgb(0xC5C1B6),
        text: rgb(0x141413),
        text_secondary: rgb(0x575653),
        muted: rgb(0x82817D),
        accent: rgb(0x3D52D5),
        accent_hover: rgb(0x3144BD),
        accent_subtle: rgb(0xEEF0FC),
        accent_border: rgb(0x9BA7EC),
        accent_ink: rgb(0xFFFFFF),
        logo: rgb(0x141413),
        success: rgb(0x15734E),
        success_bg: rgb(0xECF9F3),
        success_border: rgb(0xB7E1CE),
        warning: rgb(0x945D12),
        warning_bg: rgb(0xFDF6EA),
        warning_border: rgb(0xE7CFA3),
        danger: rgb(0xB4343E),
        danger_bg: rgb(0xFCF0F1),
        danger_border: rgb(0xE9BEC2),
    };
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    Neutral,
    Accent,
    Success,
    Warning,
    Danger,
}

impl Tone {
    pub fn colors(self, palette: &Palette) -> (Color32, Color32, Color32) {
        match self {
            Self::Neutral => (
                palette.surface_subtle,
                palette.border,
                palette.text_secondary,
            ),
            Self::Accent => (palette.accent_subtle, palette.accent_border, palette.accent),
            Self::Success => (palette.success_bg, palette.success_border, palette.success),
            Self::Warning => (palette.warning_bg, palette.warning_border, palette.warning),
            Self::Danger => (palette.danger_bg, palette.danger_border, palette.danger),
        }
    }
}

pub const fn rgb(hex: u32) -> Color32 {
    Color32::from_rgb((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
}

pub fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let mix = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgba_unmultiplied(
        mix(a.r(), b.r()),
        mix(a.g(), b.g()),
        mix(a.b(), b.b()),
        mix(a.a(), b.a()),
    )
}

pub fn palette(ui: &egui::Ui) -> Palette {
    if ui.visuals().dark_mode {
        Palette::DARK
    } else {
        Palette::LIGHT
    }
}

pub fn palette_for_ctx(ctx: &egui::Context) -> Palette {
    if ctx.style().visuals.dark_mode {
        Palette::DARK
    } else {
        Palette::LIGHT
    }
}

pub fn install(ctx: &egui::Context, reduce_motion: bool) {
    install_fonts(ctx);
    let anim_time = if reduce_motion { 0.0 } else { 0.16 };
    ctx.set_style_of(Theme::Dark, style(Palette::DARK, true, anim_time));
    ctx.set_style_of(Theme::Light, style(Palette::LIGHT, false, anim_time));
    ctx.set_theme(egui::ThemePreference::Dark);
}

pub fn set_reduce_motion(ctx: &egui::Context, reduce_motion: bool) {
    let anim_time = if reduce_motion { 0.0 } else { 0.16 };
    for theme in [Theme::Dark, Theme::Light] {
        let mut style = (*ctx.style_of(theme)).clone();
        style.animation_time = anim_time;
        ctx.set_style_of(theme, style);
    }
}

fn style(colors: Palette, dark: bool, animation_time: f32) -> egui::Style {
    let mut style = egui::Style {
        visuals: if dark {
            egui::Visuals::dark()
        } else {
            egui::Visuals::light()
        },
        animation_time,
        ..Default::default()
    };

    style
        .text_styles
        .insert(TextStyle::Small, FontId::proportional(12.0));
    style
        .text_styles
        .insert(TextStyle::Body, FontId::proportional(14.0));
    style
        .text_styles
        .insert(TextStyle::Button, FontId::new(13.5, display_family()));
    style
        .text_styles
        .insert(TextStyle::Heading, FontId::new(27.0, display_family()));
    style
        .text_styles
        .insert(TextStyle::Monospace, FontId::monospace(12.0));

    style.spacing.item_spacing = vec2(10.0, 10.0);
    style.spacing.button_padding = vec2(14.0, 7.5);
    style.spacing.interact_size = vec2(44.0, 34.0);
    style.spacing.indent = 18.0;
    style.spacing.icon_width = 16.0;
    style.spacing.icon_width_inner = 9.0;
    style.spacing.icon_spacing = 8.0;
    style.spacing.window_margin = egui::Margin::same(18);
    style.spacing.scroll.bar_width = 6.0;
    style.spacing.scroll.bar_inner_margin = 4.0;
    style.spacing.scroll.bar_outer_margin = 2.0;

    let visuals = &mut style.visuals;
    visuals.panel_fill = colors.window;
    visuals.window_fill = colors.surface;
    visuals.window_stroke = Stroke::new(1.0_f32, colors.border);
    visuals.window_corner_radius = CornerRadius::same(10);
    visuals.menu_corner_radius = CornerRadius::same(8);
    visuals.hyperlink_color = colors.accent;
    visuals.extreme_bg_color = colors.surface_subtle;
    visuals.faint_bg_color = colors.sidebar;
    visuals.code_bg_color = colors.surface_subtle;
    visuals.selection.bg_fill = colors.accent_subtle;
    visuals.selection.stroke = Stroke::new(1.0_f32, colors.accent);
    visuals.warn_fg_color = colors.warning;
    visuals.error_fg_color = colors.danger;
    visuals.window_shadow = egui::Shadow {
        offset: [0, 8],
        blur: 24,
        spread: 0,
        color: Color32::from_black_alpha(if dark { 110 } else { 28 }),
    };
    visuals.popup_shadow = visuals.window_shadow;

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
            colors.surface_hover,
            colors.border_strong,
            colors.text,
        ),
        (
            &mut widgets.active,
            colors.accent_subtle,
            colors.accent,
            colors.text,
        ),
        (
            &mut widgets.open,
            colors.surface_hover,
            colors.accent_border,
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
    let (regular_paths, semibold_paths, mono_paths) = system_fonts();
    let mut fonts = FontDefinitions::default();
    let proportional_fallback = fonts.families[&FontFamily::Proportional].clone();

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

    let mut heading_fonts = proportional_fallback;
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

    if let Some(font) = mono_paths.iter().find_map(|path| std::fs::read(path).ok()) {
        fonts
            .font_data
            .insert("sapphire-mono".into(), Arc::new(FontData::from_owned(font)));
        fonts
            .families
            .entry(FontFamily::Monospace)
            .or_default()
            .insert(0, "sapphire-mono".into());
    }

    ctx.set_fonts(fonts);
}

pub fn display_family() -> FontFamily {
    FontFamily::Name("sapphire-display".into())
}

#[cfg(windows)]
fn system_fonts() -> (Vec<PathBuf>, Vec<PathBuf>, Vec<PathBuf>) {
    let fonts = std::env::var_os("WINDIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\Windows"))
        .join("Fonts");
    (
        vec![fonts.join("SegUIVar.ttf"), fonts.join("segoeui.ttf")],
        vec![fonts.join("seguisb.ttf"), fonts.join("segoeuib.ttf")],
        vec![fonts.join("CascadiaMono.ttf"), fonts.join("consola.ttf")],
    )
}

#[cfg(not(windows))]
fn system_fonts() -> (Vec<PathBuf>, Vec<PathBuf>, Vec<PathBuf>) {
    let ubuntu = std::env::var("XDG_CURRENT_DESKTOP")
        .unwrap_or_default()
        .to_ascii_lowercase()
        .contains("ubuntu");
    let mut regular = vec![
        "/usr/share/fonts/truetype/inter/Inter-Regular.ttf",
        "/usr/share/fonts/opentype/inter/Inter-Regular.otf",
        "/usr/share/fonts/inter/Inter-Regular.otf",
        "/usr/share/fonts/truetype/inter/InterVariable.ttf",
        "/usr/share/fonts/opentype/cantarell/Cantarell-Regular.otf",
        "/usr/share/fonts/truetype/ubuntu/Ubuntu-R.ttf",
    ];
    let mut semibold = vec![
        "/usr/share/fonts/truetype/inter/Inter-SemiBold.ttf",
        "/usr/share/fonts/opentype/inter/Inter-SemiBold.otf",
        "/usr/share/fonts/inter/Inter-SemiBold.otf",
        "/usr/share/fonts/truetype/inter/Inter-Medium.ttf",
        "/usr/share/fonts/opentype/cantarell/Cantarell-SemiBold.otf",
        "/usr/share/fonts/truetype/ubuntu/Ubuntu-M.ttf",
    ];
    if ubuntu {
        regular.swap(4, 5);
        semibold.swap(4, 5);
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
    let mono = [
        "/usr/share/fonts/truetype/jetbrains-mono/JetBrainsMono-Regular.ttf",
        "/usr/share/fonts/truetype/ubuntu/UbuntuMono-R.ttf",
        "/usr/share/fonts/truetype/noto/NotoSansMono-Regular.ttf",
        "/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf",
    ];
    (
        regular.into_iter().map(PathBuf::from).collect(),
        semibold.into_iter().map(PathBuf::from).collect(),
        mono.into_iter().map(PathBuf::from).collect(),
    )
}

// --- Typography Hierarchy Helpers ---

pub fn app_title(text: impl Into<String>) -> RichText {
    RichText::new(text).font(FontId::new(16.5, display_family()))
}

pub fn eyebrow(text: impl Into<String>) -> RichText {
    RichText::new(text.into().to_uppercase()).font(FontId::new(11.0, display_family()))
}

pub fn page_heading(text: impl Into<String>, compact: bool) -> RichText {
    let size = if compact { 23.5 } else { 27.0 };
    RichText::new(text).font(FontId::new(size, display_family()))
}

pub fn section_title(text: impl Into<String>) -> RichText {
    RichText::new(text).font(FontId::new(15.5, display_family()))
}

pub fn body(text: impl Into<String>) -> RichText {
    RichText::new(text).font(FontId::proportional(14.0))
}

pub fn supporting(text: impl Into<String>) -> RichText {
    RichText::new(text).font(FontId::proportional(13.0))
}

pub fn button_text(text: impl Into<String>) -> RichText {
    RichText::new(text).font(FontId::new(13.5, display_family()))
}

pub fn mono_caption(text: impl Into<String>) -> RichText {
    RichText::new(text).font(FontId::monospace(12.0))
}

// --- Buttons & Badges ---

#[derive(Clone, Copy)]
enum ButtonKind {
    Primary,
    Secondary,
    Subtle,
}

pub struct StyledButton<'a> {
    label: &'a str,
    kind: ButtonKind,
}

impl egui::Widget for StyledButton<'_> {
    fn ui(self, ui: &mut egui::Ui) -> egui::Response {
        let colors = palette(ui);
        let enabled = ui.is_enabled();
        match self.kind {
            ButtonKind::Primary => {
                ui.scope(|ui| {
                    let widgets = &mut ui.visuals_mut().widgets;
                    if enabled {
                        let pressed = lerp_color(colors.accent, colors.window, 0.16);
                        for (w, fill, border) in [
                            (&mut widgets.inactive, colors.accent, colors.accent),
                            (
                                &mut widgets.hovered,
                                colors.accent_hover,
                                colors.accent_hover,
                            ),
                            (&mut widgets.active, pressed, colors.accent),
                        ] {
                            w.bg_fill = fill;
                            w.weak_bg_fill = fill;
                            w.bg_stroke = Stroke::new(1.0_f32, border);
                            w.fg_stroke = Stroke::new(1.25_f32, colors.accent_ink);
                            w.corner_radius = CornerRadius::same(6);
                        }
                    } else {
                        widgets.inactive.bg_fill = colors.surface_subtle;
                        widgets.inactive.weak_bg_fill = colors.surface_subtle;
                        widgets.inactive.bg_stroke = Stroke::new(1.0_f32, colors.border);
                        widgets.inactive.fg_stroke = Stroke::new(1.0_f32, colors.muted);
                        widgets.inactive.corner_radius = CornerRadius::same(6);
                    }
                    let text_color = if enabled {
                        colors.accent_ink
                    } else {
                        colors.muted
                    };
                    ui.add(
                        egui::Button::new(button_text(self.label).color(text_color))
                            .corner_radius(CornerRadius::same(6))
                            .min_size(vec2(0.0, 36.0)),
                    )
                })
                .inner
            }
            ButtonKind::Secondary => {
                let text_color = if enabled { colors.text } else { colors.muted };
                ui.add(
                    egui::Button::new(button_text(self.label).color(text_color))
                        .corner_radius(CornerRadius::same(6))
                        .min_size(vec2(0.0, 36.0)),
                )
            }
            ButtonKind::Subtle => {
                ui.scope(|ui| {
                    let widgets = &mut ui.visuals_mut().widgets;
                    widgets.inactive.bg_fill = Color32::TRANSPARENT;
                    widgets.inactive.weak_bg_fill = Color32::TRANSPARENT;
                    widgets.inactive.bg_stroke = Stroke::new(1.0_f32, colors.border);
                    widgets.hovered.bg_fill = colors.surface_hover;
                    widgets.hovered.weak_bg_fill = colors.surface_hover;
                    widgets.hovered.bg_stroke = Stroke::new(1.0_f32, colors.border_strong);
                    widgets.active.bg_fill = colors.accent_subtle;
                    widgets.active.weak_bg_fill = colors.accent_subtle;
                    widgets.active.bg_stroke = Stroke::new(1.0_f32, colors.accent);
                    let fg = if enabled {
                        colors.text_secondary
                    } else {
                        colors.muted
                    };
                    ui.add(
                        egui::Button::new(supporting(self.label).color(fg))
                            .corner_radius(CornerRadius::same(6))
                            .min_size(vec2(0.0, 32.0)),
                    )
                })
                .inner
            }
        }
    }
}

pub fn primary_button<'a>(_ui: &egui::Ui, label: &'a str) -> StyledButton<'a> {
    StyledButton {
        label,
        kind: ButtonKind::Primary,
    }
}

pub fn secondary_button<'a>(_ui: &egui::Ui, label: &'a str) -> StyledButton<'a> {
    StyledButton {
        label,
        kind: ButtonKind::Secondary,
    }
}

pub fn subtle_button<'a>(_ui: &egui::Ui, label: &'a str) -> StyledButton<'a> {
    StyledButton {
        label,
        kind: ButtonKind::Subtle,
    }
}

pub fn pill(ui: &mut egui::Ui, label: &str, tone: Tone) {
    let colors = palette(ui);
    let (bg, border, fg) = tone.colors(&colors);
    egui::Frame::new()
        .fill(bg)
        .stroke(Stroke::new(1.0_f32, border))
        .corner_radius(CornerRadius::same(5))
        .inner_margin(egui::Margin::symmetric(8, 3))
        .show(ui, |ui| {
            ui.label(
                RichText::new(label)
                    .font(FontId::new(11.5, display_family()))
                    .color(fg),
            );
        });
}

pub fn mono_pill(ui: &mut egui::Ui, label: &str) {
    let colors = palette(ui);
    egui::Frame::new()
        .fill(colors.surface_subtle)
        .stroke(Stroke::new(1.0_f32, colors.border))
        .corner_radius(CornerRadius::same(5))
        .inner_margin(egui::Margin::symmetric(8, 3))
        .show(ui, |ui| {
            ui.label(mono_caption(label).color(colors.text_secondary));
        });
}

/// Adaptive monochrome split-circle mark: near-white (`#F3F4F6`) on dark
/// backgrounds and near-black (`#141413`) on light backgrounds.
pub fn logo(ui: &mut egui::Ui, size: f32) {
    let (rect, _) = ui.allocate_exact_size(vec2(size, size), egui::Sense::hover());
    let color = palette(ui).logo;
    paint_split_circle(ui.painter(), rect, color);
}

pub fn paint_split_circle(painter: &egui::Painter, rect: egui::Rect, color: Color32) {
    let scale = rect.width().min(rect.height()) / 64.0;
    const STEPS: usize = 48;
    for (x, y, start_angle) in [(29.0_f32, 35.0_f32, FRAC_PI_2), (35.0, 29.0, -FRAC_PI_2)] {
        let points = (0..=STEPS)
            .map(|step| {
                let angle = start_angle + PI * step as f32 / STEPS as f32;
                pos2(
                    rect.left() + scale * (x + 22.0 * angle.cos()),
                    rect.top() + scale * (y + 22.0 * angle.sin()),
                )
            })
            .collect();
        painter.add(Shape::convex_polygon(points, color, Stroke::NONE));
    }
}

#[cfg(test)]
fn relative_luminance(color: Color32) -> f64 {
    let channel = |c: u8| {
        let s = f64::from(c) / 255.0;
        if s <= 0.04045 {
            s / 12.92
        } else {
            ((s + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * channel(color.r()) + 0.7152 * channel(color.g()) + 0.0722 * channel(color.b())
}

#[cfg(test)]
fn contrast_ratio(a: Color32, b: Color32) -> f64 {
    let la = relative_luminance(a);
    let lb = relative_luminance(b);
    let (lighter, darker) = if la >= lb { (la, lb) } else { (lb, la) };
    (lighter + 0.05) / (darker + 0.05)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dark_and_light_palettes_meet_wcag_aa_contrast() {
        let dark = Palette::DARK;
        assert_eq!(dark.window, rgb(0x0B0B0F));
        assert_eq!(dark.sidebar, rgb(0x111218));
        assert_eq!(dark.surface, rgb(0x171922));
        assert_eq!(dark.border, rgb(0x242733));
        assert_eq!(dark.logo, rgb(0xF3F4F6));

        assert!(contrast_ratio(dark.text, dark.window) >= 15.0);
        assert!(contrast_ratio(dark.text, dark.surface) >= 13.0);
        assert!(contrast_ratio(dark.text_secondary, dark.surface) >= 8.0);
        assert!(contrast_ratio(dark.muted, dark.surface) >= 4.5);
        assert!(contrast_ratio(dark.accent_ink, dark.accent) >= 4.5);
        assert!(contrast_ratio(dark.accent, dark.surface) >= 4.5);
        assert!(contrast_ratio(dark.success, dark.success_bg) >= 4.5);
        assert!(contrast_ratio(dark.warning, dark.warning_bg) >= 4.5);
        assert!(contrast_ratio(dark.danger, dark.danger_bg) >= 4.5);

        let light = Palette::LIGHT;
        assert_eq!(light.window, rgb(0xF7F7F5));
        assert_eq!(light.sidebar, rgb(0xEFECE6));
        assert_eq!(light.surface, rgb(0xFFFFFF));
        assert_eq!(light.border, rgb(0xDCD9D0));
        assert_eq!(light.logo, rgb(0x141413));

        assert!(contrast_ratio(light.text, light.window) >= 14.0);
        assert!(contrast_ratio(light.text, light.surface) >= 15.0);
        assert!(contrast_ratio(light.text_secondary, light.surface) >= 6.5);
        assert!(contrast_ratio(light.accent_ink, light.accent) >= 4.5);
        assert!(contrast_ratio(light.accent, light.surface) >= 4.5);
        assert!(contrast_ratio(light.success, light.success_bg) >= 4.5);
        assert!(contrast_ratio(light.warning, light.warning_bg) >= 4.5);
        assert!(contrast_ratio(light.danger, light.danger_bg) >= 4.5);
    }
}
