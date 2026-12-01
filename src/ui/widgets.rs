//! Small hand-painted widgets that give Rnes its own personality.

use egui::{
    pos2, vec2, Align2, Color32, FontId, Painter, Pos2, Rect, Response, RichText, Sense, Shape,
    Stroke, Ui, Vec2,
};

use super::theme::*;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ButtonKind {
    Primary,
    Secondary,
    Ghost,
    Danger,
}

pub fn button(ui: &mut Ui, text: &str, kind: ButtonKind) -> Response {
    ui.scope(|ui| {
        let visuals = &mut ui.style_mut().visuals.widgets;
        match kind {
            ButtonKind::Primary => {
                visuals.inactive.weak_bg_fill = ACCENT;
                visuals.inactive.bg_fill = ACCENT;
                visuals.inactive.bg_stroke = Stroke::NONE;
                visuals.inactive.fg_stroke = Stroke::new(1.0_f32, Color32::WHITE);
                visuals.hovered.weak_bg_fill = ACCENT_HOVER;
                visuals.hovered.bg_fill = ACCENT_HOVER;
                visuals.hovered.bg_stroke = Stroke::new(1.0_f32, ACCENT_HOVER);
                visuals.hovered.fg_stroke = Stroke::new(1.0_f32, Color32::WHITE);
                visuals.active.weak_bg_fill = ACCENT_ACTIVE;
                visuals.active.bg_fill = ACCENT_ACTIVE;
                visuals.active.fg_stroke = Stroke::new(1.0_f32, Color32::WHITE);
            }
            ButtonKind::Secondary => {
                visuals.inactive.weak_bg_fill = CARD;
                visuals.inactive.bg_fill = CARD;
                visuals.inactive.bg_stroke = Stroke::new(1.0_f32, BORDER);
                visuals.inactive.fg_stroke = Stroke::new(1.0_f32, TEXT);
                visuals.hovered.weak_bg_fill = CARD_HI;
                visuals.hovered.bg_fill = CARD_HI;
                visuals.hovered.bg_stroke = Stroke::new(1.0_f32, BORDER_HI);
                visuals.hovered.fg_stroke = Stroke::new(1.0_f32, Color32::WHITE);
                visuals.active.weak_bg_fill = CARD_HOVER;
                visuals.active.bg_fill = CARD_HOVER;
                visuals.active.fg_stroke = Stroke::new(1.0_f32, Color32::WHITE);
            }
            ButtonKind::Ghost => {
                visuals.inactive.weak_bg_fill = Color32::TRANSPARENT;
                visuals.inactive.bg_fill = Color32::TRANSPARENT;
                visuals.inactive.bg_stroke = Stroke::NONE;
                visuals.inactive.fg_stroke = Stroke::new(1.0_f32, MUTED);
                visuals.hovered.weak_bg_fill = CARD_HI;
                visuals.hovered.bg_fill = CARD_HI;
                visuals.hovered.bg_stroke = Stroke::NONE;
                visuals.hovered.fg_stroke = Stroke::new(1.0_f32, TEXT);
                visuals.active.weak_bg_fill = CARD_HOVER;
                visuals.active.bg_fill = CARD_HOVER;
                visuals.active.fg_stroke = Stroke::new(1.0_f32, TEXT);
            }
            ButtonKind::Danger => {
                visuals.inactive.weak_bg_fill = Color32::TRANSPARENT;
                visuals.inactive.bg_fill = Color32::TRANSPARENT;
                visuals.inactive.bg_stroke = Stroke::NONE;
                visuals.inactive.fg_stroke = Stroke::new(1.0_f32, DANGER);
                visuals.hovered.weak_bg_fill = Color32::from_rgba_unmultiplied(255, 99, 99, 24);
                visuals.hovered.bg_fill = Color32::from_rgba_unmultiplied(255, 99, 99, 24);
                visuals.hovered.bg_stroke = Stroke::NONE;
                visuals.hovered.fg_stroke = Stroke::new(1.0_f32, DANGER);
                visuals.active.weak_bg_fill = Color32::from_rgba_unmultiplied(255, 99, 99, 40);
                visuals.active.bg_fill = Color32::from_rgba_unmultiplied(255, 99, 99, 40);
                visuals.active.fg_stroke = Stroke::new(1.0_f32, Color32::WHITE);
            }
        }
        ui.add(
            egui::Button::new(RichText::new(text).size(14.0))
                .rounding(10.0)
                .min_size(vec2(0.0, 36.0)),
        )
    })
    .inner
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    Play,
    Pause,
    Reset,
    Save,
    Load,
    Settings,
    Volume,
    Mute,
    Camera,
    ChevronRight,
    ChevronLeft,
    Close,
    Gamepad,
    Grid,
    Fullscreen,
    Info,
    Trash,
    Plus,
    Folder,
    Search,
    Refresh,
}

