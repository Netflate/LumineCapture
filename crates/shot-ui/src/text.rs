use cosmic_text::{
    Attrs, Buffer, FontSystem, LayoutGlyph, Metrics, Shaping, Style, SwashCache, SwashContent,
    Weight,
};
use tiny_skia::{Color, Pixmap, PixmapPaint, PremultipliedColorU8, Rect, Transform};

use crate::Painter;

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
    line_height: f32,
) -> (Buffer, f32, f32) {
    let line_height = font_size * line_height;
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

pub fn measure_line_width(
    text: &str,
    font_size: f32,
    font_system: &mut FontSystem,
    line_height: f32,
) -> f32 {
    shape_single_line(
        font_system,
        text,
        font_size,
        cosmic_text::Weight::NORMAL,
        cosmic_text::Style::Normal,
        line_height,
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

impl ShapedText {
    pub fn glyphs(&self) -> &[LayoutGlyph] {
        &self.glyphs
    }
}

pub struct LabelGlyphs {
    size: f32,
    glyphs: Vec<LayoutGlyph>,
    line_y: f32,
    height: f32,
}

impl LabelGlyphs {
    pub fn new(font_system: &mut FontSystem, size: f32, line_height: f32) -> Option<Self> {
        let (buffer, _, height) = shape_single_line(
            font_system,
            LABEL_CHARS,
            size,
            Weight::NORMAL,
            Style::Normal,
            line_height,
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
    line_height: f32,
) -> f32 {
    if upto_byte == 0 || text.is_empty() {
        return 0.0;
    }

    let metrics = Metrics::new(font_size, font_size * line_height);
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
        let line_height = fonts.line_height;
        let (buffer, width, height) = shape_single_line(
            fonts.system,
            text,
            style.size,
            style.weight,
            style.style,
            line_height,
        );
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
        let offset = self.origin();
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
            measure_line_width(text, font_size, fonts.system, fonts.line_height)
        })
    }
}
