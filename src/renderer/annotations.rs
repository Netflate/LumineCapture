use crate::tools::text::render_text_annotation;
use crate::types::annotations::{Annotation, AnnotationShape, arrow_head};
use shot_ui::Painter;
use shot_ui::paths::{KAPPA, luminance, normalized_rect, oval_path, rect_bounds, scale_rect};
use shot_ui::text::shape_single_line;

use cosmic_text::Editor;
use std::collections::HashMap;
use tiny_skia::{
    Color, FillRule, LineCap, LineJoin, Mask, Paint, PathBuilder, Pixmap, Rect, Stroke, Transform,
};

/// Scales the shadow's own fixed alpha by the annotation color's alpha,
/// so a half-transparent stroke doesn't end up with a full-opacity shadow
/// sitting underneath it.
fn shadow_alpha_for(color: Color) -> u8 {
    (crate::config::get().annotations.shadow.color.alpha() as f32 * color.alpha()) as u8
}

pub fn shadow_color_for(color: Color) -> Color {
    let shadow = crate::config::get().annotations.shadow.color;
    shadow.with_alpha(shadow_alpha_for(color)).color()
}

/// Builds the "real" transform plus the same transform shifted by
/// `annotations.shadow.offset`, from the painter's viewport. Keeps every shape's
/// shadow offset in sync without repeating the translate math.
fn transforms_for(p: &Painter) -> (Transform, Transform) {
    let [dx, dy] = crate::config::get().annotations.shadow.offset;
    (p.transform(), p.transform_shifted(dx, dy))
}

// Only matters for the offset-shadow path (stroke_with_shadow), not halo
// (draw_text_box / draw_annotation_handles, which don't use shadow.offset
// at all — their layers spread evenly on every side by design).
//
// Keep (shadow.layers * shadow.spread) / 2.0 <= shadow.offset[1] if you
// tune these: that's what keeps the widest, faintest layer's natural top
// overhang from poking above the shape. Currently 4 * 1.5 / 2 = 3.0,
// exactly matching shadow.offset[1] = 3.0 — zero headroom, so don't shrink
// the offset or grow the spread without adjusting the other side too.

pub fn visual_pad(stroke_width: f32) -> f32 {
    let shadow = &crate::config::get().annotations.shadow;
    let spread = (shadow.layers as f32 * shadow.spread).max(shadow.pen_halo);
    let max_stroke_extent = (stroke_width + spread) / 2.0;
    max_stroke_extent + shadow.offset[0].abs().max(shadow.offset[1].abs()) + 2.0
}
pub fn selection_chrome_pad() -> f32 {
    let cfg = crate::config::get();
    let shadow = &cfg.annotations.shadow;
    let max_stroke_extent =
        (cfg.annotations.handles.width + shadow.layers as f32 * shadow.spread) / 2.0;
    cfg.input.handle_hit_width / 2.0 + max_stroke_extent + 2.0
}

fn stroke_segment_with_shadow(
    p: &mut Painter,
    path: &tiny_skia::Path,
    paint: &Paint,
    stroke: &Stroke,
    base_shadow_color: Color,
    transform: Transform,
    shadow_transform: Transform,
    spread: f32,
) {
    let shadow = &crate::config::get().annotations.shadow;
    for i in (1..=shadow.layers).rev() {
        let mut layer_stroke = stroke.clone();

        let extra_width = i as f32 * spread;
        layer_stroke.width = stroke.width + extra_width;

        let alpha_factor = 1.0 / (1.0 + (i as f32 * shadow.falloff));
        let current_alpha = (base_shadow_color.alpha() * alpha_factor).clamp(0.0, 1.0);

        if let Some(layer_color) = Color::from_rgba(
            base_shadow_color.red(),
            base_shadow_color.green(),
            base_shadow_color.blue(),
            current_alpha,
        ) {
            let mut layer_paint = Paint::default();
            layer_paint.set_color(layer_color);
            layer_paint.anti_alias = true;

            p.canvas()
                .stroke_path(path, &layer_paint, &layer_stroke, shadow_transform, None);
        }
    }

    p.canvas().stroke_path(path, paint, stroke, transform, None);
}

