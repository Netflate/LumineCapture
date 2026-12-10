// Frame building, annotations and theme-aware drawing; primitives live in crates/shot-ui.
// UI component rendering lives in ui/<component>/draw.rs
// OCR overlay rendering lives in ocr/draw.rs alongside its state

mod annotations;
pub mod blur;

pub use annotations::{
    draw_annotation, selection_chrome_pad, shadow_color_for, stroke_pen_segment, visual_pad,
};

use crate::types::SelectionEdges;
use crate::types::annotations::Annotation;
use crate::ui::color_popover::ColorPickerPopover;
use crate::ui::magnifier::MagnifierState;
use crate::ui::settings_panel::SettingsPanel;
use crate::ui::toolbar::Toolbar;
use cosmic_text::{Editor, FontSystem, SwashCache};
use shot_ui::paths::{rect_bounds, rounded_rect_path, scale_rect};
use shot_ui::{Corners, Painter};
use std::collections::HashMap;
use tiny_skia::{Color, PathBuilder, Pixmap, Rect, Stroke, Transform};
use usvg::Tree;

/// Above this a panel is light enough to need a dark border.
const BORDER_FLIP: f32 = 0.5;

pub fn panel_border_color(bg: Color) -> Color {
    if shot_ui::paths::luminance(bg) > BORDER_FLIP {
        crate::theme::color::border_on_light().color()
    } else {
        crate::theme::color::border().color()
    }
}

pub trait Themed {
    /// uses sub, since to correclty apply opacity in draws them
    /// in a separate pixmap, and then apply on it as a whole
    /// otherwise icons wouldn't be transparent
    fn panel(
        &mut self,
        cache: &mut Option<Pixmap>,
        pos: (f32, f32),
        size: (f32, f32),
        opacity: f32,
        redraw: bool,
        content: impl FnOnce(&mut Painter),
    );
    fn panel_in(
        &mut self,
        cache: &mut Option<Pixmap>,
        pos: (f32, f32),
        size: (f32, f32),
        opacity: f32,
        redraw: bool,
        corners: Corners,
        content: impl FnOnce(&mut Painter),
    );
    fn restore_above(&mut self, pos: (f32, f32), width: f32, under: Color, over: Color);
    fn progress_bar(&mut self, x: f32, y: f32, w: f32, percent: u8);
    fn item_border(
        &mut self,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        radius: f32,
        stroke_width: f32,
        is_hovered: bool,
        is_selected: bool,
    );
    fn panel_border(&mut self, x: f32, y: f32, w: f32, h: f32, radius: f32, opacity: f32);
    fn panel_border_in(
        &mut self,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        radius: f32,
        opacity: f32,
        corners: Corners,
    );
    // ── common input field stuff ─────────────────────────────────────
    fn input_box(&mut self, rect: Rect, radius: f32);
    fn text_selection(&mut self, rect: Rect, start_x: f32, end_x: f32);
    fn text_caret(&mut self, rect: Rect, cursor_x: f32);
    fn line_edit(
        &mut self,
        rect: Rect,
        display_text: &str,
        editing: Option<&crate::ui::text_field::LineEditState>,
        font_size: f32,
        text_color: Color,
        weight: cosmic_text::Weight,
    );
}

impl Themed for Painter<'_> {
    fn panel(
        &mut self,
        cache: &mut Option<Pixmap>,
        pos: (f32, f32),
        size: (f32, f32),
        opacity: f32,
        redraw: bool,
        content: impl FnOnce(&mut Painter),
    ) {
        self.panel_in(cache, pos, size, opacity, redraw, Corners::All, content);
    }

    fn panel_in(
        &mut self,
        cache: &mut Option<Pixmap>,
        pos: (f32, f32),
        size: (f32, f32),
        opacity: f32,
        redraw: bool,
        corners: Corners,
        content: impl FnOnce(&mut Painter),
    ) {
        let s = self.scale();
        let (px, py) = self.to_px(pos.0, pos.1);
        // rounding is obligatory to avoid desync and visual glitches
        let x = px.round();
        let y = py.round();
        let (w, h) = size;
        let (pw, ph) = ((w * s).ceil() as u32, (h * s).ceil() as u32);

        let fresh = cache
            .as_ref()
            .is_none_or(|p| p.width() != pw || p.height() != ph);
        if fresh {
            *cache = Pixmap::new(pw, ph);
        }
        let Some(pixmap) = cache.as_mut() else {
            return;
        };

        if fresh || redraw {
            pixmap.fill(Color::TRANSPARENT);
            content(&mut self.sub(pixmap));
        }

        self.canvas().draw_pixmap(
            x as i32,
            y as i32,
            pixmap.as_ref(),
            &tiny_skia::PixmapPaint {
                opacity,
                blend_mode: tiny_skia::BlendMode::SourceOver,
                quality: tiny_skia::FilterQuality::Nearest,
            },
            Transform::identity(),
            None,
        );

        // (border follows where the pixmap went after rounding)
        let (bx, by) = (x / s + self.origin().0, y / s + self.origin().1);
        self.panel_border_in(
            bx,
            by,
            w,
            h,
            crate::theme::radius::panel(),
            opacity,
            corners,
        );
    }

    fn restore_above(&mut self, pos: (f32, f32), width: f32, under: Color, over: Color) {
        let s = self.scale();
        let (px, py) = self.to_px(pos.0, pos.1);
        let rows = (crate::theme::stroke::border() * s).ceil();
        let (x, y) = (px.round(), py.round() - rows);
        let Some(strip) = Rect::from_xywh(x, y, (width * s).ceil(), rows) else {
            return;
        };
        let mut paint = tiny_skia::Paint::default();
        paint.set_color(under);
        self.canvas()
            .fill_rect(strip, &paint, Transform::identity(), None);
        let Some(mut layer) = Pixmap::new(strip.width() as u32, rows as u32) else {
            return;
        };
        layer.fill(over);
        // laid on as a picture, like the panel itself, so the rounding is the same
        self.draw_pixmap(x as i32, y as i32, &layer);
    }

    fn progress_bar(&mut self, x: f32, y: f32, w: f32, percent: u8) {
        let h = crate::theme::stroke::progress();
        let filled = match percent {
            0 => 0.0,
            _ => (w * f32::from(percent.min(100)) / 100.0).max(h),
        };
        for (width, fill) in [
            (w, crate::theme::color::track()),
            (filled, crate::theme::color::active()),
        ] {
            if width <= 0.0 {
                continue;
            }
            if let Some(rect) = Rect::from_xywh(x, y, width, h) {
                self.fill_rounded(rect, h / 2.0, fill);
            }
        }
    }

    fn item_border(
        &mut self,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        radius: f32,
        stroke_width: f32,
        is_hovered: bool,
        is_selected: bool,
    ) {
        let color = if is_selected {
            crate::theme::color::active().color()
        } else if is_hovered {
            crate::theme::color::hover().color()
        } else {
            panel_border_color(crate::theme::color::panel().color())
        };
        self.inset_border(x, y, w, h, radius, stroke_width, color, Corners::All);
    }

    fn panel_border(&mut self, x: f32, y: f32, w: f32, h: f32, radius: f32, opacity: f32) {
        self.panel_border_in(x, y, w, h, radius, opacity, Corners::All);
    }

    fn panel_border_in(
        &mut self,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        radius: f32,
        opacity: f32,
        corners: Corners,
    ) {
        let mut color = panel_border_color(crate::theme::color::panel().color());
        color.set_alpha(color.alpha() * opacity);
        self.inset_border(
            x,
            y,
            w,
            h,
            radius,
            crate::theme::stroke::border(),
            color,
            corners,
        );
    }

    fn input_box(&mut self, rect: Rect, radius: f32) {
        self.fill_rounded(rect, radius, crate::theme::color::field());
    }

    fn text_selection(&mut self, rect: Rect, start_x: f32, end_x: f32) {
        let sel_h = rect.height() * crate::config::get().theme.field_text_height;
        let sel_y = rect.top() + (rect.height() - sel_h) / 2.0;
        let Some(sel_rect) = Rect::from_xywh(
            rect.left() + start_x,
            sel_y,
            (end_x - start_x).max(1.0),
            sel_h,
        ) else {
            return;
        };
        let mut paint = tiny_skia::Paint::default();
        paint.set_color(crate::theme::color::text_selection().color());
        paint.anti_alias = true;
        let transform = self.transform();
        self.canvas().fill_rect(sel_rect, &paint, transform, None);
    }

    fn text_caret(&mut self, rect: Rect, cursor_x: f32) {
        let theme = &crate::config::get().theme;
        let cur_h = rect.height() * theme.field_text_height;
        let cur_y = rect.top() + (rect.height() - cur_h) / 2.0;
        let Some(cur_rect) = Rect::from_xywh(
            (rect.left() + cursor_x).round(),
            cur_y,
            theme.caret_width,
            cur_h,
        ) else {
            return;
        };
        let mut paint = tiny_skia::Paint::default();
        paint.set_color(crate::theme::color::caret().color());
        paint.anti_alias = false;
        let transform = self.transform();
        self.canvas().fill_rect(cur_rect, &paint, transform, None);
    }

    fn line_edit(
        &mut self,
        rect: Rect,
        display_text: &str,
        editing: Option<&crate::ui::text_field::LineEditState>,
        font_size: f32,
        text_color: Color,
        weight: cosmic_text::Weight,
    ) {
        let metrics = editing.and_then(|field| {
            let (_, fonts) = self.split();
            fonts.map(|(system, _)| {
                let raw_text = &field.text;
                let line_height = crate::theme::font::line_height();
                let selection = field.selection_byte_range().map(|(start_byte, end_byte)| {
                    let sx = shot_ui::text::measure_text_prefix_width(
                        raw_text,
                        start_byte,
                        font_size,
                        system,
                        line_height,
                    );
                    let ex = shot_ui::text::measure_text_prefix_width(
                        raw_text,
                        end_byte,
                        font_size,
                        system,
                        line_height,
                    );
                    (sx, ex)
                });
                let cx = shot_ui::text::measure_text_prefix_width(
                    raw_text,
                    field.cursor_byte(),
                    font_size,
                    system,
                    line_height,
                );
                (selection, cx)
            })
        });
        if let Some((selection, cx)) = metrics {
            if let Some((sx, ex)) = selection {
                self.text_selection(rect, sx, ex);
            }
            self.text_caret(rect, cx);
        }
        if !display_text.is_empty() {
            self.text(
                rect,
                display_text,
                shot_ui::text::TextStyle::new(font_size, text_color).weight(weight),
            );
        }
    }
}

