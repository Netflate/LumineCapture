use crate::editor::EditorState;
use crate::theme::{font, radius};
use crate::types::Placement;
use shot_ui::Painter;
use shot_ui::text::{LabelGlyphs, TextStyle};
use tiny_skia::Rect;

const HEIGHT: f32 = 26.0;
const HORIZONTAL_PADDING: f32 = 8.0;
const GAP: f32 = 6.0;
const MAX_WIDTH: f32 = 144.0;

pub struct SizeLabel {
    pub slot: Rect,
    pub text: String,
    pub right_aligned: bool,
}

pub fn place(sel: Rect, bounds: Rect, text: String) -> Option<SizeLabel> {
    let below = (sel.left(), sel.bottom() + GAP);
    let above = (sel.left(), sel.top() - GAP - HEIGHT);
    let inside = (sel.left() + GAP, sel.bottom() - GAP - HEIGHT);
    let fits = |y: f32| y >= bounds.top() && y + HEIGHT <= bounds.bottom();
    let (candidate_x, y) = if fits(below.1) {
        below
    } else if fits(above.1) {
        above
    } else {
        inside
    };
    let max_x = (bounds.right() - MAX_WIDTH).max(bounds.left());
    let x = candidate_x.clamp(bounds.left(), max_x);
    Some(SizeLabel {
        slot: Rect::from_xywh(x, y, MAX_WIDTH, HEIGHT)?,
        text,
        right_aligned: x < candidate_x,
    })
}

pub fn for_selection(state: &EditorState, sel: Rect) -> Option<SizeLabel> {
    if !crate::config::get().selection.size_label
        || state.sheet.is_some()
        || state.scroll.is_some()
        || state.ui_hidden
    {
        return None;
    }
    let (width, height) = crate::renderer::output_size(&state.captures, state.sources(), sel)?;
    let monitor_at = |point| {
        state
            .placements
            .iter()
            .filter_map(monitor_bounds)
            .find(|bounds| contains(bounds, point))
    };
    let bounds = monitor_at((sel.left(), sel.bottom()))
        .or_else(|| monitor_at((sel.left(), sel.top())))
        .or_else(|| state.workspace())?;
    place(sel, bounds, format!("{width}×{height}"))
}

pub fn on_monitor(label: &SizeLabel, placement: &Placement) -> Option<SizeLabel> {
    let bounds = monitor_bounds(placement)?;
    label.slot.intersect(&bounds)?;
    let (x, y) = placement.offset();
    Some(SizeLabel {
        slot: Rect::from_xywh(
            label.slot.left() - x,
            label.slot.top() - y,
            label.slot.width(),
            label.slot.height(),
        )?,
        text: label.text.clone(),
        right_aligned: label.right_aligned,
    })
}

pub fn draw(p: &mut Painter, label: &SizeLabel, glyphs: Option<&LabelGlyphs>) {
    let cfg = &crate::config::get().selection;
    let style = TextStyle::new(font::label(), cfg.label_text.get().color()).center();
    let shaped = glyphs
        .and_then(|glyphs| glyphs.shape(&label.text, style))
        .or_else(|| p.shape(&label.text, style));
    let text_width = shaped.as_ref().map_or(0.0, |text| text.width);
    let plate_width = (text_width + HORIZONTAL_PADDING * 2.0).min(MAX_WIDTH);
    let x = if label.right_aligned {
        label.slot.right() - plate_width
    } else {
        label.slot.left()
    };
    let Some(plate) = Rect::from_xywh(x, label.slot.top(), plate_width, HEIGHT) else {
        return;
    };
    p.fill_rounded(plate, radius::panel(), cfg.label_background.get());
    if let Some(shaped) = &shaped
        && let Some(text_rect) = Rect::from_xywh(
            plate.left() + HORIZONTAL_PADDING,
            plate.top(),
            (plate.width() - HORIZONTAL_PADDING * 2.0).max(0.0),
            HEIGHT,
        )
    {
        p.draw_shaped(text_rect, shaped, style);
    }
}

fn monitor_bounds(placement: &Placement) -> Option<Rect> {
    let (x, y) = placement.offset();
    Rect::from_xywh(x, y, placement.size.0 as f32, placement.size.1 as f32)
}

fn contains(bounds: &Rect, point: (f32, f32)) -> bool {
    point.0 >= bounds.left()
        && point.0 < bounds.right()
        && point.1 >= bounds.top()
        && point.1 < bounds.bottom()
}

#[cfg(test)]
mod tests {
    use super::*;
    use shot_ui::text::shape_single_line;
    use tiny_skia::Color;

    fn rect(left: f32, top: f32, right: f32, bottom: f32) -> Rect {
        Rect::from_ltrb(left, top, right, bottom).unwrap()
    }

    #[test]
    fn normal_selection_places_below() {
        let slot = place(
            rect(100.0, 100.0, 400.0, 300.0),
            rect(0.0, 0.0, 800.0, 600.0),
            "1920×1080".into(),
        )
        .unwrap();
        assert_eq!(slot.slot.left(), 100.0);
        assert_eq!(slot.slot.top(), 306.0);
        assert!(!slot.right_aligned);
    }

    #[test]
    fn selection_at_monitor_bottom_places_above() {
        let slot = place(
            rect(100.0, 300.0, 400.0, 600.0),
            rect(0.0, 0.0, 800.0, 600.0),
            "1920×1080".into(),
        )
        .unwrap();
        assert_eq!(slot.slot.left(), 100.0);
        assert_eq!(slot.slot.top(), 268.0);
    }

    #[test]
    fn full_monitor_selection_places_inside() {
        let slot = place(
            rect(0.0, 0.0, 800.0, 600.0),
            rect(0.0, 0.0, 800.0, 600.0),
            "1920×1080".into(),
        )
        .unwrap();
        assert_eq!(slot.slot.left(), 6.0);
        assert_eq!(slot.slot.top(), 568.0);
    }

    #[test]
    fn maximum_label_text_fits_the_slot() {
        let mut fonts = crate::fonts::bundled();
        let width = shot_ui::text::measure_line_width(
            "99999×99999",
            font::label(),
            &mut fonts,
            font::line_height(),
        );
        assert!(width + HORIZONTAL_PADDING * 2.0 <= MAX_WIDTH);
    }

    #[test]
    fn label_glyphs_match_single_line_shaping() {
        let mut font_system = crate::fonts::bundled();
        let size = crate::theme::font::label();
        let line_height = crate::theme::font::line_height();
        let glyphs = LabelGlyphs::new(&mut font_system, size, line_height).expect("label glyphs");
        let style = TextStyle::new(size, Color::BLACK);
        for text in ["1920×1080", "3840×2160"] {
            let shaped = glyphs.shape(text, style).expect("supported label");
            let (buffer, width, _) = shape_single_line(
                &mut font_system,
                text,
                size,
                cosmic_text::Weight::NORMAL,
                cosmic_text::Style::Normal,
                line_height,
            );
            let run = buffer.layout_runs().next().expect("layout run");
            assert_eq!(shaped.width, width);
            assert_eq!(
                shaped
                    .glyphs()
                    .iter()
                    .map(|glyph| (glyph.glyph_id, glyph.x))
                    .collect::<Vec<_>>(),
                run.glyphs
                    .iter()
                    .map(|glyph| (glyph.glyph_id, glyph.x))
                    .collect::<Vec<_>>()
            );
        }
    }
}