pub fn draw_annotation(
    p: &mut Painter,
    ann: &Annotation,
    selected: bool,
    text_editors: &mut HashMap<u64, Editor<'static>>,
    blurs: &HashMap<u64, Pixmap>,
    active_text_id: Option<u64>,
) {
    match &ann.shape {
        AnnotationShape::Arrow { start, end } => {
            draw_arrow(
                p,
                *start,
                *end,
                ann.color,
                ann.stroke_width,
                ann.shadow_color,
            );
        }
        AnnotationShape::Rectangle { start, end, filled } => {
            if let Some(rect) = normalized_rect(*start, *end) {
                if *filled {
                    fill_rect(p, &rect, ann.color, ann.stroke_width, ann.shadow_color);
                } else {
                    draw_rect(p, &rect, ann.color, ann.stroke_width, ann.shadow_color);
                }
            }
        }
        AnnotationShape::Circle { start, end, filled } => {
            if let Some(rect) = normalized_rect(*start, *end) {
                if *filled {
                    fill_circle(p, &rect, ann.color, ann.stroke_width, ann.shadow_color);
                } else {
                    draw_circle(p, &rect, ann.color, ann.stroke_width, ann.shadow_color);
                }
            }
        }
        AnnotationShape::Line { start, end } => {
            draw_line(
                p,
                *start,
                *end,
                ann.color,
                ann.stroke_width,
                ann.shadow_color,
            );
        }
        AnnotationShape::Pen { points } => {
            draw_pen(p, points, ann.color, ann.stroke_width, ann.shadow_color);
        }
        AnnotationShape::Redact {
            start,
            end,
            strength,
            pixelate,
        } => {
            if let Some(rect) = normalized_rect(*start, *end) {
                let style = super::blur::Style {
                    size: *strength,
                    pixelate: *pixelate,
                };
                let scale = p.scale();
                let origin = p.origin();
                super::blur::draw(p.canvas(), rect, style, blurs.get(&ann.id), origin, scale);
            }
        }
        AnnotationShape::Highlighter { points, flat_ends } => {
            draw_highlighter(p, points, *flat_ends, ann.color, ann.stroke_width);
        }
        AnnotationShape::Text { .. } => {
            let is_editing = active_text_id == Some(ann.id);
            let (scale, ui_scale) = (p.scale(), p.ui_scale());
            let origin = p.origin();
            let (canvas, fonts) = p.split();
            if let Some((system, cache)) = fonts {
                let editor = crate::tools::text::ensure_text_editor(ann, text_editors, system);
                let mut pixmap_mut = canvas.as_mut();
                render_text_annotation(
                    ann,
                    editor,
                    system,
                    cache,
                    &mut pixmap_mut,
                    origin,
                    scale,
                    ui_scale,
                    is_editing,
                );
            }
        }
        AnnotationShape::NumeratedArrow { start, end, number } => {
            draw_numerated_arrow(
                p,
                *start,
                *end,
                *number,
                ann.color,
                ann.stroke_width,
                ann.shadow_color,
            );
        }
    }
    if selected {
        draw_annotation_handles_only(p, ann);
    }
}

pub fn draw_annotation_handles_only(p: &mut Painter, ann: &Annotation) {
    if matches!(ann.shape, AnnotationShape::Text { .. }) {
        draw_text_box(p, &ann.bbox);
    } else {
        draw_annotation_handles(p, &ann.bbox);
    }
}