pub struct TextContext<'a> {
    pub font_system: &'a mut FontSystem,
    pub swash_cache: &'a mut SwashCache,
    pub editors: &'a mut HashMap<u64, Editor<'static>>,
    pub label_glyphs: Option<&'a shot_ui::text::LabelGlyphs>,
}

pub struct RenderRequest<'a> {
    // basic layers
    pub canvas: &'a mut Pixmap,
    pub capture: &'a crate::types::Capture,
    /// what's under `dimmed` when the compositor doesn't show the capture
    /// beneath: the picture of the editor window
    pub base: Option<&'a Pixmap>,
    pub dimmed: &'a mut Pixmap,
    pub band: u32,
    /// close button of a window with its own frame: rect in logical px, hovered
    pub close_button: Option<(Rect, bool)>,
    pub title: Option<Rect>,
    // selection + magnifier + toolbar
    pub selection: Option<&'a Rect>,
    pub selection_hovered: bool,
    pub selection_hint: Option<&'a Rect>,
    pub prev_selection: Option<&'a Rect>,
    pub size_label: Option<crate::ui::size_label::SizeLabel>,
    pub dirty_rect: Option<&'a Rect>,
    pub selection_edges: Option<&'a SelectionEdges>,
    pub selection_dirty: bool,
    pub magnifier: Option<&'a MagnifierState>,
    pub is_mag_monitor: bool,
    /// Eyedropper only: the loupe also carries the colour plate under it.
    pub mag_label: bool,
    pub toolbar: Option<&'a mut Toolbar>,
    pub settings_panel: Option<&'a mut SettingsPanel>,
    pub current_color: Color,
    pub outline_color: Color,
    pub color_picker: Option<&'a mut ColorPickerPopover>,
    pub model_popover: Option<&'a mut crate::ui::model_popover::ModelPopover>,
    pub icons_cache: &'a HashMap<&'static str, Tree>,
    pub offset: (f32, f32),
    // annotations
    pub annotations_layer: &'a Pixmap,
    pub annotations_layer_empty: bool,
    pub pending: Option<&'a Annotation>,
    pub pending_pen_baked: usize,
    pub is_pending_selected: bool,
    /// index of dragged annotation in `annotations`
    pub dragged_index: Option<usize>,
    pub selected_annotation: Option<usize>,
    pub annotations: &'a [Annotation],
    pub blurs: &'a HashMap<u64, Pixmap>,
    /// Everything needed to lay out and draw text.
    pub text: TextContext<'a>,
    pub active_text_id: Option<u64>,
    // OCR tool: recognized lines + selection overlay
    pub ocr_view: Option<&'a crate::ocr::OcrView>,
    /// OCR tool: region being scanned (global) + spinner animation, while a
    /// recognition is working
    pub ocr_scan: Option<(Rect, f32)>,
    pub monitor_idx: usize,
    /// annotations stay inside it, local
    pub clip: Option<&'a Rect>,
    pub toasts: &'a crate::ui::toast::Toasts,
    /// logical size of the monitor; canvas / scale is off by a fraction,
    /// and the loupe would flip at another spot than its damage does
    pub size: (f32, f32),
    pub scale: f32,
    /// screen size of a document unit, `offset` is the document point in the top left corner
    /// the rects above are on screen, 1 on the overlay
    pub zoom: f32,
}

/// the highest scale among monitors the region touches
pub fn capture_scale(
    captures: &[crate::types::Capture],
    placements: &[crate::types::Placement],
    region: Rect,
) -> f32 {
    let max = placements
        .iter()
        .zip(captures)
        .filter(|(p, _)| {
            Rect::from_xywh(
                p.position.0 as f32,
                p.position.1 as f32,
                p.size.0 as f32,
                p.size.1 as f32,
            )
            .is_some_and(|r| crate::utils::rects_overlap(&r, &region))
        })
        .map(|(_, c)| c.scale)
        .fold(0.0_f32, f32::max);
    if max > 0.0 { max } else { 1.0 }
}

pub fn output_size(
    captures: &[crate::types::Capture],
    placements: &[crate::types::Placement],
    region: Rect,
) -> Option<(u32, u32)> {
    let rounded = region.round_out()?;
    let scale = capture_scale(captures, placements, region);
    let width = (rounded.width() as f32 * scale).round() as u32;
    let height = (rounded.height() as f32 * scale).round() as u32;
    (width > 0 && height > 0).then_some((width, height))
}