pub fn icon_button(ui: &mut Ui, icon: Icon, tooltip: &str) -> Response {
    let size = Vec2::splat(34.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    if ui.is_rect_visible(rect) {
        let hovered = response.hovered();
        if hovered {
            ui.painter().rect_filled(rect, 9.0, CARD_HI);
        }
        paint_icon(
            ui.painter(),
            rect.shrink(8.0),
            icon,
            if hovered { Color32::WHITE } else { MUTED },
            1.6,
        );
    }
    response.on_hover_text(tooltip)
}

pub fn paint_icon(painter: &Painter, rect: Rect, icon: Icon, color: Color32, width: f32) {
    let stroke = Stroke::new(width, color);
    let c = rect.center();
    let w = rect.width();
    let h = rect.height();
    match icon {
        Icon::Play => {
            let points = vec![
                pos2(rect.left() + w * 0.28, rect.top() + h * 0.18),
                pos2(rect.left() + w * 0.28, rect.bottom() - h * 0.18),
                pos2(rect.right() - w * 0.14, c.y),
            ];
            painter.add(Shape::convex_polygon(points, color, Stroke::NONE));
        }
        Icon::Pause => {
            let bar = vec2(w * 0.18, h * 0.66);
            painter.rect_filled(
                Rect::from_min_size(pos2(rect.left() + w * 0.24, c.y - bar.y / 2.0), bar),
                2.0,
                color,
            );
            painter.rect_filled(
                Rect::from_min_size(pos2(rect.right() - w * 0.42, c.y - bar.y / 2.0), bar),
                2.0,
                color,
            );
        }
        Icon::Reset => {
            painter.circle_stroke(c, w * 0.32, stroke);
            let p = pos2(rect.right() - w * 0.14, rect.top() + h * 0.18);
            painter.line_segment([p, pos2(p.x - w * 0.14, p.y)], stroke);
            painter.line_segment([p, pos2(p.x, p.y + h * 0.14)], stroke);
        }
        Icon::Save => {
            let body = rect.shrink(w * 0.12);
            painter.rect_stroke(body, 2.5, stroke);
            painter.rect_filled(
                Rect::from_min_max(
                    pos2(rect.left() + w * 0.32, rect.top() + h * 0.30),
                    pos2(rect.right() - w * 0.32, rect.top() + h * 0.54),
                ),
                1.0,
                color,
            );
            painter.rect_filled(
                Rect::from_min_max(
                    pos2(rect.left() + w * 0.28, rect.bottom() - h * 0.32),
                    pos2(rect.right() - w * 0.28, rect.bottom() - h * 0.12),
                ),
                1.0,
                color,
            );
        }
        Icon::Load => {
            let body = Rect::from_min_max(
                pos2(rect.left() + w * 0.10, rect.top() + h * 0.22),
                pos2(rect.right() - w * 0.10, rect.bottom() - h * 0.10),
            );
            painter.rect_stroke(body, 2.5, stroke);
            painter.line_segment(
                [
                    pos2(c.x, rect.top() + h * 0.38),
                    pos2(c.x, rect.bottom() - h * 0.34),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    pos2(c.x, rect.bottom() - h * 0.34),
                    pos2(c.x - w * 0.12, rect.bottom() - h * 0.48),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    pos2(c.x, rect.bottom() - h * 0.34),
                    pos2(c.x + w * 0.12, rect.bottom() - h * 0.48),
                ],
                stroke,
            );
        }
        Icon::Settings => {
            painter.circle_stroke(c, w * 0.22, stroke);
            for i in 0..8 {
                let angle = i as f32 * std::f32::consts::TAU / 8.0;
                let a = c + vec2(angle.cos(), angle.sin()) * (w * 0.29);
                let b = c + vec2(angle.cos(), angle.sin()) * (w * 0.44);
                painter.line_segment([a, b], stroke);
            }
        }
        Icon::Volume => {
            let points = vec![
                pos2(rect.left() + w * 0.10, c.y - h * 0.13),
                pos2(rect.left() + w * 0.28, c.y - h * 0.13),
                pos2(rect.left() + w * 0.50, c.y - h * 0.34),
                pos2(rect.left() + w * 0.50, c.y + h * 0.34),
                pos2(rect.left() + w * 0.28, c.y + h * 0.13),
                pos2(rect.left() + w * 0.10, c.y + h * 0.13),
            ];
            painter.add(Shape::convex_polygon(points, color, Stroke::NONE));
            arc(
                painter,
                c + vec2(w * 0.06, 0.0),
                w * 0.28,
                -0.8,
                0.8,
                10,
                stroke,
            );
        }
        Icon::Mute => {
            let points = vec![
                pos2(rect.left() + w * 0.10, c.y - h * 0.13),
                pos2(rect.left() + w * 0.28, c.y - h * 0.13),
                pos2(rect.left() + w * 0.50, c.y - h * 0.34),
                pos2(rect.left() + w * 0.50, c.y + h * 0.34),
                pos2(rect.left() + w * 0.28, c.y + h * 0.13),
                pos2(rect.left() + w * 0.10, c.y + h * 0.13),
            ];
            painter.add(Shape::convex_polygon(points, color, Stroke::NONE));
            painter.line_segment(
                [
                    pos2(rect.left() + w * 0.66, c.y - h * 0.16),
                    pos2(rect.right() - w * 0.10, c.y + h * 0.16),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    pos2(rect.right() - w * 0.10, c.y - h * 0.16),
                    pos2(rect.left() + w * 0.66, c.y + h * 0.16),
                ],
                stroke,
            );
        }
        Icon::Camera => {
            let body = Rect::from_min_max(
                pos2(rect.left() + w * 0.08, rect.top() + h * 0.28),
                pos2(rect.right() - w * 0.08, rect.bottom() - h * 0.16),
            );
            painter.rect_stroke(body, 2.5, stroke);
            painter.circle_stroke(c, w * 0.16, stroke);
            painter.line_segment(
                [
                    pos2(rect.left() + w * 0.30, rect.top() + h * 0.28),
                    pos2(rect.left() + w * 0.38, rect.top() + h * 0.18),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    pos2(rect.left() + w * 0.38, rect.top() + h * 0.18),
                    pos2(rect.left() + w * 0.52, rect.top() + h * 0.18),
                ],
                stroke,
            );
        }
        Icon::ChevronRight => {
            painter.line_segment(
                [
                    pos2(rect.left() + w * 0.38, rect.top() + h * 0.24),
                    pos2(rect.right() - w * 0.34, c.y),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    pos2(rect.right() - w * 0.34, c.y),
                    pos2(rect.left() + w * 0.38, rect.bottom() - h * 0.24),
                ],
                stroke,
            );
        }
        Icon::ChevronLeft => {
            painter.line_segment(
                [
                    pos2(rect.right() - w * 0.38, rect.top() + h * 0.24),
                    pos2(rect.left() + w * 0.34, c.y),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    pos2(rect.left() + w * 0.34, c.y),
                    pos2(rect.right() - w * 0.38, rect.bottom() - h * 0.24),
                ],
                stroke,
            );
        }
        Icon::Close => {
            painter.line_segment(
                [
                    pos2(rect.left() + w * 0.24, rect.top() + h * 0.24),
                    pos2(rect.right() - w * 0.24, rect.bottom() - h * 0.24),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    pos2(rect.right() - w * 0.24, rect.top() + h * 0.24),
                    pos2(rect.left() + w * 0.24, rect.bottom() - h * 0.24),
                ],
                stroke,
            );
        }
        Icon::Gamepad => {
            let body = Rect::from_min_max(
                pos2(rect.left() + w * 0.04, rect.top() + h * 0.30),
                pos2(rect.right() - w * 0.04, rect.bottom() - h * 0.28),
            );
            painter.rect_stroke(body, 6.0, stroke);
            painter.line_segment(
                [
                    pos2(rect.left() + w * 0.24, c.y - h * 0.05),
                    pos2(rect.left() + w * 0.24, c.y + h * 0.17),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    pos2(rect.left() + w * 0.16, c.y + h * 0.06),
                    pos2(rect.left() + w * 0.32, c.y + h * 0.06),
                ],
                stroke,
            );
            painter.circle_filled(pos2(rect.right() - w * 0.24, c.y + h * 0.02), 1.6, color);
            painter.circle_filled(pos2(rect.right() - w * 0.34, c.y + h * 0.12), 1.6, color);
        }
        Icon::Grid => {
            let gap = w * 0.08;
            let cell = (w - gap * 3.0) / 2.0;
            for y in 0..2 {
                for x in 0..2 {
                    let min = pos2(
                        rect.left() + gap + x as f32 * (cell + gap),
                        rect.top() + gap + y as f32 * (cell + gap),
                    );
                    painter.rect_stroke(Rect::from_min_size(min, Vec2::splat(cell)), 2.0, stroke);
                }
            }
        }
        Icon::Fullscreen => {
            let l = 0.24;
            painter.line_segment(
                [
                    pos2(rect.left() + w * l, rect.top() + h * 0.10),
                    pos2(rect.left() + w * l, rect.top() + h * l),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    pos2(rect.left() + w * 0.10, rect.top() + h * l),
                    pos2(rect.left() + w * l, rect.top() + h * l),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    pos2(rect.right() - w * l, rect.top() + h * 0.10),
                    pos2(rect.right() - w * l, rect.top() + h * l),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    pos2(rect.right() - w * 0.10, rect.top() + h * l),
                    pos2(rect.right() - w * l, rect.top() + h * l),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    pos2(rect.left() + w * l, rect.bottom() - h * 0.10),
                    pos2(rect.left() + w * l, rect.bottom() - h * l),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    pos2(rect.left() + w * 0.10, rect.bottom() - h * l),
                    pos2(rect.left() + w * l, rect.bottom() - h * l),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    pos2(rect.right() - w * l, rect.bottom() - h * 0.10),
                    pos2(rect.right() - w * l, rect.bottom() - h * l),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    pos2(rect.right() - w * 0.10, rect.bottom() - h * l),
                    pos2(rect.right() - w * l, rect.bottom() - h * l),
                ],
                stroke,
            );
        }
        Icon::Info => {
            painter.circle_stroke(c, w * 0.40, stroke);
            painter.circle_filled(pos2(c.x, rect.top() + h * 0.30), 1.6, color);
            painter.line_segment(
                [
                    pos2(c.x, rect.top() + h * 0.44),
                    pos2(c.x, rect.bottom() - h * 0.28),
                ],
                stroke,
            );
        }
        Icon::Trash => {
            painter.rect_stroke(
                Rect::from_min_max(
                    pos2(rect.left() + w * 0.24, rect.top() + h * 0.28),
                    pos2(rect.right() - w * 0.24, rect.bottom() - h * 0.14),
                ),
                2.0,
                stroke,
            );
            painter.line_segment(
                [
                    pos2(rect.left() + w * 0.14, rect.top() + h * 0.24),
                    pos2(rect.right() - w * 0.14, rect.top() + h * 0.24),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    pos2(c.x - w * 0.08, rect.top() + h * 0.14),
                    pos2(c.x + w * 0.08, rect.top() + h * 0.14),
                ],
                stroke,
            );
        }
        Icon::Plus => {
            painter.line_segment(
                [
                    pos2(c.x, rect.top() + h * 0.22),
                    pos2(c.x, rect.bottom() - h * 0.22),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    pos2(rect.left() + w * 0.22, c.y),
                    pos2(rect.right() - w * 0.22, c.y),
                ],
                stroke,
            );
        }
        Icon::Folder => {
            let body = Rect::from_min_max(
                pos2(rect.left() + w * 0.08, rect.top() + h * 0.32),
                pos2(rect.right() - w * 0.08, rect.bottom() - h * 0.16),
            );
            painter.rect_stroke(body, 2.2, stroke);
            painter.line_segment(
                [
                    pos2(rect.left() + w * 0.14, rect.top() + h * 0.32),
                    pos2(rect.left() + w * 0.14, rect.top() + h * 0.22),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    pos2(rect.left() + w * 0.14, rect.top() + h * 0.22),
                    pos2(rect.left() + w * 0.40, rect.top() + h * 0.22),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    pos2(rect.left() + w * 0.40, rect.top() + h * 0.22),
                    pos2(rect.left() + w * 0.48, rect.top() + h * 0.32),
                ],
                stroke,
            );
        }
        Icon::Search => {
            painter.circle_stroke(c + vec2(-w * 0.06, -h * 0.06), w * 0.26, stroke);
            painter.line_segment(
                [
                    c + vec2(w * 0.13, h * 0.13),
                    pos2(rect.right() - w * 0.12, rect.bottom() - h * 0.12),
                ],
                stroke,
            );
        }
        Icon::Refresh => {
            let radius = w * 0.32;
            let start = -0.75f32;
            let sweep = std::f32::consts::TAU * 0.80;
            let points: Vec<Pos2> = (0..=26)
                .map(|i| {
                    let a = start + sweep * (i as f32 / 26.0);
                    c + vec2(a.cos(), a.sin()) * radius
                })
                .collect();
            painter.add(Shape::line(points, stroke));
            // A chevron on the open end so the circle reads as an arrow.
            let tip = c + vec2(start.cos(), start.sin()) * radius;
            painter.line_segment([tip, tip + vec2(-w * 0.03, -h * 0.17)], stroke);
            painter.line_segment([tip, tip + vec2(w * 0.16, -h * 0.02)], stroke);
        }
    }
}

fn arc(
    painter: &Painter,
    center: Pos2,
    radius: f32,
    start: f32,
    end: f32,
    segments: usize,
    stroke: Stroke,
) {
    let mut points = Vec::with_capacity(segments + 1);
    for i in 0..=segments {
        let t = start + (end - start) * (i as f32 / segments as f32);
        points.push(center + vec2(t.cos(), t.sin()) * radius);
    }
    painter.add(Shape::line(points, stroke));
}

/// A two-column hint list. Labels are baseline-aligned with their values so
/// rows line up whatever font size each column uses.
pub fn hint_list(ui: &mut Ui, rows: &[(&str, &str)]) {
    egui::Grid::new("rnes_hint_list")
        .num_columns(2)
        .spacing([18.0, 5.0])
        // Plain labels should not inherit the 34 px control height; that made
        // six shortcuts take more vertical room than the whole cartridge card.
        .min_row_height(18.0)
        .show(ui, |ui| {
            for (label, value) in rows {
                ui.label(RichText::new(*label).size(11.5).color(MUTED));
                ui.label(
                    RichText::new(*value)
                        .size(11.5)
                        .color(TEXT_SOFT)
                        .monospace(),
                );
                ui.end_row();
            }
        });
}

pub fn toggle(ui: &mut Ui, on: &mut bool) -> Response {
    let (rect, mut response) = ui.allocate_exact_size(vec2(40.0, 22.0), Sense::click());
    if response.clicked() {
        *on = !*on;
        response.mark_changed();
    }
    let t = ui.ctx().animate_bool(response.id, *on);
    let painter = ui.painter();
    let bg = if *on { ACCENT } else { CARD_HI };
    painter.rect_filled(rect, 11.0, bg);
    painter.rect_stroke(
        rect,
        11.0,
        Stroke::new(1.0_f32, if *on { ACCENT_HOVER } else { BORDER_HI }),
    );
    let knob_x = egui::lerp((rect.left() + 11.0)..=(rect.right() - 11.0), t);
    painter.circle_filled(pos2(knob_x, rect.center().y), 7.5, Color32::WHITE);
    response
}

/// A small hoverable info dot that explains a setting next to its label.
pub fn info(ui: &mut Ui, text: &str) {
    let size = 13.0;
    let (rect, response) = ui.allocate_exact_size(vec2(size, size), Sense::hover());
    if ui.is_rect_visible(rect) {
        let color = if response.hovered() { TEXT_SOFT } else { FAINT };
        ui.painter()
            .circle_stroke(rect.center(), size / 2.0, Stroke::new(1.0_f32, color));
        let galley = ui
            .painter()
            .layout_no_wrap("i".to_owned(), FontId::proportional(9.0), color);
        ui.painter().galley(
            rect.center() - galley.size() / 2.0 + vec2(0.0, 0.5),
            galley,
            color,
        );
    }
    response.on_hover_text(text);
}

/// `toggle_row` with an info dot that explains the setting on hover.
pub fn toggle_row_help(ui: &mut Ui, label: &str, on: &mut bool, help: &str) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.label(RichText::new(label).size(13.5).color(TEXT_SOFT));
        info(ui, help);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            changed = toggle(ui, on).changed();
        });
    });
    changed
}

