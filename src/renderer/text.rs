use cosmic_text::{
    Attrs, Buffer, FontSystem, LayoutGlyph, Metrics, Shaping, Style, SwashCache, SwashContent,
    Weight,
};
use tiny_skia::{Color, Paint, Pixmap, PixmapPaint, PremultipliedColorU8, Rect, Transform};

use super::Painter;
use crate::theme::{color, font};
use crate::ui::text_field::LineEditState;

const LABEL_CHARS: &str = "0123456789×";

#[derive(Clone, Copy)]
pub enum HAlign {
    Left,
    Center,
    Right,
}

pub fn shape_single_line(
    font_system: &mut FontSystem,
    text: &str,
    font_size: f32,
    weight: cosmic_text::Weight,
    style: cosmic_text::Style,
) -> (Buffer, f32, f32) {
    let line_height = font_size * font::line_height();
    let mut buffer = Buffer::new(font_system, Metrics::new(font_size, line_height));

    buffer.set_size(None, None);
    buffer.set_text(
        text,
        &Attrs::new().weight(weight).style(style),
        Shaping::Advanced,
        None,
    );
    buffer.shape_until_scroll(font_system, false);

    let mut text_width: f32 = 0.0;
    let mut text_height: f32 = 0.0;
    for run in buffer.layout_runs() {
        text_width = text_width.max(run.line_w);
        text_height += run.line_height;
    }

    (buffer, text_width, text_height)
}

pub fn measure_line_width(text: &str, font_size: f32, font_system: &mut FontSystem) -> f32 {
    shape_single_line(
        font_system,
        text,
        font_size,
        cosmic_text::Weight::NORMAL,
        cosmic_text::Style::Normal,
    )
    .1
}

#[derive(Clone, Copy)]
pub struct TextStyle {
    pub size: f32,
    pub color: Color,
    pub align: HAlign,
    pub weight: Weight,
    pub style: Style,
}

pub struct ShapedText {
    pub width: f32,
    height: f32,
    line_y: f32,
    glyphs: Vec<LayoutGlyph>,
}

pub struct LabelGlyphs {
    size: f32,
    glyphs: Vec<LayoutGlyph>,
    line_y: f32,
    height: f32,
}

impl LabelGlyphs {
    pub fn new(font_system: &mut FontSystem, size: f32) -> Option<Self> {
        let (buffer, _, height) = shape_single_line(
            font_system,
            LABEL_CHARS,
            size,
            Weight::NORMAL,
            Style::Normal,
        );
        let run = buffer.layout_runs().next()?;
        if run.glyphs.len() != LABEL_CHARS.chars().count()
            || run
                .glyphs
                .iter()
                .zip(LABEL_CHARS.char_indices())
                .any(|(glyph, (start, ch))| {
                    glyph.start != start || glyph.end != start + ch.len_utf8()
                })
        {
            return None;
        }
        Some(Self {
            size,
            glyphs: run.glyphs.to_vec(),
            line_y: run.line_y,
            height,
        })
    }

    pub fn shape(&self, text: &str, style: TextStyle) -> Option<ShapedText> {
        if style.size != self.size || style.weight != Weight::NORMAL || style.style != Style::Normal
        {
            return None;
        }
        let mut width = 0.0;
        let mut glyphs = Vec::with_capacity(text.chars().count());
        for ch in text.chars() {
            let index = LABEL_CHARS
                .chars()
                .position(|label_char| label_char == ch)?;
            let mut glyph = self.glyphs[index].clone();
            glyph.x = width;
            width += glyph.w;
            glyphs.push(glyph);
        }
        Some(ShapedText {
            width,
            height: self.height,
            line_y: self.line_y,
            glyphs,
        })
    }

    pub fn prewarm(&self, font_system: &mut FontSystem, swash_cache: &mut SwashCache, scale: f32) {
        for glyph in &self.glyphs {
            for x in [0.0, 0.25, 0.5, 0.75] {
                let physical = glyph.physical((x, 0.0), scale);
                swash_cache.get_image(font_system, physical.cache_key);
            }
        }
    }
}

impl TextStyle {
    pub fn new(size: f32, color: impl Into<Color>) -> Self {
        Self {
            size,
            color: color.into(),
            align: HAlign::Left,
            weight: Weight::NORMAL,
            style: Style::Normal,
        }
    }

    pub fn center(self) -> Self {
        Self {
            align: HAlign::Center,
            ..self
        }
    }

    pub fn weight(self, weight: Weight) -> Self {
        Self { weight, ..self }
    }

    pub fn style(self, style: Style) -> Self {
        Self { style, ..self }
    }
}

pub fn measure_text_prefix_width(
    text: &str,
    upto_byte: usize,
    font_size: f32,
    font_system: &mut FontSystem,
) -> f32 {
    if upto_byte == 0 || text.is_empty() {
        return 0.0;
    }

    let metrics = Metrics::new(font_size, font_size * font::line_height());
    let mut buffer = Buffer::new_empty(metrics);
    buffer.set_size(None, None);
    buffer.set_text(
        text,
        &Attrs::new().family(cosmic_text::Family::SansSerif),
        Shaping::Advanced,
        None,
    );
    buffer.shape_until_scroll(font_system, false);

    if let Some(run) = buffer.layout_runs().next() {
        for glyph in run.glyphs.iter() {
            if glyph.start >= upto_byte {
                return glyph.x;
            }
        }
        return run.line_w;
    }
    0.0
}