pub fn composite(
    captures: &[crate::types::Capture],
    placements: &[crate::types::Placement],
    region: Rect,
    scale: Option<f32>,
) -> Option<(Pixmap, (i32, i32), f32)> {
    let left = region.left().floor() as i32;
    let top = region.top().floor() as i32;
    let width = (region.right().ceil() as i32 - left).max(0) as u32;
    let height = (region.bottom().ceil() as i32 - top).max(0) as u32;
    if width == 0 || height == 0 {
        return None;
    }
    let area = Rect::from_xywh(left as f32, top as f32, width as f32, height as f32)?;

    let scale = scale.unwrap_or_else(|| capture_scale(captures, placements, area));

    let out_w = (width as f32 * scale).round() as u32;
    let out_h = (height as f32 * scale).round() as u32;
    let mut out = Pixmap::new(out_w, out_h)?;

    for (placement, capture) in placements.iter().zip(captures) {
        let src = &capture.pixmap;
        let sx = scale * placement.size.0 as f32 / src.width() as f32;
        let sy = scale * placement.size.1 as f32 / src.height() as f32;
        let tx = (placement.position.0 - left) as f32 * scale;
        let ty = (placement.position.1 - top) as f32 * scale;

        if sx == 1.0 && sy == 1.0 && tx.fract() == 0.0 && ty.fract() == 0.0 {
            out.draw_pixmap(
                tx as i32,
                ty as i32,
                src.as_ref(),
                &tiny_skia::PixmapPaint::default(),
                Transform::identity(),
                None,
            );
        } else {
            out.draw_pixmap(
                0,
                0,
                src.as_ref(),
                &tiny_skia::PixmapPaint {
                    quality: tiny_skia::FilterQuality::Bicubic,
                    ..tiny_skia::PixmapPaint::default()
                },
                Transform::from_row(sx, 0.0, 0.0, sy, tx, ty),
                None,
            );
        }
    }

    Some((out, (left, top), scale))
}

pub fn render_frame(req: &mut RenderRequest) {
    let s = req.scale;
    let zoom = req.zoom;
    if req.selection_dirty {
        update_dimming_delta(
            req.dimmed,
            req.prev_selection,
            req.selection,
            req.selection_edges,
            s,
            req.selection_hovered,
        );
    }
    let dirty_rect = req.dirty_rect;

    match (req.base, dirty_rect) {
        (None, Some(dirty)) => blit_rect(req.dimmed, req.canvas, dirty, s),
        (None, None) => req.canvas.data_mut().copy_from_slice(req.dimmed.data()),
        (Some(base), Some(dirty)) => {
            blit_rect(base, req.canvas, dirty, s);
            blend_rect(req.dimmed, req.canvas, dirty, s);
        }
        (Some(base), None) => {
            req.canvas.data_mut().copy_from_slice(base.data());
            req.canvas.draw_pixmap(
                0,
                0,
                req.dimmed.as_ref(),
                &tiny_skia::PixmapPaint::default(),
                Transform::identity(),
                None,
            );
        }
    }

    if !req.annotations_layer_empty {
        if let Some(dirty) = dirty_rect {
            blend_rect(req.annotations_layer, req.canvas, dirty, s);
        } else {
            req.canvas.draw_pixmap(
                0,
                0,
                req.annotations_layer.as_ref(),
                &tiny_skia::PixmapPaint::default(),
                Transform::identity(),
                None,
            );
        }
    }

    // Dynamic annotations: pending (in-progress drawing or dragging)
    if let Some(pending) = req.pending {
        let screen = (
            req.canvas.width() as f32 / s,
            req.canvas.height() as f32 / s,
        );
        let text = &mut req.text;
        let mut p = Painter::new(req.canvas)
            .with_scale(s)
            .with_zoom(zoom)
            .with_text(
                text.font_system,
                text.swash_cache,
                crate::theme::font::line_height(),
            )
            .with_origin(req.offset);
        if !req.is_pending_selected
            && let crate::types::AnnotationShape::Pen { points } = &pending.shape
        {
            annotations::draw_pen_active_tail(
                &mut p,
                points,
                req.pending_pen_baked,
                pending.color,
                pending.stroke_width,
            );
        } else if !req.is_pending_selected
            && let crate::types::AnnotationShape::Highlighter { points, flat_ends } = &pending.shape
        {
            annotations::draw_highlighter_live(
                &mut p,
                points,
                *flat_ends,
                pending.color,
                pending.stroke_width,
                dirty_rect,
            );
        } else {
            annotations::draw_annotation(
                &mut p,
                pending,
                false,
                text.editors,
                req.blurs,
                req.active_text_id,
            );
        }

        // blurs above the dragged annotation are opaque, so redrawing them
        // with whatever lies on them puts it back under
        if let Some(at) = req.dragged_index {
            let area = dirty_rect
                .copied()
                .or(Rect::from_xywh(0.0, 0.0, screen.0, screen.1));
            for (i, ann) in req.annotations.iter().enumerate().skip(at) {
                if let crate::types::AnnotationShape::Redact { start, end, .. } = &ann.shape
                    && let Some(rect) = shot_ui::paths::normalized_rect(*start, *end)
                    && let Some(local) = Rect::from_xywh(
                        (rect.x() - req.offset.0) * zoom,
                        (rect.y() - req.offset.1) * zoom,
                        rect.width() * zoom,
                        rect.height() * zoom,
                    )
                    && let Some(region) = area.and_then(|area| local.intersect(&area))
                {
                    rebuild_annotations_layer(
                        &mut p,
                        &req.annotations[i..],
                        text.editors,
                        req.blurs,
                        req.active_text_id,
                        Some(region),
                    );
                }
            }
        }
    }

    // with a clip the handles go under the border
    if let Some(clip) = req.clip {
        draw_handles(req);
        restore_outside(req.dimmed, req.canvas, clip, dirty_rect, s);
    }

    if let Some(sel) = req.selection {
        draw_selection_border(
            &mut Painter::new(req.canvas).with_scale(s),
            sel,
            req.selection_edges,
            req.selection_hovered,
        );
    }
    if let Some(label) = req.size_label.as_ref() {
        let mut p = Painter::new(req.canvas)
            .with_text(
                req.text.font_system,
                req.text.swash_cache,
                crate::theme::font::line_height(),
            )
            .with_scale(s);
        draw_clipped_to_dirty(&mut p, dirty_rect, &label.slot, |p| {
            crate::ui::size_label::draw(p, label, req.text.label_glyphs);
        });
    }
    if req.selection.is_none()
        && let Some(hint) = req.selection_hint
    {
        draw_selection_hint(
            &mut Painter::new(req.canvas).with_scale(s),
            hint,
            dirty_rect,
        );
    }

    if req.clip.is_none() {
        draw_handles(req);
    }

    // Clipped to the dirty rect: everything the overlay paints is translucent,
    // so anything drawn outside the area just restored from `dimmed` would
    // stack a second layer on top of last frame's.
    if let Some(view) = req.ocr_view {
        crate::ocr::draw::draw_ocr_overlay(req.canvas, view, req.offset, zoom, dirty_rect, s);
    }

    if let Some((region, phase)) = req.ocr_scan {
        crate::ocr::draw::draw_ocr_scan(
            req.canvas,
            region,
            phase,
            req.offset,
            zoom,
            req.icons_cache,
            dirty_rect,
            s,
        );
    }

    if req.band > 0 {
        fill_band(req.canvas, req.band, dirty_rect, s);
    }

    // the band reset covers the whole button, so its antialiased edge never stacks
    let close = req
        .close_button
        .filter(|(rect, _)| dirty_rect.is_none_or(|dirty| dirty.intersect(rect).is_some()));
    if let Some((rect, _)) = close {
        fill_band(req.canvas, req.band, Some(&rect), s);
    }
    let title = req
        .title
        .filter(|rect| dirty_rect.is_none_or(|dirty| dirty.intersect(rect).is_some()));
    if let Some(rect) = title {
        fill_band(req.canvas, req.band, Some(&rect), s);
    }

    let mut p = Painter::new(req.canvas)
        .with_scale(s)
        .with_icons(req.icons_cache)
        .with_text(
            req.text.font_system,
            req.text.swash_cache,
            crate::theme::font::line_height(),
        );

    if let Some((rect, hovered)) = close {
        crate::ui::window_controls::draw_close(&mut p, rect, hovered);
    }
    if let Some(rect) = title {
        crate::ui::window_controls::draw_title(&mut p, rect, crate::edit::TITLE);
    }

    if req.is_mag_monitor
        && let Some(mag) = req.magnifier
    {
        crate::ui::magnifier::draw_magnifier(
            &mut p,
            req.capture,
            mag.native,
            (mag.pos.0 as f32, mag.pos.1 as f32),
            req.size,
            req.mag_label,
        );
    }

    if let Some(tb) = req.toolbar.as_deref_mut()
        && tb.dirty
    {
        crate::ui::toolbar::draw_toolbar(&mut p, tb);
    }

    if let Some(settings) = req.settings_panel.as_deref_mut()
        && settings.dirty
    {
        crate::ui::settings_panel::draw_settings_panel(
            &mut p,
            settings,
            req.current_color,
            req.outline_color,
        );
    }
    if let Some(color_picker) = req.color_picker.as_deref_mut()
        && color_picker.dirty
    {
        crate::ui::color_popover::draw_color_popover(&mut p, color_picker);
    }
    if let Some(model_popover) = req.model_popover.as_deref_mut()
        && model_popover.dirty
    {
        crate::ui::model_popover::draw_model_popover(&mut p, model_popover);
    }

    if !req.toasts.items.is_empty() {
        crate::ui::toast::draw_toasts(&mut p, req.toasts, req.monitor_idx, dirty_rect);
    }
}