fn draw_text_box(p: &mut Painter, bbox: &Rect) {
    let cfg = crate::config::get();
    let handles = &cfg.annotations.handles;
    let mut paint = Paint::default();
    paint.set_color(handles.color.get().color());
    paint.anti_alias = true;
    let mut stroke = Stroke::default();
    stroke.width = p.ui(handles.width);
    stroke.line_cap = tiny_skia::LineCap::Round;
    stroke.line_join = tiny_skia::LineJoin::Round;

    let base_shadow_color = cfg.annotations.shadow.color.color();

    // Selection chrome, not the annotation itself — halo (no offset) reads
    // better than a drop shadow on a rounded-rect outline.
    let transform = p.transform();
    let shadow_transform = transform;
    let pad = p.ui(cfg.input.handle_hit_width / 2.0);
    let (l, t, ri, b) = (
        bbox.left() - pad,
        bbox.top() - pad,
        bbox.right() + pad,
        bbox.bottom() + pad,
    );

    let (w, h) = (ri - l, b - t);
    let min_length = p.ui(handles.min_length);
    let corner_w = (w * handles.corner_length).clamp(min_length.min(w * 0.5), w * 0.5);
    let corner_h = (h * handles.corner_length).clamp(min_length.min(h * 0.5), h * 0.5);
    let r = p.ui(handles.radius).min(corner_w * 0.5).min(corner_h * 0.5);
    let k = 1.0 - KAPPA;

    let mut pb = PathBuilder::new();

    pb.move_to(l, t + corner_h);
    pb.line_to(l, t + r);
    pb.cubic_to(l, t + r * k, l + r * k, t, l + r, t);
    pb.line_to(l + corner_w, t);
    pb.move_to(ri - corner_w, t);
    pb.line_to(ri - r, t);
    pb.cubic_to(ri - r * k, t, ri, t + r * k, ri, t + r);
    pb.line_to(ri, t + corner_h);
    pb.move_to(ri, b - corner_h);
    pb.line_to(ri, b - r);
    pb.cubic_to(ri, b - r * k, ri - r * k, b, ri - r, b);
    pb.line_to(ri - corner_w, b);
    pb.move_to(l + corner_w, b);
    pb.line_to(l + r, b);
    pb.cubic_to(l + r * k, b, l, b - r * k, l, b - r);
    pb.line_to(l, b - corner_h);

    if let Some(path) = pb.finish() {
        stroke_segment_with_shadow(
            p,
            &path,
            &paint,
            &stroke,
            base_shadow_color,
            transform,
            shadow_transform,
            p.ui(cfg.annotations.shadow.spread),
        );
    }
}

fn draw_arrow(
    p: &mut Painter,
    start: (f32, f32),
    end: (f32, f32),
    color: Color,
    stroke_width: f32,
    shadow_color: Color,
) {
    let dx = end.0 - start.0;
    let dy = end.1 - start.1;
    let len = (dx * dx + dy * dy).sqrt();
    if len < 1.0 {
        return;
    }

    let ux = dx / len;
    let uy = dy / len;

    let (head_len, head_width) = arrow_head(stroke_width, len);

    let px = -uy;
    let py = ux;

    let tip = end;
    let base1 = (
        end.0 - ux * head_len + px * head_width,
        end.1 - uy * head_len + py * head_width,
    );
    let base2 = (
        end.0 - ux * head_len - px * head_width,
        end.1 - uy * head_len - py * head_width,
    );

    let mut pb = PathBuilder::new();

    pb.move_to(start.0, start.1);
    pb.line_to(tip.0, tip.1);

    pb.move_to(base1.0, base1.1);
    pb.line_to(tip.0, tip.1);
    pb.line_to(base2.0, base2.1);

    if let Some(path) = pb.finish() {
        stroke_with_shadow(
            p,
            &path,
            color,
            stroke_width,
            LineCap::Round,
            LineJoin::Round,
            shadow_color,
        );
    }
}

fn draw_rect(p: &mut Painter, rect: &Rect, color: Color, stroke_width: f32, shadow_color: Color) {
    let path = PathBuilder::from_rect(*rect);
    stroke_with_shadow(
        p,
        &path,
        color,
        stroke_width,
        LineCap::Butt,
        LineJoin::Miter,
        shadow_color,
    );
}

fn draw_circle(p: &mut Painter, rect: &Rect, color: Color, stroke_width: f32, shadow_color: Color) {
    let cx = (rect.left() + rect.right()) / 2.0;
    let cy = (rect.top() + rect.bottom()) / 2.0;
    let rx = rect.width() / 2.0;
    let ry = rect.height() / 2.0;

    if let Some(path) = oval_path(cx, cy, rx, ry) {
        stroke_with_shadow(
            p,
            &path,
            color,
            stroke_width,
            LineCap::Butt,
            LineJoin::Round,
            shadow_color,
        );
    }
}

