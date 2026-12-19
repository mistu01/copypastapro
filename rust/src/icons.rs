//! Crisp vector icons drawn directly with `egui::Painter`.
//! Zero dependency on system emoji fonts — never renders missing-glyph boxes.

use egui::{pos2, vec2, Color32, CornerRadius, Pos2, Rect, Response, Sense, Stroke, Ui};

fn icon_rect(ui: &mut Ui, size: f32, sense: Sense) -> (Rect, Response) {
    let (rect, resp) = ui.allocate_exact_size(vec2(size, size), sense);
    (rect, resp)
}

/// Interactive square icon button with Neobrutalist border & background.
pub fn icon_button(
    ui: &mut Ui,
    size: f32,
    bg: Color32,
    border: Color32,
    tooltip: &str,
    draw_fn: impl FnOnce(&egui::Painter, Rect),
) -> Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(size, size), Sense::click());
    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        let fill = if resp.is_pointer_button_down_on() {
            bg.gamma_multiply(0.85)
        } else if resp.hovered() {
            Color32::from_rgb(
                bg.r().saturating_add(18),
                bg.g().saturating_add(18),
                bg.b().saturating_add(18),
            )
        } else {
            bg
        };
        p.rect(
            rect,
            CornerRadius::same(6),
            fill,
            Stroke::new(2.0_f32, border),
            egui::StrokeKind::Inside,
        );
        draw_fn(p, rect.shrink(size * 0.22));
    }
    if tooltip.is_empty() {
        resp
    } else {
        resp.on_hover_text(tooltip)
    }
}

/// Small inline icon button (no heavy box, subtle hover highlight).
pub fn small_icon_button(
    ui: &mut Ui,
    size: f32,
    tooltip: &str,
    draw_fn: impl FnOnce(&egui::Painter, Rect),
) -> Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(size, size), Sense::click());
    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        if resp.hovered() {
            p.rect_filled(
                rect,
                CornerRadius::same(5),
                Color32::from_rgba_unmultiplied(255, 255, 255, 22),
            );
        }
        draw_fn(p, rect.shrink(size * 0.18));
    }
    if tooltip.is_empty() {
        resp
    } else {
        resp.on_hover_text(tooltip)
    }
}

/// 6-dot vertical grip handle for dragging windows.
pub fn draw_grip(p: &egui::Painter, r: Rect, color: Color32) {
    let cx = r.center().x;
    let cy = r.center().y;
    let dx = (r.width() * 0.24).max(2.2);
    let dy = (r.height() * 0.26).max(3.4);
    let dot_r = (r.width().min(r.height()) * 0.11).clamp(1.4, 2.2);
    for row in -1..=1 {
        for col in [-1, 1] {
            p.circle_filled(
                pos2(cx + col as f32 * dx, cy + row as f32 * dy),
                dot_r,
                color,
            );
        }
    }
}

pub fn grip_widget(ui: &mut Ui, w: f32, h: f32, color: Color32) -> Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(w, h), Sense::click_and_drag());
    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        if resp.hovered() {
            p.rect_filled(
                rect,
                CornerRadius::same(5),
                Color32::from_rgba_unmultiplied(255, 230, 0, 28),
            );
        }
        draw_grip(p, rect.shrink(2.0), color);
    }
    resp.on_hover_cursor(egui::CursorIcon::Grab)
}

/// Clipboard icon.
pub fn draw_clipboard(p: &egui::Painter, r: Rect, color: Color32) {
    let stroke = Stroke::new(1.8_f32, color);
    let body = Rect::from_min_max(
        pos2(r.min.x + r.width() * 0.14, r.min.y + r.height() * 0.20),
        pos2(r.max.x - r.width() * 0.14, r.max.y - r.height() * 0.06),
    );
    p.rect_stroke(body, CornerRadius::same(2), stroke, egui::StrokeKind::Inside);
    let clip = Rect::from_center_size(
        pos2(r.center().x, r.min.y + r.height() * 0.18),
        vec2(r.width() * 0.42, r.height() * 0.22),
    );
    p.rect_filled(clip, CornerRadius::same(2), color);
    // Two text lines
    let y1 = body.center().y - r.height() * 0.06;
    let y2 = body.center().y + r.height() * 0.14;
    p.line_segment(
        [pos2(body.min.x + 3.0, y1), pos2(body.max.x - 3.0, y1)],
        Stroke::new(1.4_f32, color),
    );
    p.line_segment(
        [pos2(body.min.x + 3.0, y2), pos2(body.max.x - 5.0, y2)],
        Stroke::new(1.4_f32, color),
    );
}