fn fill_band(canvas: &mut Pixmap, band: u32, dirty: Option<&Rect>, scale: f32) {
    let (w, h) = (canvas.width(), canvas.height());
    let whole = Rect::from_xywh(0.0, 0.0, w as f32 / scale, h as f32 / scale);
    let Some((x, y, rw, rh)) = dirty
        .copied()
        .or(whole)
        .and_then(|area| scale_rect(&area, scale))
        .and_then(|area| rect_bounds(&area, w, h))
    else {
        return;
    };
    let end = (y + rh).min(band);
    if end <= y {
        return;
    }
    let color = crate::theme::color::backdrop().color().to_color_u8();
    let px = [color.red(), color.green(), color.blue(), 255];
    let stride = (w * 4) as usize;
    let data = canvas.data_mut();
    for row in y..end {
        let off = row as usize * stride + x as usize * 4;
        for d in data[off..off + rw as usize * 4].as_chunks_mut::<4>().0 {
            d.copy_from_slice(&px);
        }
    }
}

fn draw_handles(req: &mut RenderRequest) {
    if let Some(pending) = req.pending
        && req.is_pending_selected
    {
        annotations::draw_annotation_handles_only(
            &mut Painter::new(req.canvas)
                .with_scale(req.scale)
                .with_zoom(req.zoom)
                .with_origin(req.offset),
            pending,
        );
    }

    // Dynamic selection chrome: handles for the currently selected annotation
    if let Some(idx) = req.selected_annotation
        && let Some(ann) = req.annotations.get(idx)
    {
        annotations::draw_annotation_handles_only(
            &mut Painter::new(req.canvas)
                .with_scale(req.scale)
                .with_zoom(req.zoom)
                .with_origin(req.offset),
            ann,
        );
    }
}

/// puts the base back everywhere around `clip` that this frame redraws
fn restore_outside(
    base: &Pixmap,
    canvas: &mut Pixmap,
    clip: &Rect,
    dirty: Option<&Rect>,
    scale: f32,
) {
    let whole = Rect::from_xywh(
        0.0,
        0.0,
        canvas.width() as f32 / scale,
        canvas.height() as f32 / scale,
    );
    let Some(area) = dirty.copied().or(whole) else {
        return;
    };
    const HAIR: f32 = 0.01;
    let (l, t, r, b) = (area.left(), area.top(), area.right(), area.bottom());
    let (cl, ct) = (
        (clip.left() - HAIR).clamp(l, r),
        (clip.top() - HAIR).clamp(t, b),
    );
    let (cr, cb) = (
        (clip.right() + HAIR).clamp(l, r),
        (clip.bottom() + HAIR).clamp(t, b),
    );
    let strips = [
        Rect::from_ltrb(l, t, r, ct),
        Rect::from_ltrb(l, cb, r, b),
        Rect::from_ltrb(l, ct, cl, cb),
        Rect::from_ltrb(cr, ct, r, cb),
    ];
    for strip in strips.iter().flatten() {
        blit_rect(base, canvas, strip, scale);
    }
}

// ***************************/
/// SELECTION + DIMMING  ////
// **************************/
//
// The dim layer is `base` layer but darkened everywhere except inside the selection
//
// The bright rectangle's corners are rounded to the *inner* edge of the
// selection border, so the border doesn't have a hard-edged hole.
// rounded corners are only visual, the screenshot result won't have such corners
//
/// Radius of the bright area
fn hole_radius() -> f32 {
    let sel = &crate::config::get().selection;
    sel.border_radius - sel.border_width / 2.0
}

fn dim_pixel() -> [u8; 4] {
    let crate::theme::Rgba(r, g, b, a) = crate::config::get().selection.dim;
    let px = tiny_skia::ColorU8::from_rgba(r, g, b, a).premultiply();
    [px.red(), px.green(), px.blue(), px.alpha()]
}

pub fn init_dimming(
    dimmed: &mut Pixmap,
    selection: Option<&Rect>,
    edges: Option<&SelectionEdges>,
    scale: f32,
    hovered: bool,
) {
    let px = dim_pixel();
    for d in dimmed.data_mut().as_chunks_mut::<4>().0 {
        d.copy_from_slice(&px);
    }

    if let Some(sel) = selection {
        cut_hole(dimmed, sel, edges, scale, hovered);
    }
}

fn cut_hole(
    dimmed: &mut Pixmap,
    sel: &Rect,
    edges: Option<&SelectionEdges>,
    scale: f32,
    hovered: bool,
) {
    fill_rect(dimmed, sel, [0; 4], scale);
    dim_hole_corners(dimmed, sel, edges, scale);
    if hovered && let Some(edges) = edges {
        tint_hole(dimmed, sel, edges, scale);
    }
}

