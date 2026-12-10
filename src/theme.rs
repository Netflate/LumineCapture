// color, radius, stroke, font, anim, shadow and etc, everything visual.
// but here are only tokens that are shared between at least two components.
// if not, its constants stay in their prespective file.

pub use shot_ui::Rgba;

// ==========================================
// Color
// ==========================================

pub mod color {
    use super::Rgba;

    fn theme() -> &'static crate::config::Theme {
        &crate::config::get().theme
    }

    /// background color of all panels, popovers and toasts
    pub fn panel() -> Rgba {
        theme().background
    }
    pub fn backdrop() -> Rgba {
        let Rgba(r, g, b, a) = crate::config::get().selection.dim;
        let dim = tiny_skia::ColorU8::from_rgba(r, g, b, a).premultiply();
        let under = panel();
        let inv = 255 - dim.alpha() as u32;
        let over =
            |dim: u8, under: u8| (dim as u32 + (under as u32 * inv + 127) / 255).min(255) as u8;
        Rgba(
            over(dim.red(), under.0),
            over(dim.green(), under.1),
            over(dim.blue(), under.2),
            255,
        )
    }
    /// main color of elements on the panel, like text, seperators and etc
    pub fn foreground() -> Rgba {
        theme().foreground
    }
    /// secondary small labels
    pub fn muted() -> Rgba {
        theme().muted
    }
    /// hovering color
    pub fn hover() -> Rgba {
        theme().hover
    }
    /// selected color (`theme.accent`)
    pub fn active() -> Rgba {
        theme().accent
    }
    /// icons and text over a hover or active fill
    pub fn on_active() -> Rgba {
        theme().on_accent
    }
    /// blue color of text selection
    pub fn text_selection() -> Rgba {
        theme().text_selection
    }
    /// input field
    pub fn field() -> Rgba {
        theme().field
    }
    /// empty part of downloading bar
    pub fn track() -> Rgba {
        theme().track
    }
    pub fn caret() -> Rgba {
        theme().caret
    }
    /// panels border
    pub fn border() -> Rgba {
        theme().border
    }
    /// panels border on a light background
    pub fn border_on_light() -> Rgba {
        theme().border_on_light
    }
}

// ==========================================
// Panel geometry
// ==========================================

pub mod size {
    /// Height of the toolbar and of the settings panel.
    pub fn panel_height() -> f32 {
        crate::config::get().theme.panel_height
    }
    /// Padding between a panel's edge and its items.
    pub fn padding() -> f32 {
        crate::config::get().theme.panel_padding
    }
    /// Gap between a panel and whatever it is anchored to.
    pub fn margin() -> f32 {
        crate::config::get().theme.panel_margin
    }
}

// ==========================================
// Border Radius
// ==========================================

pub mod radius {
    pub fn panel() -> f32 {
        crate::config::get().theme.panel_radius
    }
    pub fn item() -> f32 {
        crate::config::get().theme.item_radius
    }
    pub fn separator() -> f32 {
        crate::config::get().theme.separator_radius
    }
}

// ==========================================
// Stroke width
// ==========================================

pub mod stroke {
    pub fn border() -> f32 {
        crate::config::get().theme.border_width
    }
    /// downloading bar stroke
    pub fn progress() -> f32 {
        crate::config::get().theme.progress_height
    }
}

// ==========================================
// font
// ==========================================

pub mod font {
    pub fn label() -> f32 {
        crate::config::get().theme.font_size
    }
    pub fn small() -> f32 {
        crate::config::get().theme.small_font_size
    }
    /// Line height of the UI text as a factor of the font size.
    pub fn line_height() -> f32 {
        crate::config::get().theme.line_height
    }
}

// ==========================================
// Animation
// ==========================================

pub mod anim {
    use std::time::Duration;

    /// The duration of a single frame in milliseconds.
    pub fn frame() -> Duration {
        Duration::from_millis(crate::config::get().animation.frame_ms)
    }
    /// A frame in seconds.
    pub fn dt() -> f32 {
        crate::config::get().animation.frame_ms as f32 / 1000.0
    }
    /// Opacity per second while a popover fades in or out.
    pub fn popover_fade() -> f32 {
        crate::config::get().animation.popover_fade
    }
    /// Closer than this to the target opacity counts as settled.
    pub const OPACITY_EPSILON: f32 = 0.001;
}

// ==========================================
// Annotations's shadow
// ==========================================

pub mod shadow {
    /// How far the shadow reaches past a stroke, for the damaged zone calculation.
    pub fn width_bonus() -> f32 {
        let shadow = &crate::config::get().annotations.shadow;
        shadow.layers as f32 * shadow.spread + 1.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backdrop_is_the_panel_under_the_dim_layer() {
        assert_eq!(color::panel().with_alpha(255), Rgba(0x1E, 0x1E, 0x2E, 255));
        assert_eq!(crate::config::get().selection.dim, Rgba(0, 0, 0, 0x8C));
        assert_eq!(color::backdrop(), Rgba(0x0E, 0x0E, 0x15, 255));
    }
}
