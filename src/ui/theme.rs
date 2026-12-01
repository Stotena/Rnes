//! Rnes' visual identity: a dark, high-contrast interface with a warm coral
//! accent, generous rounding and system UI typography.

use std::path::Path;

use egui::{
    Color32, FontData, FontDefinitions, FontFamily, FontId, Margin, Shadow, Stroke, TextStyle,
    Vec2, Visuals,
};

pub const BG: Color32 = Color32::from_rgb(10, 12, 17);
pub const BG_SOFT: Color32 = Color32::from_rgb(14, 17, 24);
pub const PANEL: Color32 = Color32::from_rgb(17, 20, 28);
pub const CARD: Color32 = Color32::from_rgb(22, 26, 36);
pub const CARD_HI: Color32 = Color32::from_rgb(28, 33, 45);
pub const CARD_HOVER: Color32 = Color32::from_rgb(34, 40, 54);
pub const BORDER: Color32 = Color32::from_rgb(38, 44, 58);
pub const BORDER_HI: Color32 = Color32::from_rgb(52, 60, 78);
pub const TEXT: Color32 = Color32::from_rgb(237, 241, 247);
pub const TEXT_SOFT: Color32 = Color32::from_rgb(190, 198, 214);
pub const MUTED: Color32 = Color32::from_rgb(137, 147, 166);
pub const FAINT: Color32 = Color32::from_rgb(91, 101, 120);
pub const ACCENT: Color32 = Color32::from_rgb(255, 91, 108);
pub const ACCENT_HOVER: Color32 = Color32::from_rgb(255, 112, 127);
pub const ACCENT_ACTIVE: Color32 = Color32::from_rgb(229, 72, 89);
pub const ACCENT_SOFT: Color32 = Color32::from_rgba_premultiplied(40, 14, 17, 40);
pub const VIOLET: Color32 = Color32::from_rgb(124, 140, 255);
pub const SUCCESS: Color32 = Color32::from_rgb(61, 220, 151);
pub const WARNING: Color32 = Color32::from_rgb(255, 200, 87);
pub const DANGER: Color32 = Color32::from_rgb(255, 99, 99);