/// Camera / screenshot icon.
pub fn draw_camera(p: &egui::Painter, r: Rect, color: Color32) {
    let stroke = Stroke::new(1.8_f32, color);
    let body = Rect::from_min_max(
        pos2(r.min.x, r.min.y + r.height() * 0.24),
        pos2(r.max.x, r.max.y - r.height() * 0.08),
    );
    p.rect_stroke(body, CornerRadius::same(2), stroke, egui::StrokeKind::Inside);
    let bump = Rect::from_min_max(
        pos2(r.center().x - r.width() * 0.22, r.min.y + r.height() * 0.08),
        pos2(r.center().x + r.width() * 0.22, r.min.y + r.height() * 0.26),
    );
    p.rect_filled(bump, CornerRadius::same(1), color);
    let lens_r = (body.height().min(body.width()) * 0.28).max(2.0);
    p.circle_stroke(body.center(), lens_r, Stroke::new(1.7_f32, color));
}

/// 4-square expand / grid icon.
pub fn draw_grid(p: &egui::Painter, r: Rect, color: Color32) {
    let gap = (r.width() * 0.14).max(1.5);
    let cell_w = (r.width() - gap) * 0.5;
    let cell_h = (r.height() - gap) * 0.5;
    for row in 0..2 {
        for col in 0..2 {
            let min = pos2(
                r.min.x + col as f32 * (cell_w + gap),
                r.min.y + row as f32 * (cell_h + gap),
            );
            p.rect_filled(
                Rect::from_min_size(min, vec2(cell_w, cell_h)),
                CornerRadius::same(1),
                color,
            );
        }
    }
}

/// Minimize minus icon.
pub fn draw_minus(p: &egui::Painter, r: Rect, color: Color32) {
    let y = r.center().y;
    p.line_segment(
        [pos2(r.min.x + 1.0, y), pos2(r.max.x - 1.0, y)],
        Stroke::new(2.2_f32, color),
    );
}

/// Close X cross icon.
pub fn draw_close(p: &egui::Painter, r: Rect, color: Color32) {
    let s = Stroke::new(2.2_f32, color);
    p.line_segment([r.left_top(), r.right_bottom()], s);
    p.line_segment([r.right_top(), r.left_bottom()], s);
}

/// Pushpin icon.
pub fn draw_pin(p: &egui::Painter, r: Rect, color: Color32, filled: bool) {
    let cx = r.center().x;
    let top_y = r.min.y + r.height() * 0.10;
    let head = Rect::from_min_max(
        pos2(cx - r.width() * 0.28, top_y),
        pos2(cx + r.width() * 0.28, top_y + r.height() * 0.44),
    );
    if filled {
        p.rect_filled(head, CornerRadius::same(2), color);
    } else {
        p.rect_stroke(
            head,
            CornerRadius::same(2),
            Stroke::new(1.7_f32, color),
            egui::StrokeKind::Inside,
        );
    }
    let bar_y = head.max.y;
    p.line_segment(
        [
            pos2(cx - r.width() * 0.40, bar_y),
            pos2(cx + r.width() * 0.40, bar_y),
        ],
        Stroke::new(1.9_f32, color),
    );
    p.line_segment(
        [pos2(cx, bar_y), pos2(cx, r.max.y - r.height() * 0.06)],
        Stroke::new(1.8_f32, color),
    );
}

/// Pill bar pin toggle icon (rounded pill dot).
pub fn draw_pill_pin(p: &egui::Painter, r: Rect, color: Color32, filled: bool) {
    let pill = Rect::from_center_size(r.center(), vec2(r.width() * 0.92, r.height() * 0.56));
    let rad = CornerRadius::same((pill.height() * 0.5) as u8);
    if filled {
        p.rect_filled(pill, rad, color);
    } else {
        p.rect_stroke(pill, rad, Stroke::new(1.7_f32, color), egui::StrokeKind::Inside);
    }
}