fn draw_selection_border(
    p: &mut Painter,
    sel: &Rect,
    edges: Option<&SelectionEdges>,
    dashed: bool,
) {
    let cfg = &crate::config::get().selection;
    let stroke = Stroke {
        width: cfg.border_width,
        dash: dashed.then(selection_dash).flatten(),
        ..Stroke::default()
    };

    if let Some(edges) = edges {
        let half = stroke.width / 2.0;
        let outer = Rect::from_ltrb(
            sel.left() - half,
            sel.top() - half,
            sel.right() + half,
            sel.bottom() + half,
        )
        .unwrap_or(*sel);

        if let Some(path) = rounded_rect_path(
            &outer,
            cfg.border_radius,
            edges.top && edges.left,
            edges.top && edges.right,
            edges.bottom && edges.right,
            edges.bottom && edges.left,
        ) {
            p.stroke_path(&path, cfg.border.get(), &stroke);
        }
    }
}

fn draw_selection_hint(p: &mut Painter, sel: &Rect, dirty: Option<&Rect>) {
    let cfg = &crate::config::get().selection;
    let half = cfg.border_width / 2.0;
    let outer = Rect::from_ltrb(
        sel.left() - half,
        sel.top() - half,
        sel.right() + half,
        sel.bottom() + half,
    )
    .unwrap_or(*sel);
    if let Some(path) = rounded_rect_path(&outer, cfg.border_radius, true, true, true, true) {
        let stroke = Stroke {
            width: cfg.border_width,
            dash: selection_dash(),
            ..Stroke::default()
        };
        let border = cfg.border.get();
        let color = border.with_alpha(border.alpha() / 2);
        // the stroke reaches past `outer` by its width, and the fast path
        // in draw_clipped_to_dirty would paint it outside the dirty rect
        let bounds = crate::editor::dirty::expand_rect(&outer, cfg.border_width).unwrap_or(outer);
        draw_clipped_to_dirty(p, dirty, &bounds, |p| p.stroke_path(&path, color, &stroke));
    }
}

fn draw_clipped_to_dirty(
    p: &mut Painter,
    dirty: Option<&Rect>,
    bounds: &Rect,
    paint: impl FnOnce(&mut Painter),
) {
    let Some(dirty) = dirty else {
        paint(p);
        return;
    };
    let Some(intersection) = bounds.intersect(dirty) else {
        return;
    };
    if intersection == *bounds {
        paint(p);
        return;
    }
    let (cw, ch) = (p.canvas().width(), p.canvas().height());
    if let Some((x, y, w, h)) =
        scale_rect(&intersection, p.scale()).and_then(|r| rect_bounds(&r, cw, ch))
    {
        draw_to_pixel_rect(p, (x, y, w, h), paint);
    }
}

fn draw_to_pixel_rect(
    p: &mut Painter,
    (x, y, w, h): (u32, u32, u32, u32),
    paint: impl FnOnce(&mut Painter),
) {
    if let Some(mut tmp) = Pixmap::new(w, h) {
        let origin = (x as f32 / p.scale(), y as f32 / p.scale());
        {
            let mut sub = p.sub(&mut tmp).with_origin(origin);
            paint(&mut sub);
        }
        p.draw_pixmap(x as i32, y as i32, &tmp);
    }
}

/// Full-screen cpu blending of `hover_dim` costs 15 ms per frame, so it's cached
/// in `dimmed` and updated only when the zone or hover changes.
/// Overwriting the transparent hole gives the same result as blending, so only
/// the rounded corners use the AA path.
fn tint_hole(dimmed: &mut Pixmap, sel: &Rect, edges: &SelectionEdges, scale: f32) {
    let (width, height) = (dimmed.width(), dimmed.height());
    let Some((x, y, w, h)) = scale_rect(sel, scale).and_then(|r| rect_bounds(&r, width, height))
    else {
        return;
    };

    let radius = hole_radius()
        .max(0.0)
        .min(sel.width() / 2.0)
        .min(sel.height() / 2.0);
    let side = ((radius * scale).ceil() as u32).min(w).min(h);
    let left = x + side;
    let right = x + w - side;
    let top = y + side;
    let bottom = y + h - side;
    let hover_dim = crate::config::get().selection.hover_dim;
    let crate::theme::Rgba(r, g, b, a) = hover_dim;
    let px = tiny_skia::ColorU8::from_rgba(r, g, b, a).premultiply();
    let px = [px.red(), px.green(), px.blue(), px.alpha()];
    let stride = (width * 4) as usize;
    let data = dimmed.data_mut();
    for row in y..y + h {
        let rounded_left =
            (row < top && edges.top && edges.left) || (row >= bottom && edges.bottom && edges.left);
        let rounded_right = (row < top && edges.top && edges.right)
            || (row >= bottom && edges.bottom && edges.right);
        let start = if rounded_left { left.min(x + w) } else { x };
        let end = if rounded_right { right.max(x) } else { x + w };
        if end > start {
            let offset = row as usize * stride + start as usize * 4;
            for pixel in data[offset..offset + (end - start) as usize * 4]
                .as_chunks_mut::<4>()
                .0
            {
                pixel.copy_from_slice(&px);
            }
        }
    }

    if let Some(path) = rounded_rect_path(
        sel,
        radius,
        edges.top && edges.left,
        edges.top && edges.right,
        edges.bottom && edges.right,
        edges.bottom && edges.left,
    ) {
        let mut painter = Painter::new(dimmed).with_scale(scale);
        let corners = [
            (edges.top && edges.left, x, y),
            (edges.top && edges.right, x + w - side, y),
            (edges.bottom && edges.right, x + w - side, y + h - side),
            (edges.bottom && edges.left, x, y + h - side),
        ];
        for (rounded, corner_x, corner_y) in corners {
            if rounded && side > 0 {
                draw_to_pixel_rect(&mut painter, (corner_x, corner_y, side, side), |p| {
                    p.fill_path(&path, hover_dim)
                });
            }
        }
    }
}

fn selection_dash() -> Option<tiny_skia::StrokeDash> {
    tiny_skia::StrokeDash::new(vec![10.0, 6.0], 0.0)
}

/// Darken the four corners between the sharp rectangle and the rounded border.
/// Each corner is very small (at most `hole_radius()` square), so this is fast
/// and uses almost no performance.
///
/// A corner is only rounded if both sides are visible screen edges. If the
/// selection goes off the edge of the monitor, that corner stays flat.
fn dim_hole_corners(canvas: &mut Pixmap, sel: &Rect, edges: Option<&SelectionEdges>, scale: f32) {
    let Some(edges) = edges else { return };
    let radius = hole_radius().min(sel.width() / 2.0).min(sel.height() / 2.0);
    if radius <= 0.0 {
        return;
    }

    let dim = crate::config::get().selection.dim;
    let mut p = Painter::new(canvas).with_scale(scale);

    // corner point, then the direction the rectangle's interior lies in
    let corners = [
        (edges.top && edges.left, (sel.left(), sel.top()), (1.0, 1.0)),
        (
            edges.top && edges.right,
            (sel.right(), sel.top()),
            (-1.0, 1.0),
        ),
        (
            edges.bottom && edges.right,
            (sel.right(), sel.bottom()),
            (-1.0, -1.0),
        ),
        (
            edges.bottom && edges.left,
            (sel.left(), sel.bottom()),
            (1.0, -1.0),
        ),
    ];

    for (rounded, (cx, cy), (sx, sy)) in corners {
        if !rounded {
            continue;
        }
        let mut pb = PathBuilder::new();
        pb.move_to(cx, cy);
        pb.line_to(cx + sx * radius, cy);
        pb.cubic_to(
            cx + sx * radius * (1.0 - shot_ui::paths::KAPPA),
            cy,
            cx,
            cy + sy * radius * (1.0 - shot_ui::paths::KAPPA),
            cx,
            cy + sy * radius,
        );
        pb.close();
        if let Some(path) = pb.finish() {
            p.fill_path(&path, dim);
        }
    }
}