fn fill_rect(p: &mut Painter, rect: &Rect, color: Color, stroke_width: f32, shadow_color: Color) {
    let half = stroke_width / 2.0;
    let Some(outer) = Rect::from_ltrb(
        rect.left() - half,
        rect.top() - half,
        rect.right() + half,
        rect.bottom() + half,
    ) else {
        return;
    };
    fill_with_shadow(p, &PathBuilder::from_rect(outer), color, shadow_color);
}

fn fill_circle(p: &mut Painter, rect: &Rect, color: Color, stroke_width: f32, shadow_color: Color) {
    let cx = (rect.left() + rect.right()) / 2.0;
    let cy = (rect.top() + rect.bottom()) / 2.0;
    let rx = rect.width() / 2.0 + stroke_width / 2.0;
    let ry = rect.height() / 2.0 + stroke_width / 2.0;

    if let Some(path) = oval_path(cx, cy, rx, ry) {
        fill_with_shadow(p, &path, color, shadow_color);
    }
}

fn fill_with_shadow(p: &mut Painter, path: &tiny_skia::Path, color: Color, shadow_color: Color) {
    let (transform, shadow_transform) = transforms_for(p);

    let mut shadow_paint = Paint::default();
    shadow_paint.set_color(shadow_color);
    shadow_paint.anti_alias = true;
    p.canvas().fill_path(
        path,
        &shadow_paint,
        FillRule::Winding,
        shadow_transform,
        None,
    );

    let mut paint = Paint::default();
    paint.set_color(color);
    paint.anti_alias = true;
    p.canvas()
        .fill_path(path, &paint, FillRule::Winding, transform, None);
}

fn draw_line(
    p: &mut Painter,
    start: (f32, f32),
    end: (f32, f32),
    color: Color,
    stroke_width: f32,
    shadow_color: Color,
) {
    let mut pb = PathBuilder::new();
    pb.move_to(start.0, start.1);
    pb.line_to(end.0, end.1);

    if let Some(path) = pb.finish() {
        stroke_with_shadow(
            p,
            &path,
            color,
            stroke_width,
            LineCap::Round,
            LineJoin::Round,
            shadow_color,
        );
    }
}

fn freehand_path(
    points: &[(f32, f32)],
    skip: usize,
    clip: Option<Rect>,
) -> Option<tiny_skia::Path> {
    let mid = |a: (f32, f32), b: (f32, f32)| ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0);
    let mut pb = PathBuilder::new();

    match points {
        [] => return None,
        [p] => {
            pb.move_to(p.0, p.1);
            pb.line_to(p.0, p.1);
        }
        [a, b] => {
            pb.move_to(a.0, a.1);
            pb.line_to(b.0, b.1);
        }
        _ => {
            let n = points.len();
            let mut open = false;
            for i in 1 + skip..n {
                let start = if i == 1 {
                    points[0]
                } else {
                    mid(points[i - 1], points[i])
                };
                let (ctrl, end) = if i < n - 1 {
                    (Some(points[i]), mid(points[i], points[i + 1]))
                } else {
                    (None, points[i])
                };

                let visible = clip.is_none_or(|c| {
                    let c_pt = ctrl.unwrap_or(start);
                    start.0.min(end.0).min(c_pt.0) <= c.right()
                        && start.0.max(end.0).max(c_pt.0) >= c.left()
                        && start.1.min(end.1).min(c_pt.1) <= c.bottom()
                        && start.1.max(end.1).max(c_pt.1) >= c.top()
                });
                if !visible {
                    open = false;
                    continue;
                }

                if !open {
                    pb.move_to(start.0, start.1);
                    open = true;
                }
                match ctrl {
                    Some(c) => pb.quad_to(c.0, c.1, end.0, end.1),
                    None => pb.line_to(end.0, end.1),
                }
            }
        }
    }

    pb.finish()
}