/// Trash can delete icon.
pub fn draw_trash(p: &egui::Painter, r: Rect, color: Color32) {
    let s = Stroke::new(1.7_f32, color);
    let lid_y = r.min.y + r.height() * 0.24;
    p.line_segment([pos2(r.min.x, lid_y), pos2(r.max.x, lid_y)], s);
    let handle = Rect::from_min_max(
        pos2(r.center().x - r.width() * 0.20, r.min.y + r.height() * 0.06),
        pos2(r.center().x + r.width() * 0.20, lid_y),
    );
    p.rect_stroke(handle, CornerRadius::same(1), s, egui::StrokeKind::Inside);
    let body = Rect::from_min_max(
        pos2(r.min.x + r.width() * 0.14, lid_y + 1.5),
        pos2(r.max.x - r.width() * 0.14, r.max.y - r.height() * 0.04),
    );
    p.rect_stroke(body, CornerRadius::same(1), s, egui::StrokeKind::Inside);
    let x1 = body.center().x - body.width() * 0.18;
    let x2 = body.center().x + body.width() * 0.18;
    p.line_segment([pos2(x1, body.min.y + 2.5), pos2(x1, body.max.y - 2.5)], Stroke::new(1.2_f32, color));
    p.line_segment([pos2(x2, body.min.y + 2.5), pos2(x2, body.max.y - 2.5)], Stroke::new(1.2_f32, color));
}

/// Key / 2FA icon.
pub fn draw_key(p: &egui::Painter, r: Rect, color: Color32) {
    let s = Stroke::new(1.8_f32, color);
    let ring_c = pos2(r.min.x + r.width() * 0.30, r.center().y);
    let ring_r = (r.height() * 0.26).max(2.2);
    p.circle_stroke(ring_c, ring_r, s);
    let shaft_start = pos2(ring_c.x + ring_r, r.center().y);
    let shaft_end = pos2(r.max.x - 1.0, r.center().y);
    p.line_segment([shaft_start, shaft_end], s);
    let tooth_x1 = shaft_end.x - r.width() * 0.10;
    let tooth_x2 = shaft_end.x - r.width() * 0.26;
    p.line_segment(
        [pos2(tooth_x1, r.center().y), pos2(tooth_x1, r.center().y + r.height() * 0.26)],
        s,
    );
    p.line_segment(
        [pos2(tooth_x2, r.center().y), pos2(tooth_x2, r.center().y + r.height() * 0.18)],
        s,
    );
}

/// Image / photo frame icon.
pub fn draw_image(p: &egui::Painter, r: Rect, color: Color32) {
    let s = Stroke::new(1.6_f32, color);
    p.rect_stroke(r, CornerRadius::same(2), s, egui::StrokeKind::Inside);
    p.circle_filled(
        pos2(r.min.x + r.width() * 0.30, r.min.y + r.height() * 0.32),
        (r.width() * 0.11).max(1.3),
        color,
    );
    let m1 = pos2(r.min.x + 1.5, r.max.y - 2.0);
    let m2 = pos2(r.min.x + r.width() * 0.45, r.center().y + r.height() * 0.05);
    let m3 = pos2(r.min.x + r.width() * 0.68, r.max.y - r.height() * 0.22);
    let m4 = pos2(r.max.x - 1.5, r.max.y - 2.0);
    p.line_segment([m1, m2], s);
    p.line_segment([m2, m3], s);
    p.line_segment([m3, m4], s);
}

/// Magnifying glass search icon.
pub fn draw_search(p: &egui::Painter, r: Rect, color: Color32) {
    let s = Stroke::new(1.8_f32, color);
    let c = pos2(r.min.x + r.width() * 0.40, r.min.y + r.height() * 0.40);
    let rad = (r.width().min(r.height()) * 0.30).max(2.2);
    p.circle_stroke(c, rad, s);
    let h_start = pos2(c.x + rad * 0.72, c.y + rad * 0.72);
    let h_end: Pos2 = pos2(r.max.x - 1.0, r.max.y - 1.0);
    p.line_segment([h_start, h_end], s);
}

