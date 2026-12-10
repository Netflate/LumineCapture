// Painter is a wrapper over pixmap plus drawing context
// viewport (origin and scale), icons, and fonts.
//
// Shape helpers (fill_path, fill_rounded, etc) automatically apply viewport
// transform.
// (draw_pixmap() and canvas() draw directly in raw pixels without it)
use std::collections::HashMap;

use cosmic_text::{FontSystem, SwashCache};
use tiny_skia::{
    Color, FillRule, Paint, Path, PathBuilder, Pixmap, PixmapPaint, Rect, Stroke, Transform,
};
use usvg::Tree;

use super::paths::{Corners, rounded_rect_path};

pub type Icons = HashMap<&'static str, Tree>;

pub(super) struct Fonts<'a> {
    pub(super) system: &'a mut FontSystem,
    pub(super) cache: &'a mut SwashCache,
    pub(super) line_height: f32,
}

pub struct Painter<'a> {
    pub(super) canvas: &'a mut Pixmap,
    scale: f32,
    // document zoom
    // handles and carets take their sizes through `ui()` and don't grow
    zoom: f32,
    // top-left corner position in the coorindates callers drawn in
    origin: (f32, f32),
    icons: Option<&'a Icons>,
    pub(super) fonts: Option<Fonts<'a>>,
}

impl<'a> Painter<'a> {
    pub fn new(canvas: &'a mut Pixmap) -> Self {
        Self {
            canvas,
            scale: 1.0,
            zoom: 1.0,
            origin: (0.0, 0.0),
            icons: None,
            fonts: None,
        }
    }

    pub fn with_icons(mut self, icons: &'a Icons) -> Self {
        self.icons = Some(icons);
        self
    }

    pub fn with_text(
        mut self,
        system: &'a mut FontSystem,
        cache: &'a mut SwashCache,
        line_height: f32,
    ) -> Self {
        self.fonts = Some(Fonts {
            system,
            cache,
            line_height,
        });
        self
    }

    pub fn rescaled(&mut self, k: f32) -> Painter<'_> {
        Painter {
            canvas: &mut *self.canvas,
            scale: self.scale * k,
            zoom: self.zoom,
            origin: (self.origin.0 / k, self.origin.1 / k),
            icons: self.icons,
            fonts: self.fonts.as_mut().map(|fonts| {
                let line_height = fonts.line_height;
                Fonts {
                    system: &mut *fonts.system,
                    cache: &mut *fonts.cache,
                    line_height,
                }
            }),
        }
    }

    pub fn with_origin(mut self, origin: (f32, f32)) -> Self {
        self.origin = origin;
        self
    }

    pub fn with_scale(mut self, scale: f32) -> Self {
        self.scale = scale;
        self
    }

    pub fn with_zoom(mut self, zoom: f32) -> Self {
        self.zoom = zoom;
        self
    }

    #[inline]
    pub fn canvas(&mut self) -> &mut Pixmap {
        self.canvas
    }

    #[inline]
    pub fn scale(&self) -> f32 {
        self.scale * self.zoom
    }

    #[inline]
    pub fn ui_scale(&self) -> f32 {
        self.scale
    }

    #[inline]
    pub fn zoom(&self) -> f32 {
        self.zoom
    }

    #[inline]
    pub fn ui(&self, len: f32) -> f32 {
        len / self.zoom
    }

    #[inline]
    pub fn size(&self) -> (f32, f32) {
        (
            self.canvas.width() as f32 / self.scale(),
            self.canvas.height() as f32 / self.scale(),
        )
    }

    #[inline]
    pub fn to_px(&self, x: f32, y: f32) -> (f32, f32) {
        (
            (x - self.origin.0) * self.scale(),
            (y - self.origin.1) * self.scale(),
        )
    }

    #[inline]
    pub fn transform(&self) -> Transform {
        let s = self.scale();
        Transform::from_translate(-self.origin.0, -self.origin.1).post_scale(s, s)
    }

    #[inline]
    pub fn transform_shifted(&self, dx: f32, dy: f32) -> Transform {
        let s = self.scale();
        Transform::from_translate(-self.origin.0 + dx, -self.origin.1 + dy).post_scale(s, s)
    }

    #[inline]
    pub fn origin(&self) -> (f32, f32) {
        self.origin
    }

    #[inline]
    pub fn icons(&self) -> Option<&Icons> {
        self.icons
    }

    #[inline]
    pub fn split(&mut self) -> (&mut Pixmap, Option<(&mut FontSystem, &mut SwashCache)>) {
        let canvas = &mut *self.canvas;
        let fonts = self
            .fonts
            .as_mut()
            .map(|fonts| (&mut *fonts.system, &mut *fonts.cache));
        (canvas, fonts)
    }

    /// paints into another pixmap with the same stuff (icons, fonts, and scale)
    /// keep in mind, origin get reset; new canvas has its own coordinates
    /// use .with_origin afterwards if the new canvas is offset from it
    pub fn sub<'b>(&'b mut self, canvas: &'b mut Pixmap) -> Painter<'b> {
        Painter {
            canvas,
            scale: self.scale,
            zoom: self.zoom,
            origin: (0.0, 0.0),
            icons: self.icons,
            fonts: self.fonts.as_mut().map(|fonts| {
                let line_height = fonts.line_height;
                Fonts {
                    system: &mut *fonts.system,
                    cache: &mut *fonts.cache,
                    line_height,
                }
            }),
        }
    }

    #[inline]
    pub fn fill_path(&mut self, path: &Path, color: impl Into<Color>) {
        let mut paint = Paint::default();
        paint.set_color(color.into());
        paint.anti_alias = true;
        let transform = self.transform();
        self.canvas
            .fill_path(path, &paint, FillRule::Winding, transform, None);
    }

    #[inline]
    pub fn stroke_path(&mut self, path: &Path, color: impl Into<Color>, stroke: &Stroke) {
        let mut paint = Paint::default();
        paint.set_color(color.into());
        paint.anti_alias = true;
        let transform = self.transform();
        self.canvas
            .stroke_path(path, &paint, stroke, transform, None);
    }

    #[inline]
    pub fn fill_rounded(&mut self, rect: Rect, radius: f32, color: impl Into<Color>) {
        self.fill_rounded_in(rect, radius, Corners::All, color);
    }

    #[inline]
    pub fn fill_rounded_in(
        &mut self,
        rect: Rect,
        radius: f32,
        corners: Corners,
        color: impl Into<Color>,
    ) {
        let top = corners.top();
        let (bl, br) = (corners.bottom_left(), corners.bottom_right());
        if let Some(path) = rounded_rect_path(&rect, radius, top, top, br, bl) {
            self.fill_path(&path, color);
        }
    }

    #[inline]
    pub fn fill_circle(&mut self, cx: f32, cy: f32, r: f32, color: impl Into<Color>) {
        let mut pb = PathBuilder::new();
        pb.push_circle(cx, cy, r);
        if let Some(path) = pb.finish() {
            self.fill_path(&path, color);
        }
    }

    /// ignores origin & scale
    #[inline]
    pub fn draw_pixmap(&mut self, x: i32, y: i32, pixmap: &Pixmap) {
        self.canvas.draw_pixmap(
            x,
            y,
            pixmap.as_ref(),
            &PixmapPaint::default(),
            Transform::identity(),
            None,
        );
    }
}