pub fn pill(ui: &mut Ui, text: &str, color: Color32) {
    let font = FontId::proportional(11.0);
    let galley = ui.painter().layout_no_wrap(text.to_owned(), font, color);
    let size = galley.size() + vec2(18.0, 9.0);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    if !ui.is_rect_visible(rect) {
        return;
    }
    let painter = ui.painter();
    painter.rect_filled(
        rect,
        size.y / 2.0,
        Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 26),
    );
    painter.rect_stroke(
        rect,
        size.y / 2.0,
        Stroke::new(
            1.0_f32,
            Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 80),
        ),
    );
    painter.galley(
        rect.min + vec2(9.0, (size.y - galley.size().y) / 2.0),
        galley,
        color,
    );
}

/// Compact volume rail that matches the rest of the theme better than the
/// stock egui slider (which is far too tall for a 32 px status bar).
pub fn volume_slider(ui: &mut Ui, width: f32, value: &mut f32) -> Response {
    let (rect, mut response) = ui.allocate_exact_size(vec2(width, 18.0), Sense::click_and_drag());
    let rail = Rect::from_center_size(rect.center(), vec2(rect.width() - 10.0, 4.0));
    if response.clicked() || response.dragged() {
        if let Some(pointer) = response.interact_pointer_pos() {
            let next = ((pointer.x - rail.left()) / rail.width()).clamp(0.0, 1.0);
            if (next - *value).abs() > 0.001 {
                *value = next;
                response.mark_changed();
            }
        }
    }
    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        let t = value.clamp(0.0, 1.0);
        painter.rect_filled(rail, 2.0, Color32::from_rgb(38, 44, 56));
        if t > 0.0 {
            painter.rect_filled(
                Rect::from_min_size(rail.left_top(), vec2(rail.width() * t, rail.height())),
                2.0,
                ACCENT,
            );
        }
        let knob = pos2(rail.left() + rail.width() * t, rail.center().y);
        if response.hovered() || response.dragged() {
            painter.circle_filled(knob, 8.0, Color32::from_rgba_unmultiplied(255, 91, 108, 52));
        }
        painter.circle_filled(knob, 4.5, TEXT);
    }
    response
}