/// Left chevron `<` (collapse pill bar).
pub fn draw_chevron_left(p: &egui::Painter, r: Rect, color: Color32) {
    let s = Stroke::new(2.2_f32, color);
    let mid_x = r.min.x + r.width() * 0.30;
    let right_x = r.max.x - r.width() * 0.25;
    p.line_segment([pos2(right_x, r.min.y + 1.0), pos2(mid_x, r.center().y)], s);
    p.line_segment([pos2(mid_x, r.center().y), pos2(right_x, r.max.y - 1.0)], s);
}

/// Right chevron `>` (expand pill bar).
pub fn draw_chevron_right(p: &egui::Painter, r: Rect, color: Color32) {
    let s = Stroke::new(2.2_f32, color);
    let left_x = r.min.x + r.width() * 0.25;
    let mid_x = r.max.x - r.width() * 0.30;
    p.line_segment([pos2(left_x, r.min.y + 1.0), pos2(mid_x, r.center().y)], s);
    p.line_segment([pos2(mid_x, r.center().y), pos2(left_x, r.max.y - 1.0)], s);
}

/// Cursor / Select tool icon.
pub fn draw_cursor(p: &egui::Painter, r: Rect, color: Color32) {
    let pts = vec![
        pos2(r.min.x + r.width() * 0.20, r.min.y + r.height() * 0.10),
        pos2(r.min.x + r.width() * 0.20, r.max.y - r.height() * 0.16),
        pos2(r.min.x + r.width() * 0.44, r.max.y - r.height() * 0.34),
        pos2(r.min.x + r.width() * 0.62, r.max.y - r.height() * 0.10),
        pos2(r.min.x + r.width() * 0.74, r.max.y - r.height() * 0.18),
        pos2(r.min.x + r.width() * 0.56, r.max.y - r.height() * 0.40),
        pos2(r.max.x - r.width() * 0.14, r.max.y - r.height() * 0.42),
    ];
    p.add(egui::Shape::convex_polygon(pts, color, Stroke::NONE));
}

/// Pen / freehand draw tool icon.
pub fn draw_pen(p: &egui::Painter, r: Rect, color: Color32) {
    let s = Stroke::new(2.0_f32, color);
    let tip = pos2(r.min.x + r.width() * 0.16, r.max.y - r.height() * 0.14);
    let top = pos2(r.max.x - r.width() * 0.14, r.min.y + r.height() * 0.16);
    p.line_segment([tip, top], s);
    let nib_a = pos2(r.min.x + r.width() * 0.12, r.max.y - r.height() * 0.10);
    let nib_b = pos2(r.min.x + r.width() * 0.34, r.max.y - r.height() * 0.16);
    let nib_c = pos2(r.min.x + r.width() * 0.18, r.max.y - r.height() * 0.34);
    p.line_segment([nib_a, nib_b], Stroke::new(1.5_f32, color));
    p.line_segment([nib_a, nib_c], Stroke::new(1.5_f32, color));
}

/// Highlighter marker tool icon.
pub fn draw_highlighter(p: &egui::Painter, r: Rect, color: Color32) {
    let body_start = pos2(r.min.x + r.width() * 0.28, r.max.y - r.height() * 0.28);
    let body_end = pos2(r.max.x - r.width() * 0.14, r.min.y + r.height() * 0.16);
    p.line_segment([body_start, body_end], Stroke::new(4.2_f32, color));
    // Highlighter underline stroke
    p.line_segment(
        [
            pos2(r.min.x + r.width() * 0.10, r.max.y - r.height() * 0.10),
            pos2(r.max.x - r.width() * 0.14, r.max.y - r.height() * 0.10),
        ],
        Stroke::new(2.2_f32, color),
    );
}

/// Rectangle annotation tool icon.
pub fn draw_rect_tool(p: &egui::Painter, r: Rect, color: Color32) {
    let inner = r.shrink(r.width() * 0.08);
    p.rect_stroke(
        inner,
        CornerRadius::same(1),
        Stroke::new(2.0_f32, color),
        egui::StrokeKind::Inside,
    );
}