fn update_dimming_delta(
    dimmed: &mut Pixmap,
    prev: Option<&Rect>,
    next: Option<&Rect>,
    edges: Option<&SelectionEdges>,
    scale: f32,
    hovered: bool,
) {
    if let Some(old) = prev {
        fill_rect(dimmed, old, dim_pixel(), scale);
    }
    if let Some(cur) = next {
        cut_hole(dimmed, cur, edges, scale, hovered);
    }
}

fn fill_rect(pixmap: &mut Pixmap, rect: &Rect, px: [u8; 4], scale: f32) {
    let (w, h) = (pixmap.width(), pixmap.height());
    let Some((x, y, rw, rh)) = scale_rect(rect, scale).and_then(|r| rect_bounds(&r, w, h)) else {
        return;
    };

    let stride = (w * 4) as usize;
    let row_bytes = rw as usize * 4;
    let data = pixmap.data_mut();
    for row in 0..rh {
        let off = (y + row) as usize * stride + x as usize * 4;
        for d in data[off..off + row_bytes].as_chunks_mut::<4>().0 {
            d.copy_from_slice(&px);
        }
    }
}

fn blit_rect(src: &Pixmap, dst: &mut Pixmap, rect: &Rect, scale: f32) {
    let (w, h) = (dst.width(), dst.height());
    let Some((x, y, rw, rh)) = scale_rect(rect, scale).and_then(|r| rect_bounds(&r, w, h)) else {
        return;
    };

    let row_bytes = (rw * 4) as usize;
    let src_stride = (src.width() * 4) as usize;
    let dst_stride = (dst.width() * 4) as usize;

    let src_data = src.data();
    let dst_data = dst.data_mut();

    for row in 0..rh {
        let sy = (y + row) as usize;
        let sx = x as usize;
        let src_off = sy * src_stride + sx * 4;

        let dy = sy;
        let dx = sx;
        let dst_off = dy * dst_stride + dx * 4;

        dst_data[dst_off..dst_off + row_bytes]
            .copy_from_slice(&src_data[src_off..src_off + row_bytes]);
    }
}

fn blend_rect(src: &Pixmap, dst: &mut Pixmap, rect: &Rect, scale: f32) {
    let (w, h) = (dst.width(), dst.height());
    let Some((x, y, rw, rh)) = scale_rect(rect, scale).and_then(|r| rect_bounds(&r, w, h)) else {
        return;
    };
    let src_stride = (src.width() * 4) as usize;
    let dst_stride = (dst.width() * 4) as usize;
    let src_data = src.data();
    let dst_data = dst.data_mut();

    for row in 0..rh {
        let sy = (y + row) as usize;
        let sx = x as usize;
        let src_off = sy * src_stride + sx * 4;
        let dst_off = sy * dst_stride + sx * 4;

        for col in 0..rw as usize {
            let s = &src_data[src_off + col * 4..src_off + col * 4 + 4];
            let d = &mut dst_data[dst_off + col * 4..dst_off + col * 4 + 4];
            let sa = s[3] as u32;
            if sa == 0 {
                continue;
            }
            if sa == 255 {
                d.copy_from_slice(s);
                continue;
            }
            let inv = 255 - sa;
            d[0] = (s[0] as u32 + (d[0] as u32 * inv + 127) / 255).min(255) as u8;
            d[1] = (s[1] as u32 + (d[1] as u32 * inv + 127) / 255).min(255) as u8;
            d[2] = (s[2] as u32 + (d[2] as u32 * inv + 127) / 255).min(255) as u8;
            d[3] = (sa + (d[3] as u32 * inv + 127) / 255).min(255) as u8;
        }
    }
}

// since pixels are opaque, there is no need in blending
// and copying rows is much faster than draw_pixmap
pub fn paste(canvas: &mut Pixmap, pixmap: &Pixmap, x: i32, y: i32) {
    let (cw, ch) = (canvas.width() as i32, canvas.height() as i32);
    let (x0, x1) = (x.max(0), (x + pixmap.width() as i32).min(cw));
    if x1 <= x0 {
        return;
    }
    let len = (x1 - x0) as usize * 4;
    let src_len = pixmap.width() as usize * 4;
    let skip = (x0 - x) as usize * 4;
    for row in y.max(0)..(y + pixmap.height() as i32).min(ch) {
        let src = &pixmap.data()[(row - y) as usize * src_len + skip..][..len];
        let at = (row * cw + x0) as usize * 4;
        canvas.data_mut()[at..at + len].copy_from_slice(src);
    }
}

/// Clears a rectangle to transparent in the persistent layer without anti-aliasing
/// by writing zeroes directly to the slice.
fn clear_rect_transparent(layer: &mut Pixmap, rect: &Rect) {
    let (w, h) = (layer.width(), layer.height());
    let Some((x, y, rw, rh)) = rect_bounds(rect, w, h) else {
        return;
    };
    let stride = (layer.width() * 4) as usize;
    let row_bytes = rw as usize * 4;
    let data = layer.data_mut();

    for row in 0..rh {
        let off = (y + row) as usize * stride + x as usize * 4;
        data[off..off + row_bytes].fill(0);
    }
}

pub fn shift_pixels(canvas: &mut Pixmap, dx: i32, dy: i32) {
    let offset = (dy as isize * canvas.width() as isize + dx as isize) * 4;
    let data = canvas.data_mut();
    let skip = offset.unsigned_abs();
    if offset > 0 {
        data.copy_within(..data.len() - skip, skip);
    } else if offset < 0 {
        data.copy_within(skip.., 0);
    }
}

pub fn exposed_strips((w, h): (u32, u32), dx: i32, dy: i32) -> Vec<(u32, u32, u32, u32)> {
    let mut rects = Vec::new();
    match dy.signum() {
        1 => rects.push((0, 0, w, dy as u32)),
        -1 => rects.push((0, h - dy.unsigned_abs(), w, dy.unsigned_abs())),
        _ => {}
    }
    match dx.signum() {
        1 => rects.push((0, 0, dx as u32, h)),
        -1 => rects.push((w - dx.unsigned_abs(), 0, dx.unsigned_abs(), h)),
        _ => {}
    }
    rects
}

fn touches(ann: &Annotation, area: &Rect, offset: (f32, f32), zoom: f32) -> bool {
    let pad = ann.visual_pad();
    let l = (ann.bbox.left() - offset.0 - pad) * zoom;
    let t = (ann.bbox.top() - offset.1 - pad) * zoom;
    let r = (ann.bbox.right() - offset.0 + pad) * zoom;
    let b = (ann.bbox.bottom() - offset.1 + pad) * zoom;

    l < area.right() && r > area.left() && t < area.bottom() && b > area.top()
}