fn draw_pen(
    p: &mut Painter,
    points: &[(f32, f32)],
    color: Color,
    stroke_width: f32,
    shadow_color: Color,
) {
    let Some(path) = freehand_path(points, 0, None) else {
        return;
    };

    let transform = p.transform();
    // 1. drawing a halo around the full path
    let mut halo_paint = Paint::default();
    halo_paint.set_color(shadow_color);
    halo_paint.anti_alias = true;
    let mut halo_stroke = Stroke::default();
    halo_stroke.width = stroke_width + crate::config::get().annotations.shadow.pen_halo;
    halo_stroke.line_cap = LineCap::Round;
    halo_stroke.line_join = LineJoin::Round;

    // 2. normal stroke paint
    let mut paint = Paint::default();
    paint.set_color(color);
    paint.anti_alias = true;
    let mut stroke = Stroke::default();
    stroke.width = stroke_width;
    stroke.line_cap = LineCap::Round;
    stroke.line_join = LineJoin::Round;

    // draw halo first
    p.canvas()
        .stroke_path(&path, &halo_paint, &halo_stroke, transform, None);
    // then normal stroke
    p.canvas()
        .stroke_path(&path, &paint, &stroke, transform, None);
}

fn highlighter_color(mut color: Color) -> Color {
    color.apply_opacity(crate::config::get().tools.highlighter.opacity);
    color
}

fn draw_highlighter(
    p: &mut Painter,
    points: &[(f32, f32)],
    flat_ends: [bool; 2],
    color: Color,
    stroke_width: f32,
) {
    if let Some(path) = freehand_path(points, 0, None) {
        stroke_highlighter(p, &path, points, flat_ends, color, stroke_width);
    }
}

fn stroke_highlighter(
    p: &mut Painter,
    path: &tiny_skia::Path,
    points: &[(f32, f32)],
    flat_ends: [bool; 2],
    color: Color,
    stroke_width: f32,
) {
    let flat_ends = if points.windows(2).all(|w| w[0] == w[1]) {
        [false; 2]
    } else {
        flat_ends
    };
    let transform = p.transform();
    let mut paint = Paint::default();
    paint.set_color(highlighter_color(color));
    paint.anti_alias = true;
    let mut stroke = Stroke::default();
    stroke.width = stroke_width;
    stroke.line_cap = if flat_ends == [false; 2] {
        LineCap::Round
    } else {
        LineCap::Butt
    };
    stroke.line_join = LineJoin::Round;

    let round_end = match flat_ends {
        [true, false] => points.last(),
        [false, true] => points.first(),
        _ => None,
    };
    let Some(&(x, y)) = round_end else {
        p.canvas()
            .stroke_path(path, &paint, &stroke, transform, None);
        return;
    };

    let (cw, ch) = (p.canvas().width(), p.canvas().height());
    let (Some(mut mask), Some(outline), Some(dot), Some(rect)) = (
        Mask::new(cw, ch),
        path.stroke(&stroke, p.scale()),
        PathBuilder::from_circle(x, y, stroke_width / 2.0),
        Rect::from_xywh(0.0, 0.0, cw as f32, ch as f32),
    ) else {
        return;
    };
    mask.fill_path(&outline, FillRule::Winding, true, transform);
    mask.fill_path(&dot, FillRule::Winding, true, transform);
    p.canvas()
        .fill_rect(rect, &paint, Transform::identity(), Some(&mask));
}

pub fn draw_highlighter_live(
    p: &mut Painter,
    points: &[(f32, f32)],
    flat_ends: [bool; 2],
    color: Color,
    stroke_width: f32,
    dirty: Option<&Rect>,
) {
    let (cw, ch) = (p.canvas().width(), p.canvas().height());
    let s = p.scale();
    let Some((x, y, w, h)) = dirty
        .and_then(|r| scale_rect(r, p.ui_scale()))
        .or_else(|| Rect::from_xywh(0.0, 0.0, cw as f32, ch as f32))
        .and_then(|r| rect_bounds(&r, cw, ch))
    else {
        return;
    };
    let Some(mut tmp) = Pixmap::new(w, h) else {
        return;
    };

    let origin = (p.origin().0 + x as f32 / s, p.origin().1 + y as f32 / s);
    let pad = stroke_width / 2.0 + 1.0;
    let clip = Rect::from_xywh(
        origin.0 - pad,
        origin.1 - pad,
        w as f32 / s + pad * 2.0,
        h as f32 / s + pad * 2.0,
    );
    let Some(path) = freehand_path(points, 0, clip) else {
        return;
    };
    stroke_highlighter(
        &mut p.sub(&mut tmp).with_origin(origin),
        &path,
        points,
        flat_ends,
        color,
        stroke_width,
    );

    p.draw_pixmap(x as i32, y as i32, &tmp);
}