/// Rectangle fill mode icon: 0 = outline, 1 = translucent tint, 2 = solid opaque.
pub fn draw_rect_fill_mode(p: &egui::Painter, r: Rect, color: Color32, mode: u8) {
    let inner = r.shrink(r.width() * 0.08);
    match mode {
        1 => {
            let tint = Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 100);
            p.rect_filled(inner, CornerRadius::same(2), tint);
        }
        2 => {
            p.rect_filled(inner, CornerRadius::same(2), color);
        }
        _ => {}
    }
    p.rect_stroke(
        inner,
        CornerRadius::same(2),
        Stroke::new(2.0_f32, color),
        egui::StrokeKind::Inside,
    );
}

/// Arrow annotation tool icon.
pub fn draw_arrow_tool(p: &egui::Painter, r: Rect, color: Color32) {
    let s = Stroke::new(2.0_f32, color);
    let start = pos2(r.min.x + r.width() * 0.14, r.max.y - r.height() * 0.14);
    let end = pos2(r.max.x - r.width() * 0.14, r.min.y + r.height() * 0.14);
    p.line_segment([start, end], s);
    p.line_segment([end, pos2(end.x - r.width() * 0.34, end.y)], s);
    p.line_segment([end, pos2(end.x, end.y + r.height() * 0.34)], s);
}

/// Undo arrow icon.
pub fn draw_undo(p: &egui::Painter, r: Rect, color: Color32) {
    let s = Stroke::new(2.0_f32, color);
    let left = pos2(r.min.x + r.width() * 0.14, r.min.y + r.height() * 0.42);
    let mid = pos2(r.max.x - r.width() * 0.18, r.min.y + r.height() * 0.42);
    let bot = pos2(r.max.x - r.width() * 0.18, r.max.y - r.height() * 0.18);
    let bot_l = pos2(r.min.x + r.width() * 0.34, r.max.y - r.height() * 0.18);
    p.line_segment([left, mid], s);
    p.line_segment([mid, bot], s);
    p.line_segment([bot, bot_l], s);
    p.line_segment([left, pos2(left.x + r.width() * 0.24, left.y - r.height() * 0.22)], s);
    p.line_segment([left, pos2(left.x + r.width() * 0.24, left.y + r.height() * 0.22)], s);
}

/// Copy icon (two overlapping rectangles).
pub fn draw_copy(p: &egui::Painter, r: Rect, color: Color32) {
    let s = Stroke::new(1.7_f32, color);
    let back = Rect::from_min_max(
        pos2(r.min.x + r.width() * 0.10, r.min.y + r.height() * 0.10),
        pos2(r.max.x - r.width() * 0.26, r.max.y - r.height() * 0.26),
    );
    let front = Rect::from_min_max(
        pos2(r.min.x + r.width() * 0.28, r.min.y + r.height() * 0.28),
        pos2(r.max.x - r.width() * 0.08, r.max.y - r.height() * 0.08),
    );
    p.rect_stroke(back, CornerRadius::same(1), s, egui::StrokeKind::Inside);
    p.rect_stroke(front, CornerRadius::same(1), s, egui::StrokeKind::Inside);
}

/// Save / floppy icon.
pub fn draw_save(p: &egui::Painter, r: Rect, color: Color32) {
    let s = Stroke::new(1.7_f32, color);
    let outer = r.shrink(r.width() * 0.08);
    p.rect_stroke(outer, CornerRadius::same(2), s, egui::StrokeKind::Inside);
    let top_slot = Rect::from_min_max(
        pos2(outer.min.x + outer.width() * 0.22, outer.min.y),
        pos2(outer.max.x - outer.width() * 0.22, outer.min.y + outer.height() * 0.34),
    );
    p.rect_filled(top_slot, CornerRadius::same(1), color);
    let bot_slot = Rect::from_min_max(
        pos2(outer.min.x + outer.width() * 0.20, outer.max.y - outer.height() * 0.34),
        pos2(outer.max.x - outer.width() * 0.20, outer.max.y),
    );
    p.rect_stroke(bot_slot, CornerRadius::same(1), Stroke::new(1.3_f32, color), egui::StrokeKind::Inside);
}

/// Inline non-interactive icon widget.
pub fn inline_icon(ui: &mut Ui, size: f32, draw_fn: impl FnOnce(&egui::Painter, Rect)) {
    let (rect, _) = icon_rect(ui, size, Sense::hover());
    if ui.is_rect_visible(rect) {
        draw_fn(ui.painter(), rect);
    }
}