/// Rebuilds the annotations layer.
///
/// If `dirty_rect` is provided (in local layer coordinates), clears and
/// redraws ONLY annotations whose visual bbox intersects with this area.
///
/// `None` indicates a full rebuild (first frame, resize, safety fallback).
pub fn rebuild_annotations_layer(
    p: &mut Painter,
    annotations: &[Annotation],
    text_editors: &mut HashMap<u64, Editor<'static>>,
    blurs: &HashMap<u64, Pixmap>,
    active_text_id: Option<u64>,
    dirty_rect: Option<Rect>,
) {
    let offset = p.origin();
    let s = p.scale();
    let (ui, zoom) = (p.ui_scale(), p.zoom());
    let (lw, lh) = (
        p.canvas().width() as f32 / ui,
        p.canvas().height() as f32 / ui,
    );

    let Some(base_rect) = dirty_rect.or_else(|| Rect::from_xywh(0.0, 0.0, lw, lh)) else {
        return;
    };
    let Some(px_rect) = scale_rect(&base_rect, ui) else {
        return;
    };

    if dirty_rect.is_none() {
        clear_rect_transparent(p.canvas(), &px_rect);
        for ann in annotations {
            // text is always drawn: its bbox comes from the text layout code, not from update_bbox
            if matches!(ann.shape, crate::types::AnnotationShape::Text { .. })
                || touches(ann, &base_rect, offset, zoom)
            {
                draw_annotation(p, ann, false, text_editors, blurs, active_text_id);
            }
        }
        return;
    }

    clear_rect_transparent(p.canvas(), &px_rect);

    // Determine the integer bounds of the dirty rect within the layer.
    let lw = p.canvas().width();
    let lh = p.canvas().height();
    let x0 = (px_rect.left().floor() as i32).clamp(0, lw as i32) as u32;
    let y0 = (px_rect.top().floor() as i32).clamp(0, lh as i32) as u32;
    let x1 = (px_rect.right().ceil() as i32).clamp(0, lw as i32) as u32;
    let y1 = (px_rect.bottom().ceil() as i32).clamp(0, lh as i32) as u32;
    let tw = x1.saturating_sub(x0);
    let th = y1.saturating_sub(y0);

    // Allocate a clean temporary pixmap the size of the dirty rect.
    // Annotations are drawn into it with an offset that maps global
    // coordinates into temp-pixmap-local space, keeping shadow blending
    // identical to a full-rebuild (always transparent background).
    let Some(mut tmp) = Pixmap::new(tw, th) else {
        return;
    };
    let tmp_offset = (offset.0 + x0 as f32 / s, offset.1 + y0 as f32 / s);
    let mut tmp_painter = p.sub(&mut tmp).with_origin(tmp_offset);

    for ann in annotations {
        if touches(ann, &base_rect, offset, zoom) {
            draw_annotation(
                &mut tmp_painter,
                ann,
                false,
                text_editors,
                blurs,
                active_text_id,
            );
        }
    }

    // Composite the temp pixmap back into the real layer at the correct position.
    paste(p.canvas(), &tmp, x0 as i32, y0 as i32);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::AnnotationShape;

    const UI: f32 = 1.25;
    const ZOOM: f32 = 2.5;
    const ORIGIN: (f32, f32) = (13.3, 7.7);

    fn ann(id: u64, shape: AnnotationShape, stroke_width: f32) -> Annotation {
        let color = Color::from_rgba8(230, 60, 60, 255);
        let mut ann = Annotation {
            id,
            shape,
            color,
            shadow_color: shadow_color_for(color),
            stroke_width,
            bbox: Rect::from_xywh(0.0, 0.0, 1.0, 1.0).unwrap(),
        };
        ann.update_bbox();
        ann
    }

    fn zoomed(canvas: &mut Pixmap) -> Painter<'_> {
        Painter::new(canvas)
            .with_scale(UI)
            .with_zoom(ZOOM)
            .with_origin(ORIGIN)
    }

    fn off_pixels(a: &Pixmap, b: &Pixmap) -> usize {
        a.data()
            .iter()
            .zip(b.data())
            .filter(|(a, b)| a.abs_diff(**b) > 1)
            .count()
    }

    fn ink(p: &Pixmap) -> u64 {
        p.pixels().iter().map(|p| p.alpha() as u64).sum()
    }

    fn bounds(p: &Pixmap) -> Option<(u32, u32, u32, u32)> {
        let w = p.width();
        let painted = p.pixels().iter().enumerate().filter(|(_, p)| p.alpha() > 0);
        painted.fold(None, |b, (i, _)| {
            let (x, y) = (i as u32 % w, i as u32 / w);
            let (l, t, r, bt) = b.unwrap_or((x, y, x, y));
            Some((l.min(x), t.min(y), r.max(x), bt.max(y)))
        })
    }

    #[test]
    fn output_size_matches_composite_for_fractional_scales() {
        let selection = Rect::from_ltrb(0.3, 1.4, 20.7, 11.1).unwrap();
        let area = selection.round_out().unwrap();
        let region = Rect::from_xywh(
            area.x() as f32,
            area.y() as f32,
            area.width() as f32,
            area.height() as f32,
        )
        .unwrap();
        for scale in [1.25, 1.5] {
            let captures = vec![crate::types::Capture {
                pixmap: Pixmap::new(100, 100).unwrap(),
                scale,
            }];
            let placements = vec![crate::types::Placement {
                position: (0, 0),
                size: (100, 100),
                scale,
            }];
            let expected = composite(&captures, &placements, region, None).unwrap().0;
            assert_eq!(
                output_size(&captures, &placements, selection),
                Some((expected.width(), expected.height()))
            );
        }
    }

    #[test]
    fn partial_layer_rebuild_matches_a_full_one_when_zoomed() {
        let scene = |dx: f32| {
            vec![
                ann(
                    1,
                    AnnotationShape::Arrow {
                        start: (75.0 + dx, 30.0),
                        end: (105.0 + dx, 55.0),
                    },
                    4.0,
                ),
                ann(
                    2,
                    AnnotationShape::Rectangle {
                        start: (95.0, 20.0),
                        end: (135.0, 70.0),
                        filled: false,
                    },
                    3.0,
                ),
                ann(
                    3,
                    AnnotationShape::Pen {
                        points: (0..30)
                            .map(|i| (20.0 + i as f32 * 4.0, 85.0 + (i as f32 * 0.7).sin() * 6.0))
                            .collect(),
                    },
                    5.0,
                ),
            ]
        };
        let rebuild = |canvas: &mut Pixmap, anns: &[Annotation], dirty: Option<Rect>| {
            rebuild_annotations_layer(
                &mut zoomed(canvas),
                anns,
                &mut HashMap::new(),
                &HashMap::new(),
                None,
                dirty,
            );
        };
        let (before, after) = (scene(0.0), scene(12.0));

        let mut full = Pixmap::new(480, 320).unwrap();
        rebuild(&mut full, &after, None);

        let mut partial = Pixmap::new(480, 320).unwrap();
        rebuild(&mut partial, &before, None);
        let (old, new, pad) = (before[0].bbox, after[0].bbox, before[0].visual_pad());
        let screen = |doc: f32, origin: f32| (doc - origin) * ZOOM;
        let dirty = Rect::from_ltrb(
            screen(old.left().min(new.left()) - pad, ORIGIN.0),
            screen(old.top().min(new.top()) - pad, ORIGIN.1),
            screen(old.right().max(new.right()) + pad, ORIGIN.0),
            screen(old.bottom().max(new.bottom()) + pad, ORIGIN.1),
        );
        rebuild(&mut partial, &after, dirty);

        assert_eq!(off_pixels(&full, &partial), 0);
    }

    #[test]
    fn handles_keep_their_size_on_screen_when_zoomed() {
        let mut ann = ann(
            1,
            AnnotationShape::Rectangle {
                start: (40.0, 30.0),
                end: (90.0, 70.0),
                filled: false,
            },
            3.0,
        );
        ann.bbox = Rect::from_ltrb(40.0, 30.0, 90.0, 70.0).unwrap();
        let mut at_zoom = Pixmap::new(300, 220).unwrap();
        annotations::draw_annotation_handles_only(&mut zoomed(&mut at_zoom), &ann);

        let screen = |x: f32, y: f32| ((x - ORIGIN.0) * ZOOM, (y - ORIGIN.1) * ZOOM);
        let ((l, t), (r, b)) = (screen(40.0, 30.0), screen(90.0, 70.0));
        ann.bbox = Rect::from_ltrb(l, t, r, b).unwrap();
        let mut plain = Pixmap::new(300, 220).unwrap();
        annotations::draw_annotation_handles_only(
            &mut Painter::new(&mut plain).with_scale(UI),
            &ann,
        );

        assert!((ink(&at_zoom) as f32 / ink(&plain) as f32 - 1.0).abs() < 0.01);
        let (a, b) = (bounds(&at_zoom).unwrap(), bounds(&plain).unwrap());
        let near = |a: u32, b: u32| a.abs_diff(b) <= 1;
        assert!(near(a.0, b.0) && near(a.1, b.1) && near(a.2, b.2) && near(a.3, b.3));
    }

    #[test]
    fn live_highlighter_stays_inside_its_damage_when_zoomed() {
        let points: Vec<_> = (0..20).map(|i| (10.0 + i as f32 * 2.0, 15.0)).collect();
        let draw = |canvas: &mut Pixmap, dirty: Option<&Rect>| {
            annotations::draw_highlighter_live(
                &mut zoomed(canvas),
                &points,
                [false, false],
                Color::from_rgba8(250, 210, 40, 255),
                8.0,
                dirty,
            );
        };
        let mut full = Pixmap::new(300, 200).unwrap();
        draw(&mut full, None);

        let dirty = Rect::from_xywh(20.0, 10.0, 40.0, 30.0).unwrap();
        let mut part = Pixmap::new(300, 200).unwrap();
        draw(&mut part, Some(&dirty));

        let (x, y, w, h) = rect_bounds(&scale_rect(&dirty, UI).unwrap(), 300, 200).unwrap();
        let inside = |i: usize| {
            let (px, py) = ((i % 300) as u32, (i / 300) as u32);
            px >= x && px < x + w && py >= y && py < y + h
        };
        let mut painted = 0;
        for (i, (p, f)) in part.pixels().iter().zip(full.pixels()).enumerate() {
            if inside(i) {
                assert_eq!(p, f, "pixel {i}");
                painted += (p.alpha() > 0) as usize;
            } else {
                assert_eq!(p.alpha(), 0, "pixel {i} is outside the damage");
            }
        }
        assert!(painted > 0);
    }

    #[test]
    fn full_rebuild_skips_only_what_is_off_the_layer() {
        let scene = |at: &dyn Fn(f32, f32) -> (f32, f32)| {
            vec![
                ann(
                    1,
                    AnnotationShape::Rectangle {
                        start: at(60.0, 30.0),
                        end: at(110.0, 70.0),
                        filled: false,
                    },
                    3.0,
                ),
                ann(
                    2,
                    AnnotationShape::Pen {
                        points: (0..10).map(|i| at(11.0, 30.0 + i as f32 * 6.0)).collect(),
                    },
                    20.0,
                ),
                ann(
                    3,
                    AnnotationShape::Rectangle {
                        start: at(40.0, 150.0),
                        end: at(100.0, 180.0),
                        filled: true,
                    },
                    3.0,
                ),
                ann(
                    4,
                    AnnotationShape::Arrow {
                        start: at(-300.0, -300.0),
                        end: at(-250.0, -260.0),
                    },
                    4.0,
                ),
            ]
        };
        let check = |anns: Vec<Annotation>, painter: &dyn Fn(&mut Pixmap) -> Painter<'_>| {
            let mut reference = Pixmap::new(480, 320).unwrap();
            for ann in &anns {
                draw_annotation(
                    &mut painter(&mut reference),
                    ann,
                    false,
                    &mut HashMap::new(),
                    &HashMap::new(),
                    None,
                );
            }
            let mut full = Pixmap::new(480, 320).unwrap();
            rebuild_annotations_layer(
                &mut painter(&mut full),
                &anns,
                &mut HashMap::new(),
                &HashMap::new(),
                None,
                None,
            );
            assert!(ink(&reference) > 0);
            assert!(reference.data() == full.data());

            let mut without_edge = Pixmap::new(480, 320).unwrap();
            for ann in anns.iter().filter(|ann| ann.id != 2) {
                draw_annotation(
                    &mut painter(&mut without_edge),
                    ann,
                    false,
                    &mut HashMap::new(),
                    &HashMap::new(),
                    None,
                );
            }
            assert!(ink(&reference) > ink(&without_edge));
        };

        check(scene(&|x, y| (x, y)), &|canvas| zoomed(canvas));
        let screen = |x: f32, y: f32| ((x - ORIGIN.0) * ZOOM, (y - ORIGIN.1) * ZOOM);
        check(scene(&screen), &|canvas| Painter::new(canvas));
    }

    #[test]
    fn shifting_the_layer_matches_a_full_rebuild() {
        let anns = vec![
            ann(
                1,
                AnnotationShape::Arrow {
                    start: (75.0, 30.0),
                    end: (105.0, 55.0),
                },
                4.0,
            ),
            ann(
                2,
                AnnotationShape::Rectangle {
                    start: (95.0, 20.0),
                    end: (135.0, 70.0),
                    filled: false,
                },
                3.0,
            ),
            ann(
                3,
                AnnotationShape::Pen {
                    points: (0..30)
                        .map(|i| (20.0 + i as f32 * 4.0, 85.0 + (i as f32 * 0.7).sin() * 6.0))
                        .collect(),
                },
                5.0,
            ),
        ];
        let rebuild = |canvas: &mut Pixmap, origin: (f32, f32), dirty: Option<Rect>| {
            rebuild_annotations_layer(
                &mut Painter::new(canvas)
                    .with_scale(UI)
                    .with_zoom(ZOOM)
                    .with_origin(origin),
                &anns,
                &mut HashMap::new(),
                &HashMap::new(),
                None,
                dirty,
            );
        };

        let (w, h) = (480, 320);
        let mut origin = (13.25, 7.75);
        let mut layer = Pixmap::new(w, h).unwrap();
        rebuild(&mut layer, origin, None);
        for (dx, dy) in [(-7, -5), (3, 11), (-40, 0), (0, -30)] {
            origin = (
                origin.0 - dx as f32 / (UI * ZOOM),
                origin.1 - dy as f32 / (UI * ZOOM),
            );
            shift_pixels(&mut layer, dx, dy);
            for (x, y, sw, sh) in exposed_strips((w, h), dx, dy) {
                let strip =
                    Rect::from_xywh(x as f32 / UI, y as f32 / UI, sw as f32 / UI, sh as f32 / UI);
                rebuild(&mut layer, origin, strip);
            }
            let mut full = Pixmap::new(w, h).unwrap();
            rebuild(&mut full, origin, None);
            let off = layer
                .pixels()
                .iter()
                .zip(full.pixels())
                .filter(|(a, b)| {
                    [a.red(), a.green(), a.blue(), a.alpha()]
                        .iter()
                        .zip([b.red(), b.green(), b.blue(), b.alpha()])
                        .any(|(a, b)| a.abs_diff(b) > 1)
                })
                .count();
            assert!(off <= 30, "step {dx}, {dy}: {off} pixels");
            assert!(ink(&layer) > 0);
        }
    }
}