pub fn section_label(ui: &mut Ui, text: &str) {
    ui.label(
        RichText::new(text.to_ascii_uppercase())
            .size(10.5)
            .color(FAINT)
            .strong(),
    );
}

pub fn divider(ui: &mut Ui) {
    ui.add_space(2.0);
    let rect = ui.available_rect_before_wrap();
    let y = rect.top();
    ui.painter().line_segment(
        [pos2(rect.left(), y), pos2(rect.right(), y)],
        Stroke::new(1.0_f32, BORDER),
    );
    ui.add_space(9.0);
}

pub fn divider_vertical(ui: &mut Ui) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(1.0, 22.0), Sense::hover());
    ui.painter().line_segment(
        [rect.center_top(), rect.center_bottom()],
        Stroke::new(1.0_f32, BORDER),
    );
    ui.add_space(4.0);
}

pub fn brand_mark(ui: &mut Ui, size: f32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(rect, size * 0.26, ACCENT);
    painter.rect_stroke(
        rect,
        size * 0.26,
        Stroke::new(1.0_f32, Color32::from_white_alpha(60)),
    );
    painter.text(
        rect.center(),
        Align2::CENTER_CENTER,
        "R",
        FontId::new(size * 0.55, egui::FontFamily::Name("display".into())),
        Color32::WHITE,
    );
}