pub fn stroke_pen_segment(
    p: &mut Painter,
    path: &tiny_skia::Path,
    color: Color,
    stroke_width: f32,
) {
    let transform = p.transform();
    let mut paint = Paint::default();
    paint.set_color(color);
    paint.anti_alias = true;
    let mut stroke = Stroke::default();
    stroke.width = stroke_width;
    stroke.line_cap = LineCap::Round;
    stroke.line_join = LineJoin::Round;

    p.canvas()
        .stroke_path(path, &paint, &stroke, transform, None);
}

pub fn draw_pen_active_tail(
    p: &mut Painter,
    points: &[(f32, f32)],
    baked: usize,
    color: Color,
    stroke_width: f32,
) {
    if let Some(path) = freehand_path(points, baked, None) {
        stroke_pen_segment(p, &path, color, stroke_width);
    }
}

fn draw_annotation_handles(p: &mut Painter, bbox: &Rect) {
    let cfg = crate::config::get();
    let handles = &cfg.annotations.handles;
    let mut paint = Paint::default();
    paint.set_color(handles.color.get().color());
    paint.anti_alias = true;

    let mut stroke = Stroke::default();
    stroke.width = p.ui(handles.width);
    stroke.line_cap = tiny_skia::LineCap::Round;
    stroke.line_join = tiny_skia::LineJoin::Round;

    let base_shadow_color = cfg.annotations.shadow.color.color();

    // Eight small, disjoint segments — halo (no offset) instead of a drop shadow.
    let transform = p.transform();
    let shadow_transform = transform;

    let out_pad = p.ui(cfg.input.handle_hit_width / 2.0);

    let l = bbox.left() - out_pad;
    let t = bbox.top() - out_pad;
    let ri = bbox.right() + out_pad;
    let b = bbox.bottom() + out_pad;

    let w = ri - l;
    let h = b - t;
    let mid_x = (l + ri) / 2.0;
    let mid_y = (t + b) / 2.0;

    // Mid handles
    let min_length = p.ui(handles.min_length);
    let mid_hw = (w * handles.middle_length).clamp(min_length.min(w * 0.5), w * 0.5);
    let mid_hh = (h * handles.middle_length).clamp(min_length.min(h * 0.5), h * 0.5);

    // Edges
    let corner_w = (w * handles.corner_length).clamp(min_length.min(w * 0.5), w * 0.5);
    let corner_h = (h * handles.corner_length).clamp(min_length.min(h * 0.5), h * 0.5);

    let r = p.ui(handles.radius).min(corner_w * 0.5).min(corner_h * 0.5);
    let k = 1.0 - KAPPA;

    let mut pb = PathBuilder::new();

    // Top-Left
    pb.move_to(l, t + corner_h);
    pb.line_to(l, t + r);
    pb.cubic_to(l, t + r * k, l + r * k, t, l + r, t);
    pb.line_to(l + corner_w, t);

    // Top-Right
    pb.move_to(ri - corner_w, t);
    pb.line_to(ri - r, t);
    pb.cubic_to(ri - r * k, t, ri, t + r * k, ri, t + r);
    pb.line_to(ri, t + corner_h);

    // Bottom-Right
    pb.move_to(ri, b - corner_h);
    pb.line_to(ri, b - r);
    pb.cubic_to(ri, b - r * k, ri - r * k, b, ri - r, b);
    pb.line_to(ri - corner_w, b);

    // Bottom-Left
    pb.move_to(l + corner_w, b);
    pb.line_to(l + r, b);
    pb.cubic_to(l + r * k, b, l, b - r * k, l, b - r);
    pb.line_to(l, b - corner_h);

    // Top middle
    pb.move_to(mid_x - mid_hw / 2.0, t);
    pb.line_to(mid_x + mid_hw / 2.0, t);

    // Bottom middle
    pb.move_to(mid_x - mid_hw / 2.0, b);
    pb.line_to(mid_x + mid_hw / 2.0, b);

    // Left middle
    pb.move_to(l, mid_y - mid_hh / 2.0);
    pb.line_to(l, mid_y + mid_hh / 2.0);

    // Right middle
    pb.move_to(ri, mid_y - mid_hh / 2.0);
    pb.line_to(ri, mid_y + mid_hh / 2.0);

    if let Some(path) = pb.finish() {
        stroke_segment_with_shadow(
            p,
            &path,
            &paint,
            &stroke,
            base_shadow_color,
            transform,
            shadow_transform,
            p.ui(cfg.annotations.shadow.spread),
        );
    }
}

