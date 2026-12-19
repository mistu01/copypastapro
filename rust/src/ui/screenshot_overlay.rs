//! Lightshot-style fullscreen screenshot overlay with Win32 BitBlt capture,
//! region selection, Pen / Arrow / Rect / Highlighter annotations, Copy & Save.

use crate::clipboard;
use crate::database::Database;
use crate::icons;
use crate::image_helper::save_rgba_image;
use crate::paste_helper::PasteHelper;
use crate::theme::{ACCENT_CORAL, ACCENT_CYAN, ACCENT_MINT, ACCENT_YELLOW, BG_ROOT, BORDER_BLACK};
use egui::{
    Color32, CornerRadius, Margin, Pos2, Rect, RichText, Stroke, TextureHandle, ViewportBuilder,
    ViewportId,
};
use image::{DynamicImage, Rgba, RgbaImage};
use std::ptr;
use windows_sys::Win32::Graphics::Gdi::{
    BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject, GetDC, GetDIBits,
    ReleaseDC, SelectObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, SRCCOPY,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetSystemMetrics, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tool {
    Select,
    Pen,
    Arrow,
    Rect,
    Highlighter,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RectFillMode {
    None,
    Semi,
    Solid,
}

impl RectFillMode {
    pub fn next(self) -> Self {
        match self {
            Self::None => Self::Semi,
            Self::Semi => Self::Solid,
            Self::Solid => Self::None,
        }
    }

    pub fn as_u8(self) -> u8 {
        match self {
            Self::None => 0,
            Self::Semi => 1,
            Self::Solid => 2,
        }
    }
}

#[derive(Debug, Clone)]
pub enum Annotation {
    Stroke {
        points: Vec<Pos2>,
        color: Color32,
        width: f32,
    },
    Rect {
        rect: Rect,
        color: Color32,
        width: f32,
        fill_color: Option<Color32>,
    },
    Arrow {
        start: Pos2,
        end: Pos2,
        color: Color32,
        width: f32,
    },
}

pub enum ScreenshotAction {
    None,
    Completed(String),
    Cancelled,
}

pub struct ScreenshotOverlay {
    pub active: bool,
    screen_origin: (i32, i32),
    screen_size: (u32, u32),
    captured_rgba: Option<RgbaImage>,
    texture: Option<TextureHandle>,
    selection: Option<Rect>,
    drag_start: Option<Pos2>,
    tool: Tool,
    color: Color32,
    rect_fill_mode: RectFillMode,
    rect_fill_intensity: f32,
    annotations: Vec<Annotation>,
    active_stroke: Vec<Pos2>,
    shape_start: Option<Pos2>,
}

impl ScreenshotOverlay {
    pub fn new() -> Self {
        Self {
            active: false,
            screen_origin: (0, 0),
            screen_size: (0, 0),
            captured_rgba: None,
            texture: None,
            selection: None,
            drag_start: None,
            tool: Tool::Select,
            color: ACCENT_CORAL,
            rect_fill_mode: RectFillMode::None,
            rect_fill_intensity: 0.28,
            annotations: Vec::new(),
            active_stroke: Vec::new(),
            shape_start: None,
        }
    }

    pub fn capture_and_open(&mut self) {
        if let Some((ox, oy, rgba)) = capture_virtual_screen() {
            self.screen_origin = (ox, oy);
            self.screen_size = (rgba.width(), rgba.height());
            self.captured_rgba = Some(rgba);
            self.texture = None;
            self.selection = None;
            self.drag_start = None;
            self.tool = Tool::Select;
            self.annotations.clear();
            self.active_stroke.clear();
            self.shape_start = None;
            self.active = true;
        }
    }

    fn current_rect_fill_color(&self) -> Option<Color32> {
        match self.rect_fill_mode {
            RectFillMode::None => None,
            RectFillMode::Semi => {
                let a = (self.rect_fill_intensity.clamp(0.05, 0.95) * 255.0).round() as u8;
                Some(Color32::from_rgba_unmultiplied(
                    self.color.r(),
                    self.color.g(),
                    self.color.b(),
                    a,
                ))
            }
            RectFillMode::Solid => Some(self.color),
        }
    }

    pub fn close(&mut self) {
        self.active = false;
        self.captured_rgba = None;
        self.texture = None;
        self.annotations.clear();
    }

    pub fn render(
        &mut self,
        ctx: &egui::Context,
        db: &Database,
        paste_helper: &PasteHelper,
    ) -> ScreenshotAction {
        if !self.active {
            return ScreenshotAction::None;
        }
        let mut action = ScreenshotAction::None;

        let vp_id = ViewportId::from_hash_of("screenshot_overlay");
        let (ox, oy) = self.screen_origin;
        let (sw, sh) = self.screen_size;

        let builder = ViewportBuilder::default()
            .with_title("CopyPasta Screenshot")
            .with_position(egui::pos2(ox as f32, oy as f32))
            .with_inner_size(egui::vec2(sw as f32, sh as f32))
            .with_decorations(false)
            .with_always_on_top()
            .with_taskbar(false)
            .with_resizable(false);

        ctx.show_viewport_immediate(vp_id, builder, |ctx, _class| {
            if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
                action = ScreenshotAction::Cancelled;
                return;
            }
            if ctx.input(|i| i.key_pressed(egui::Key::F)) {
                self.rect_fill_mode = self.rect_fill_mode.next();
                self.tool = Tool::Rect;
            }

            // Lazily upload texture directly from RGBA buffer (zero extra clone, crisp 1:1 NEAREST)
            if self.texture.is_none() {
                if let Some(ref rgba) = self.captured_rgba {
                    let size = [rgba.width() as usize, rgba.height() as usize];
                    let ci = egui::ColorImage::from_rgba_unmultiplied(size, rgba.as_raw());
                    self.texture = Some(ctx.load_texture(
                        "screenshot_bg",
                        ci,
                        egui::TextureOptions::NEAREST,
                    ));
                }
            }

            egui::CentralPanel::default()
                .frame(egui::Frame::NONE.fill(Color32::BLACK))
                .show(ctx, |ui| {
                    let full_rect = ui.max_rect();
                    let resp = ui.allocate_rect(full_rect, egui::Sense::click_and_drag());
                    let painter = ui.painter_at(full_rect);

                    // Draw captured screen
                    if let Some(ref tex) = self.texture {
                        painter.image(
                            tex.id(),
                            full_rect,
                            Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                            Color32::WHITE,
                        );
                    }

                    // Dim outside selection
                    let dim = Color32::from_rgba_unmultiplied(0, 0, 0, 130);
                    if let Some(sel) = self.selection {
                        let r = sel.intersect(full_rect);
                        painter.rect_filled(Rect::from_min_max(full_rect.min, Pos2::new(full_rect.max.x, r.min.y)), 0.0, dim);
                        painter.rect_filled(Rect::from_min_max(Pos2::new(full_rect.min.x, r.max.y), full_rect.max), 0.0, dim);
                        painter.rect_filled(Rect::from_min_max(Pos2::new(full_rect.min.x, r.min.y), Pos2::new(r.min.x, r.max.y)), 0.0, dim);
                        painter.rect_filled(Rect::from_min_max(Pos2::new(r.max.x, r.min.y), Pos2::new(full_rect.max.x, r.max.y)), 0.0, dim);
                        painter.rect_stroke(r, 0.0, Stroke::new(2.0, ACCENT_YELLOW), egui::StrokeKind::Outside);
                    } else {
                        painter.rect_filled(full_rect, 0.0, dim);
                    }

                    // Render existing annotations
                    for ann in &self.annotations {
                        paint_annotation(&painter, ann);
                    }
                    if !self.active_stroke.is_empty() {
                        let col = if self.tool == Tool::Highlighter {
                            Color32::from_rgba_unmultiplied(self.color.r(), self.color.g(), self.color.b(), 110)
                        } else {
                            self.color
                        };
                        let w = if self.tool == Tool::Highlighter { 16.0 } else { 3.0 };
                        for pair in self.active_stroke.windows(2) {
                            painter.line_segment([pair[0], pair[1]], Stroke::new(w, col));
                        }
                    }

                    // Handle pointer interaction
                    let pointer_pos = ui.input(|i| i.pointer.interact_pos());
                    if self.tool == Tool::Select {
                        if resp.drag_started() {
                            self.drag_start = pointer_pos;
                        }
                        if resp.dragged() {
                            if let (Some(a), Some(b)) = (self.drag_start, pointer_pos) {
                                self.selection = Some(Rect::from_two_pos(a, b));
                            }
                        }
                        if resp.drag_stopped() {
                            self.drag_start = None;
                        }
                    } else if let Some(pos) = pointer_pos {
                        match self.tool {
                            Tool::Pen | Tool::Highlighter => {
                                if resp.dragged() {
                                    self.active_stroke.push(pos);
                                }
                                if resp.drag_stopped() && self.active_stroke.len() > 1 {
                                    let col = if self.tool == Tool::Highlighter {
                                        Color32::from_rgba_unmultiplied(
                                            self.color.r(),
                                            self.color.g(),
                                            self.color.b(),
                                            110,
                                        )
                                    } else {
                                        self.color
                                    };
                                    let width = if self.tool == Tool::Highlighter {
                                        16.0
                                    } else {
                                        3.0
                                    };
                                    self.annotations.push(Annotation::Stroke {
                                        points: std::mem::take(&mut self.active_stroke),
                                        color: col,
                                        width,
                                    });
                                }
                            }
                            Tool::Rect => {
                                if resp.drag_started() {
                                    self.shape_start = Some(pos);
                                }
                                if let Some(start) = self.shape_start {
                                    let preview = Rect::from_two_pos(start, pos);
                                    let fill_color = self.current_rect_fill_color();
                                    if let Some(fc) = fill_color {
                                        painter.rect_filled(preview, 0.0, fc);
                                    }
                                    painter.rect_stroke(
                                        preview,
                                        0.0,
                                        Stroke::new(3.0_f32, self.color),
                                        egui::StrokeKind::Inside,
                                    );
                                    if resp.drag_stopped() {
                                        self.annotations.push(Annotation::Rect {
                                            rect: preview,
                                            color: self.color,
                                            width: 3.0,
                                            fill_color,
                                        });
                                        self.shape_start = None;
                                    }
                                }
                            }
                            Tool::Arrow => {
                                if resp.drag_started() {
                                    self.shape_start = Some(pos);
                                }
                                if let Some(start) = self.shape_start {
                                    paint_arrow(&painter, start, pos, self.color, 3.0);
                                    if resp.drag_stopped() {
                                        self.annotations.push(Annotation::Arrow {
                                            start,
                                            end: pos,
                                            color: self.color,
                                            width: 3.0,
                                        });
                                        self.shape_start = None;
                                    }
                                }
                            }
                            Tool::Select => {}
                        }
                    }

                    // Action toolbar near selection
                    if let Some(sel) = self.selection {
                        if sel.width() > 8.0 && sel.height() > 8.0 {
                            let tb_pos = Pos2::new(
                                sel.min.x.max(8.0),
                                (sel.max.y + 8.0).min(full_rect.max.y - 48.0),
                            );
                            egui::Area::new(egui::Id::new("screenshot_toolbar"))
                                .fixed_pos(tb_pos)
                                .order(egui::Order::Foreground)
                                .show(ctx, |ui| {
                                    egui::Frame::NONE
                                        .fill(BG_ROOT)
                                        .stroke(Stroke::new(2.0, BORDER_BLACK))
                                        .corner_radius(CornerRadius::same(8))
                                        .inner_margin(Margin::symmetric(8, 5))
                                        .show(ui, |ui| {
                                            ui.horizontal(|ui| {
                                                ui.spacing_mut().item_spacing.x = 5.0;
                                                let tools: [(Tool, &str); 5] = [
                                                    (Tool::Select, "Select"),
                                                    (Tool::Pen, "Pen"),
                                                    (Tool::Highlighter, "Highlighter"),
                                                    (Tool::Rect, "Rectangle"),
                                                    (Tool::Arrow, "Arrow"),
                                                ];
                                                for (t, tip) in tools {
                                                    let active = self.tool == t;
                                                    let bg = if active {
                                                        ACCENT_YELLOW
                                                    } else {
                                                        Color32::from_rgb(0x22, 0x25, 0x2E)
                                                    };
                                                    let fg = if active {
                                                        Color32::BLACK
                                                    } else {
                                                        Color32::WHITE
                                                    };
                                                    if icons::icon_button(ui, 30.0, bg, BORDER_BLACK, tip, |p, r| {
                                                        match t {
                                                            Tool::Select => icons::draw_cursor(p, r, fg),
                                                            Tool::Pen => icons::draw_pen(p, r, fg),
                                                            Tool::Highlighter => icons::draw_highlighter(p, r, fg),
                                                            Tool::Rect => icons::draw_rect_tool(p, r, fg),
                                                            Tool::Arrow => icons::draw_arrow_tool(p, r, fg),
                                                        }
                                                    })
                                                    .clicked()
                                                    {
                                                        self.tool = t;
                                                    }
                                                }

                                                // Dedicated Rectangle Fill Mode toggle (Outline / Semi Tint / Solid)
                                                let fill_active = self.rect_fill_mode != RectFillMode::None;
                                                let fill_tip = match self.rect_fill_mode {
                                                    RectFillMode::None => "Rectangle Fill: Outline only (Click or press F)",
                                                    RectFillMode::Semi => "Rectangle Fill: Translucent Tint (Click or press F)",
                                                    RectFillMode::Solid => "Rectangle Fill: Solid Opaque / Mask (Click or press F)",
                                                };
                                                let fill_bg = if fill_active {
                                                    ACCENT_YELLOW
                                                } else {
                                                    Color32::from_rgb(0x22, 0x25, 0x2E)
                                                };
                                                let fill_fg = if fill_active {
                                                    self.color
                                                } else {
                                                    Color32::WHITE
                                                };
                                                if icons::icon_button(
                                                    ui,
                                                    30.0,
                                                    fill_bg,
                                                    BORDER_BLACK,
                                                    fill_tip,
                                                    |p, r| {
                                                        icons::draw_rect_fill_mode(
                                                            p,
                                                            r,
                                                            fill_fg,
                                                            self.rect_fill_mode.as_u8(),
                                                        )
                                                    },
                                                )
                                                .clicked()
                                                {
                                                    self.rect_fill_mode = self.rect_fill_mode.next();
                                                    self.tool = Tool::Rect;
                                                }

                                                // Fill intensity slider when translucent tint mode is active
                                                if self.rect_fill_mode == RectFillMode::Semi {
                                                    let mut pct = (self.rect_fill_intensity * 100.0).round() as i32;
                                                    if ui
                                                        .add_sized(
                                                            [84.0, 22.0],
                                                            egui::Slider::new(&mut pct, 10..=95)
                                                                .suffix("%"),
                                                        )
                                                        .on_hover_text("Rectangle fill opacity / intensity")
                                                        .changed()
                                                    {
                                                        self.rect_fill_intensity = (pct as f32) / 100.0;
                                                    }
                                                }

                                                if icons::icon_button(
                                                    ui,
                                                    30.0,
                                                    Color32::from_rgb(0x22, 0x25, 0x2E),
                                                    BORDER_BLACK,
                                                    "Undo",
                                                    |p, r| icons::draw_undo(p, r, Color32::WHITE),
                                                )
                                                .clicked()
                                                {
                                                    self.annotations.pop();
                                                }

                                                ui.separator();

                                                for col in [
                                                    ACCENT_CORAL,
                                                    ACCENT_YELLOW,
                                                    ACCENT_MINT,
                                                    ACCENT_CYAN,
                                                    Color32::WHITE,
                                                ] {
                                                    let is_sel = self.color == col;
                                                    let (sw_rect, sw_resp) = ui.allocate_exact_size(
                                                        egui::vec2(22.0, 22.0),
                                                        egui::Sense::click(),
                                                    );
                                                    ui.painter().rect(
                                                        sw_rect,
                                                        CornerRadius::same(5),
                                                        col,
                                                        Stroke::new(
                                                            if is_sel { 2.5_f32 } else { 1.5_f32 },
                                                            if is_sel { Color32::WHITE } else { BORDER_BLACK },
                                                        ),
                                                        egui::StrokeKind::Inside,
                                                    );
                                                    if sw_resp.clicked() {
                                                        self.color = col;
                                                    }
                                                }

                                                ui.separator();

                                                if icons::icon_button(
                                                    ui,
                                                    30.0,
                                                    ACCENT_MINT,
                                                    BORDER_BLACK,
                                                    "Copy to Clipboard",
                                                    |p, r| icons::draw_copy(p, r, Color32::BLACK),
                                                )
                                                .clicked()
                                                {
                                                    if let Some(cropped) = self.crop_and_flatten(full_rect, sel) {
                                                        if let Some(meta) = save_rgba_image(cropped.clone(), None) {
                                                            let dyn_img = DynamicImage::ImageRgba8(cropped);
                                                            clipboard::set_clipboard_image(
                                                                &dyn_img,
                                                                Some(&meta.hash),
                                                                Some(&meta.image_path),
                                                                paste_helper,
                                                            );
                                                            db.add_image_item(&meta);
                                                            action = ScreenshotAction::Completed(
                                                                "Screenshot copied to clipboard & history!".into(),
                                                            );
                                                        }
                                                    }
                                                }

                                                if icons::icon_button(
                                                    ui,
                                                    30.0,
                                                    ACCENT_CYAN,
                                                    BORDER_BLACK,
                                                    "Save PNG",
                                                    |p, r| icons::draw_save(p, r, Color32::BLACK),
                                                )
                                                .clicked()
                                                {
                                                    if let Some(cropped) = self.crop_and_flatten(full_rect, sel) {
                                                        if let Some(path) = rfd::FileDialog::new()
                                                            .add_filter("PNG Image", &["png"])
                                                            .set_file_name("screenshot.png")
                                                            .save_file()
                                                        {
                                                            if cropped.save(&path).is_ok() {
                                                                if let Some(meta) = save_rgba_image(cropped, Some(&path)) {
                                                                    db.add_image_item(&meta);
                                                                }
                                                                action = ScreenshotAction::Completed(
                                                                    format!(
                                                                        "Saved: {}",
                                                                        path.file_name()
                                                                            .map(|f| f.to_string_lossy().into_owned())
                                                                            .unwrap_or_default()
                                                                    ),
                                                                );
                                                            }
                                                        }
                                                    }
                                                }

                                                if icons::icon_button(
                                                    ui,
                                                    30.0,
                                                    ACCENT_CORAL,
                                                    BORDER_BLACK,
                                                    "Cancel (Esc)",
                                                    |p, r| icons::draw_close(p, r, Color32::WHITE),
                                                )
                                                .clicked()
                                                {
                                                    action = ScreenshotAction::Cancelled;
                                                }
                                            });
                                        });
                                });
                        }
                    } else {
                        egui::Area::new(egui::Id::new("screenshot_hint"))
                            .anchor(egui::Align2::CENTER_TOP, egui::vec2(0.0, 24.0))
                            .interactable(false)
                            .show(ctx, |ui| {
                                egui::Frame::NONE
                                    .fill(BG_ROOT)
                                    .stroke(Stroke::new(2.0, BORDER_BLACK))
                                    .corner_radius(CornerRadius::same(8))
                                    .inner_margin(Margin::symmetric(14, 7))
                                    .show(ui, |ui| {
                                        ui.label(
                                            RichText::new("Drag to select region  •  Press Esc to cancel")
                                                .color(ACCENT_YELLOW)
                                                .strong(),
                                        );
                                    });
                            });
                    }
                });
        });

        if !matches!(action, ScreenshotAction::None) {
            self.close();
        }
        action
    }

    fn crop_and_flatten(&self, full_rect: Rect, sel: Rect) -> Option<RgbaImage> {
        let src = self.captured_rgba.as_ref()?;
        let sx = src.width() as f32 / full_rect.width().max(1.0);
        let sy = src.height() as f32 / full_rect.height().max(1.0);

        let x0 = ((sel.min.x - full_rect.min.x) * sx).round().clamp(0.0, src.width() as f32) as u32;
        let y0 = ((sel.min.y - full_rect.min.y) * sy).round().clamp(0.0, src.height() as f32) as u32;
        let x1 = ((sel.max.x - full_rect.min.x) * sx).round().clamp(0.0, src.width() as f32) as u32;
        let y1 = ((sel.max.y - full_rect.min.y) * sy).round().clamp(0.0, src.height() as f32) as u32;

        if x1 <= x0 || y1 <= y0 {
            return None;
        }
        let mut out = image::imageops::crop_imm(src, x0, y0, x1 - x0, y1 - y0).to_image();

        // Rasterize simple annotations onto cropped image
        for ann in &self.annotations {
            match ann {
                Annotation::Stroke {
                    points,
                    color,
                    width,
                } => {
                    let r = (*width * 0.5).max(1.0) as i32;
                    let c = [color.r(), color.g(), color.b(), color.a()];
                    for pair in points.windows(2) {
                        let a = ((pair[0].x - full_rect.min.x) * sx - x0 as f32, (pair[0].y - full_rect.min.y) * sy - y0 as f32);
                        let b = ((pair[1].x - full_rect.min.x) * sx - x0 as f32, (pair[1].y - full_rect.min.y) * sy - y0 as f32);
                        draw_line(&mut out, a, b, c, r);
                    }
                }
                Annotation::Rect {
                    rect,
                    color,
                    width,
                    fill_color,
                } => {
                    let rx0 = (rect.min.x - full_rect.min.x) * sx - x0 as f32;
                    let ry0 = (rect.min.y - full_rect.min.y) * sy - y0 as f32;
                    let rx1 = (rect.max.x - full_rect.min.x) * sx - x0 as f32;
                    let ry1 = (rect.max.y - full_rect.min.y) * sy - y0 as f32;
                    if let Some(fc) = fill_color {
                        draw_filled_rect(
                            &mut out,
                            (rx0, ry0),
                            (rx1, ry1),
                            [fc.r(), fc.g(), fc.b(), fc.a()],
                        );
                    }
                    let c = [color.r(), color.g(), color.b(), color.a()];
                    let r = (*width * 0.5).max(1.0) as i32;
                    draw_line(&mut out, (rx0, ry0), (rx1, ry0), c, r);
                    draw_line(&mut out, (rx1, ry0), (rx1, ry1), c, r);
                    draw_line(&mut out, (rx1, ry1), (rx0, ry1), c, r);
                    draw_line(&mut out, (rx0, ry1), (rx0, ry0), c, r);
                }
                Annotation::Arrow {
                    start,
                    end,
                    color,
                    width,
                } => {
                    let c = [color.r(), color.g(), color.b(), color.a()];
                    let r = (*width * 0.5).max(1.0) as i32;
                    let a = ((start.x - full_rect.min.x) * sx - x0 as f32, (start.y - full_rect.min.y) * sy - y0 as f32);
                    let b = ((end.x - full_rect.min.x) * sx - x0 as f32, (end.y - full_rect.min.y) * sy - y0 as f32);
                    draw_line(&mut out, a, b, c, r);
                }
            }
        }

        Some(out)
    }
}

fn paint_annotation(painter: &egui::Painter, ann: &Annotation) {
    match ann {
        Annotation::Stroke {
            points,
            color,
            width,
        } => {
            for pair in points.windows(2) {
                painter.line_segment([pair[0], pair[1]], Stroke::new(*width, *color));
            }
        }
        Annotation::Rect {
            rect,
            color,
            width,
            fill_color,
        } => {
            if let Some(fc) = fill_color {
                painter.rect_filled(*rect, 0.0, *fc);
            }
            painter.rect_stroke(*rect, 0.0, Stroke::new(*width, *color), egui::StrokeKind::Inside);
        }
        Annotation::Arrow {
            start,
            end,
            color,
            width,
        } => {
            paint_arrow(painter, *start, *end, *color, *width);
        }
    }
}

fn paint_arrow(painter: &egui::Painter, start: Pos2, end: Pos2, color: Color32, width: f32) {
    painter.line_segment([start, end], Stroke::new(width, color));
    let dir = (end - start).normalized();
    let perp = egui::vec2(-dir.y, dir.x);
    let head_len = 14.0;
    let p1 = end - dir * head_len + perp * 6.0;
    let p2 = end - dir * head_len - perp * 6.0;
    painter.line_segment([end, p1], Stroke::new(width, color));
    painter.line_segment([end, p2], Stroke::new(width, color));
}

fn draw_filled_rect(img: &mut RgbaImage, min: (f32, f32), max: (f32, f32), color: [u8; 4]) {
    let (w, h) = (img.width() as i32, img.height() as i32);
    let x0 = min.0.round().clamp(0.0, w as f32) as i32;
    let y0 = min.1.round().clamp(0.0, h as f32) as i32;
    let x1 = max.0.round().clamp(0.0, w as f32) as i32;
    let y1 = max.1.round().clamp(0.0, h as f32) as i32;
    let alpha = color[3] as f32 / 255.0;
    for py in y0..y1 {
        for px in x0..x1 {
            let dst = img.get_pixel(px as u32, py as u32).0;
            let blend = |s: u8, d: u8| -> u8 {
                ((s as f32 * alpha) + (d as f32 * (1.0 - alpha))) as u8
            };
            img.put_pixel(
                px as u32,
                py as u32,
                Rgba([
                    blend(color[0], dst[0]),
                    blend(color[1], dst[1]),
                    blend(color[2], dst[2]),
                    255,
                ]),
            );
        }
    }
}

fn draw_line(img: &mut RgbaImage, a: (f32, f32), b: (f32, f32), color: [u8; 4], radius: i32) {
    let dx = b.0 - a.0;
    let dy = b.1 - a.1;
    let steps = dx.abs().max(dy.abs()).max(1.0) as i32;
    let (w, h) = (img.width() as i32, img.height() as i32);
    let alpha = color[3] as f32 / 255.0;
    for i in 0..=steps {
        let t = i as f32 / steps as f32;
        let cx = (a.0 + dx * t) as i32;
        let cy = (a.1 + dy * t) as i32;
        for oy in -radius..=radius {
            for ox in -radius..=radius {
                if ox * ox + oy * oy <= radius * radius {
                    let px = cx + ox;
                    let py = cy + oy;
                    if px >= 0 && py >= 0 && px < w && py < h {
                        let dst = img.get_pixel(px as u32, py as u32).0;
                        let blend = |s: u8, d: u8| -> u8 {
                            ((s as f32 * alpha) + (d as f32 * (1.0 - alpha))) as u8
                        };
                        img.put_pixel(
                            px as u32,
                            py as u32,
                            Rgba([
                                blend(color[0], dst[0]),
                                blend(color[1], dst[1]),
                                blend(color[2], dst[2]),
                                255,
                            ]),
                        );
                    }
                }
            }
        }
    }
}

/// Capture the entire Windows virtual screen using GDI `BitBlt`.
pub fn capture_virtual_screen() -> Option<(i32, i32, RgbaImage)> {
    unsafe {
        let x = GetSystemMetrics(SM_XVIRTUALSCREEN);
        let y = GetSystemMetrics(SM_YVIRTUALSCREEN);
        let w = GetSystemMetrics(SM_CXVIRTUALSCREEN);
        let h = GetSystemMetrics(SM_CYVIRTUALSCREEN);
        if w <= 0 || h <= 0 {
            return None;
        }

        let hdc_screen = GetDC(ptr::null_mut());
        if hdc_screen.is_null() {
            return None;
        }
        let hdc_mem = CreateCompatibleDC(hdc_screen);
        let hbmp = CreateCompatibleBitmap(hdc_screen, w, h);
        let old = SelectObject(hdc_mem, hbmp);

        BitBlt(hdc_mem, 0, 0, w, h, hdc_screen, x, y, SRCCOPY);

        let mut bmi: BITMAPINFO = std::mem::zeroed();
        bmi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
        bmi.bmiHeader.biWidth = w;
        bmi.bmiHeader.biHeight = -h; // top-down
        bmi.bmiHeader.biPlanes = 1;
        bmi.bmiHeader.biBitCount = 32;
        bmi.bmiHeader.biCompression = BI_RGB;

        let mut bgra = vec![0u8; (w * h * 4) as usize];
        GetDIBits(
            hdc_mem,
            hbmp,
            0,
            h as u32,
            bgra.as_mut_ptr() as *mut _,
            &mut bmi,
            DIB_RGB_COLORS,
        );

        SelectObject(hdc_mem, old);
        DeleteObject(hbmp);
        DeleteDC(hdc_mem);
        ReleaseDC(ptr::null_mut(), hdc_screen);

        // Convert BGRA -> RGBA
        for chunk in bgra.chunks_exact_mut(4) {
            chunk.swap(0, 2);
            chunk[3] = 255;
        }

        let img = RgbaImage::from_raw(w as u32, h as u32, bgra)?;
        Some((x, y, img))
    }
}