pub fn glow(painter: &Painter, center: Pos2, radius: f32, color: Color32) {
    // A real radial gradient built from a triangle fan. This avoids the visible
    // concentric rings you get from stacking translucent circles.
    let center_color = Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 38);
    let edge_color = Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 0);
    let mut mesh = egui::Mesh::default();
    mesh.vertices.push(egui::epaint::Vertex {
        pos: center,
        uv: egui::epaint::WHITE_UV,
        color: center_color,
    });
    let segments = 48u32;
    for i in 0..=segments {
        let angle = i as f32 / segments as f32 * std::f32::consts::TAU;
        mesh.vertices.push(egui::epaint::Vertex {
            pos: center + vec2(angle.cos(), angle.sin()) * radius,
            uv: egui::epaint::WHITE_UV,
            color: edge_color,
        });
        if i > 0 {
            mesh.indices.extend_from_slice(&[0, i, i + 1]);
        }
    }
    painter.add(Shape::mesh(mesh));
}

pub fn keycap(ui: &mut Ui, text: &str) {
    egui::Frame::none()
        .fill(CARD_HI)
        .stroke(Stroke::new(1.0_f32, BORDER_HI))
        .rounding(6.0)
        .inner_margin(egui::Margin::symmetric(6.0, 2.0))
        .show(ui, |ui| {
            ui.label(RichText::new(text).size(11.0).color(TEXT_SOFT).monospace());
        });
}