fn stroke_with_shadow(
    p: &mut Painter,
    path: &tiny_skia::Path,
    color: Color,
    stroke_width: f32,
    line_cap: LineCap,
    line_join: LineJoin,
    shadow_color: Color,
) {
    let (transform, shadow_transform) = transforms_for(p);

    let mut paint = Paint::default();
    paint.set_color(color);
    paint.anti_alias = true;

    let mut stroke = Stroke::default();
    stroke.width = stroke_width;
    stroke.line_cap = line_cap;
    stroke.line_join = line_join;

    let base_shadow_color = shadow_color;

    stroke_segment_with_shadow(
        p,
        path,
        &paint,
        &stroke,
        base_shadow_color,
        transform,
        shadow_transform,
        crate::config::get().annotations.shadow.spread,
    );
}

fn contrasting_text_color(circle_color: Color) -> Color {
    let numbered = &crate::config::get().annotations.numbered;
    if luminance(circle_color) > numbered.digits_flip {
        numbered.dark_digits.color()
    } else {
        numbered.light_digits.color()
    }
}

fn draw_numerated_arrow(
    p: &mut Painter,
    start: (f32, f32),
    end: (f32, f32),
    number: u32,
    color: Color,
    stroke_width: f32,
    shadow_color: Color,
) {
    let numbered = &crate::config::get().annotations.numbered;
    let (transform, shadow_transform) = transforms_for(p);

    let circle_radius = stroke_width * numbered.circle;

    let dx = end.0 - start.0;
    let dy = end.1 - start.1;
    let len = (dx * dx + dy * dy).sqrt();

    let mut fill_paint = Paint::default();
    fill_paint.set_color(color);
    fill_paint.anti_alias = true;

    let mut shadow_paint = Paint::default();
    shadow_paint.set_color(shadow_color);
    shadow_paint.anti_alias = true;

    if len > 2.0 {
        let ux = dx / len;
        let uy = dy / len;

        let px = -uy;
        let py = ux;

        let base_half_width = circle_radius * numbered.tail_width;

        let base_left = (
            start.0 + px * base_half_width,
            start.1 + py * base_half_width,
        );
        let base_right = (
            start.0 - px * base_half_width,
            start.1 - py * base_half_width,
        );

        let mut pb = PathBuilder::new();
        pb.move_to(end.0, end.1);
        pb.line_to(base_left.0, base_left.1);
        pb.line_to(base_right.0, base_right.1);
        pb.close();

        if let Some(path) = pb.finish() {
            p.canvas().fill_path(
                &path,
                &shadow_paint,
                FillRule::Winding,
                shadow_transform,
                None,
            );
            p.canvas()
                .fill_path(&path, &fill_paint, FillRule::Winding, transform, None);
        }
    }

    if let Some(circle) = oval_path(start.0, start.1, circle_radius, circle_radius) {
        p.canvas().fill_path(
            &circle,
            &shadow_paint,
            FillRule::Winding,
            shadow_transform,
            None,
        );
        p.canvas()
            .fill_path(&circle, &fill_paint, FillRule::Winding, transform, None);
    }

    let digits = number.to_string().len();

    let font_size = circle_radius * numbered.digit_sizes[digits.clamp(1, 4) - 1];
    let weight = if numbered.bold {
        cosmic_text::Weight::BOLD
    } else {
        cosmic_text::Weight::NORMAL
    };

    let (_, fonts) = p.split();
    let Some((system, _)) = fonts else {
        return;
    };
    let (buffer, text_width, text_height) = shape_single_line(
        system,
        &number.to_string(),
        font_size,
        weight,
        cosmic_text::Style::Normal,
        crate::theme::font::line_height(),
    );

    let text_pos = (start.0 - text_width / 2.0, start.1 - text_height / 2.0);

    let text_color = contrasting_text_color(color);

    p.text_buffer(&buffer, text_pos, text_color);
}