pub fn apply(ctx: &egui::Context) {
    install_fonts(ctx);

    let mut style = (*ctx.style()).clone();

    style.animation_time = 0.16;
    style.spacing.item_spacing = Vec2::new(9.0, 9.0);
    style.spacing.button_padding = Vec2::new(13.0, 7.0);
    style.spacing.interact_size = Vec2::new(0.0, 34.0);
    style.spacing.slider_width = 150.0;
    style.spacing.combo_width = 160.0;
    style.spacing.window_margin = Margin::same(18.0);
    style.spacing.menu_margin = Margin::same(8.0);
    style.spacing.indent = 18.0;
    style.spacing.scroll.bar_width = 6.0;
    style.spacing.scroll.bar_inner_margin = 4.0;
    style.spacing.scroll.bar_outer_margin = 2.0;
    // Keep scrollbars floating so they overlay the content instead of stealing
    // width and nudging text out of alignment with the fixed chrome.
    style.spacing.scroll.floating = true;
    // Reserve a lane for the floating bar. With zero allocated width the bar
    // painted on top of the content and crossed the LIVE pill and sidebar cards.
    style.spacing.scroll.floating_allocated_width = 8.0;
    style.spacing.scroll.floating_width = 4.0;
    // A faint handle at rest, so a long panel reads as scrollable instead of
    // looking like its last row was cut off.
    style.spacing.scroll.foreground_color = true;
    style.spacing.scroll.dormant_handle_opacity = 0.30;

    style.text_styles.insert(
        TextStyle::Heading,
        FontId::new(27.0, FontFamily::Name("display".into())),
    );
    style
        .text_styles
        .insert(TextStyle::Body, FontId::new(14.0, FontFamily::Proportional));
    style.text_styles.insert(
        TextStyle::Button,
        FontId::new(14.0, FontFamily::Proportional),
    );
    style.text_styles.insert(
        TextStyle::Small,
        FontId::new(12.0, FontFamily::Proportional),
    );
    style.text_styles.insert(
        TextStyle::Monospace,
        FontId::new(12.5, FontFamily::Monospace),
    );

    let mut visuals = Visuals::dark();
    visuals.panel_fill = BG;
    visuals.window_fill = PANEL;
    visuals.extreme_bg_color = Color32::from_rgb(11, 14, 20);
    visuals.faint_bg_color = Color32::from_rgb(20, 24, 33);
    visuals.code_bg_color = Color32::from_rgb(15, 18, 25);
    visuals.window_stroke = Stroke::new(1.0_f32, BORDER);
    visuals.window_rounding = 16.0.into();
    visuals.menu_rounding = 12.0.into();
    visuals.window_shadow = Shadow {
        offset: Vec2::new(0.0, 14.0),
        blur: 40.0,
        spread: 0.0,
        color: Color32::from_black_alpha(140),
    };
    visuals.popup_shadow = Shadow {
        offset: Vec2::new(0.0, 8.0),
        blur: 24.0,
        spread: 0.0,
        color: Color32::from_black_alpha(120),
    };
    visuals.selection.bg_fill = ACCENT_SOFT;
    visuals.selection.stroke = Stroke::new(1.0_f32, ACCENT);
    visuals.hyperlink_color = ACCENT;
    visuals.warn_fg_color = WARNING;
    visuals.error_fg_color = DANGER;

    let rounding = 10.0.into();
    visuals.widgets.noninteractive.bg_fill = PANEL;
    visuals.widgets.noninteractive.weak_bg_fill = PANEL;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, BORDER);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, TEXT_SOFT);
    visuals.widgets.noninteractive.rounding = rounding;

    visuals.widgets.inactive.bg_fill = CARD;
    visuals.widgets.inactive.weak_bg_fill = CARD;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, BORDER);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, TEXT);
    visuals.widgets.inactive.rounding = rounding;

    visuals.widgets.hovered.bg_fill = CARD_HOVER;
    visuals.widgets.hovered.weak_bg_fill = CARD_HOVER;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, BORDER_HI);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, Color32::WHITE);
    visuals.widgets.hovered.rounding = rounding;

    visuals.widgets.active.bg_fill = ACCENT;
    visuals.widgets.active.weak_bg_fill = ACCENT;
    visuals.widgets.active.bg_stroke = Stroke::new(1.0_f32, ACCENT_HOVER);
    visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, Color32::WHITE);
    visuals.widgets.active.rounding = rounding;

    visuals.widgets.open.bg_fill = CARD_HI;
    visuals.widgets.open.weak_bg_fill = CARD_HI;
    visuals.widgets.open.bg_stroke = Stroke::new(1.0_f32, BORDER_HI);
    visuals.widgets.open.fg_stroke = Stroke::new(1.0_f32, TEXT);
    visuals.widgets.open.rounding = rounding;

    visuals.override_text_color = Some(TEXT);
    style.visuals = visuals;

    ctx.set_style(style);
}

fn install_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();

    let candidates = [
        ("body", r"C:\Windows\Fonts\segoeui.ttf"),
        ("display", r"C:\Windows\Fonts\segoeuisb.ttf"),
        ("mono", r"C:\Windows\Fonts\consola.ttf"),
    ];

    for (name, path) in candidates {
        if let Ok(bytes) = std::fs::read(Path::new(path)) {
            fonts
                .font_data
                .insert(name.to_string(), FontData::from_owned(bytes));
        }
    }

    if fonts.font_data.contains_key("body") {
        fonts
            .families
            .entry(FontFamily::Proportional)
            .or_default()
            .insert(0, "body".to_string());
    }
    if fonts.font_data.contains_key("mono") {
        fonts
            .families
            .entry(FontFamily::Monospace)
            .or_default()
            .insert(0, "mono".to_string());
    }
    if fonts.font_data.contains_key("display") {
        fonts.families.insert(
            FontFamily::Name("display".into()),
            vec!["display".to_string(), "body".to_string()],
        );
    } else {
        fonts
            .families
            .insert(FontFamily::Name("display".into()), vec!["body".to_string()]);
    }

    ctx.set_fonts(fonts);
}

pub fn soft_card() -> egui::Frame {
    egui::Frame::none()
        .fill(Color32::from_rgb(19, 23, 32))
        .stroke(Stroke::new(1.0_f32, BORDER))
        .rounding(14.0)
        .inner_margin(Margin::same(14.0))
}

pub fn display_font(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("display".into()))
}