impl Painter<'_> {
    pub fn shape(&mut self, text: &str, style: TextStyle) -> Option<ShapedText> {
        if text.is_empty() {
            return None;
        }
        let fonts = self.fonts.as_mut()?;
        let (buffer, width, height) =
            shape_single_line(fonts.system, text, style.size, style.weight, style.style);
        let run = buffer.layout_runs().next()?;
        Some(ShapedText {
            width,
            height,
            line_y: run.line_y,
            glyphs: run.glyphs.to_vec(),
        })
    }

    pub fn draw_shaped(&mut self, rect: Rect, shaped: &ShapedText, style: TextStyle) {
        let px = match style.align {
            HAlign::Left => rect.left(),
            HAlign::Center => rect.left() + (rect.width() - shaped.width) / 2.0,
            HAlign::Right => rect.right() - shaped.width,
        };
        let py = rect.top() + (rect.height() - shaped.height) / 2.0;

        for glyph in &shaped.glyphs {
            self.draw_glyph(glyph, shaped.line_y, (px, py), style.color);
        }
    }

    pub fn text_buffer(&mut self, buffer: &Buffer, pos: (f32, f32), color: Color) {
        let (x_start, y_start) = pos;
        for run in buffer.layout_runs() {
            for glyph in run.glyphs.iter() {
                self.draw_glyph(glyph, run.line_y, (x_start, y_start), color);
            }
        }
    }

    fn draw_glyph(
        &mut self,
        glyph: &LayoutGlyph,
        line_y: f32,
        (x_start, y_start): (f32, f32),
        color: Color,
    ) {
        let scale = self.scale();
        let offset = self.origin;
        let Some(fonts) = self.fonts.as_mut() else {
            return;
        };
        let physical = glyph.physical((0.0, 0.0), scale);
        if let Some(image) = fonts.cache.get_image(fonts.system, physical.cache_key) {
            let (width, height) = (image.placement.width, image.placement.height);
            if width == 0 || height == 0 {
                return;
            }
            let draw_x = (x_start * scale + physical.x as f32 + image.placement.left as f32
                - offset.0 * scale)
                .floor() as i32;
            let draw_y = ((y_start + line_y) * scale
                - image.placement.top as f32
                - offset.1 * scale)
                .floor() as i32;
            if image.content == SwashContent::Mask
                && let Some(mut glyph_pixmap) = Pixmap::new(width, height)
            {
                let pixels = glyph_pixmap.pixels_mut();
                for (i, mask_alpha) in image.data.iter().enumerate() {
                    let a_f32 = (*mask_alpha as f32 / 255.0) * color.alpha();
                    let a_u8 = (a_f32 * 255.0) as u8;
                    let pr = (color.red() * a_f32 * 255.0) as u8;
                    let pg = (color.green() * a_f32 * 255.0) as u8;
                    let pb = (color.blue() * a_f32 * 255.0) as u8;
                    pixels[i] = PremultipliedColorU8::from_rgba(pr, pg, pb, a_u8)
                        .unwrap_or(PremultipliedColorU8::TRANSPARENT);
                }
                self.canvas.draw_pixmap(
                    draw_x,
                    draw_y,
                    glyph_pixmap.as_ref(),
                    &PixmapPaint::default(),
                    Transform::identity(),
                    None,
                );
            }
        }
    }

    pub fn text(&mut self, rect: Rect, text: &str, style: TextStyle) {
        if let Some(shaped) = self.shape(text, style) {
            self.draw_shaped(rect, &shaped, style);
        }
    }

    pub fn measure(&mut self, text: &str, font_size: f32) -> f32 {
        self.fonts.as_mut().map_or(0.0, |fonts| {
            measure_line_width(text, font_size, fonts.system)
        })
    }

    // ── common input field stuff ─────────────────────────────────────
    pub fn input_box(&mut self, rect: Rect, radius: f32) {
        self.fill_rounded(rect, radius, color::field());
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

        let mut paint = Paint::default();
        paint.set_color(color::text_selection().color());
        paint.anti_alias = true;
        let transform = self.transform();
        self.canvas.fill_rect(sel_rect, &paint, transform, None);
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

        let mut paint = Paint::default();
        paint.set_color(color::caret().color());
        paint.anti_alias = false;
        let transform = self.transform();
        self.canvas.fill_rect(cur_rect, &paint, transform, None);
    }

    pub fn line_edit(
        &mut self,
        rect: Rect,
        display_text: &str,
        editing: Option<&LineEditState>,
        font_size: f32,
        text_color: Color,
        weight: Weight,
    ) {
        if let Some(field) = editing
            && let Some(fonts) = self.fonts.as_mut()
        {
            let raw_text = &field.text;

            let selection = field.selection_byte_range().map(|(start_byte, end_byte)| {
                let sx = measure_text_prefix_width(raw_text, start_byte, font_size, fonts.system);
                let ex = measure_text_prefix_width(raw_text, end_byte, font_size, fonts.system);
                (sx, ex)
            });
            let cx =
                measure_text_prefix_width(raw_text, field.cursor_byte(), font_size, fonts.system);

            if let Some((sx, ex)) = selection {
                self.text_selection(rect, sx, ex);
            }
            self.text_caret(rect, cx);
        }

        if !display_text.is_empty() {
            self.text(
                rect,
                display_text,
                TextStyle::new(font_size, text_color).weight(weight),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn label_glyphs_match_single_line_shaping() {
        let mut font_system = crate::fonts::bundled();
        let size = font::label();
        let glyphs = LabelGlyphs::new(&mut font_system, size).expect("label glyphs");
        let style = TextStyle::new(size, Color::BLACK);
        for text in ["1920×1080", "3840×2160"] {
            let shaped = glyphs.shape(text, style).expect("supported label");
            let (buffer, width, _) =
                shape_single_line(&mut font_system, text, size, Weight::NORMAL, Style::Normal);
            let run = buffer.layout_runs().next().expect("layout run");
            assert_eq!(shaped.width, width);
            assert_eq!(
                shaped
                    .glyphs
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
