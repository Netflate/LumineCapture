use crate::editor::EditorState;
use crate::interaction::ScrollAccumulator;
use crate::theme::size;
use crate::tools::Tool;
use crate::types::SpecialKey;
use crate::types::annotations::{Annotation, AnnotationShape};
use crate::ui::color_popover::ColorTarget;
use crate::ui::panel::{HoverablePanel, PanelItem, UiPanel};
use crate::ui::text_field::CursorInit;
use crate::ui::text_field::{TextFieldGroup, is_stepper_char};
use cosmic_text::FontSystem;
use tiny_skia::{Pixmap, Rect};

use std::collections::HashMap;
use std::sync::LazyLock;
use std::time::Instant;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ValueField {
    Hex,
    Rgb,
}

impl ValueField {
    pub fn text(self, color: tiny_skia::Color) -> String {
        let c = color.to_color_u8();
        match self {
            ValueField::Hex => format!("#{}", crate::ui::color_popover::color_to_hex_string(color)),
            ValueField::Rgb => format!("{}, {}, {}", c.red(), c.green(), c.blue()),
        }
    }

    fn width(self) -> f32 {
        let cfg = &crate::config::get().settings_panel;
        match self {
            ValueField::Hex => cfg.hex_width,
            ValueField::Rgb => cfg.rgb_width,
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub enum ToggleVisual {
    Icon { svg: &'static str },
    Checkbox { label: &'static str },
}

/// A one-shot action button. No value of its own, it just runs
/// something. see aswell `settings_logic::run_settings_action`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsAction {
    OcrRescan,
    OcrCopyAll,
    OcrScanAll,
    OcrLanguages,
}

impl SettingsAction {
    pub fn icon_size(self) -> f32 {
        let cfg = &crate::config::get().settings_panel;
        match self {
            // The copy glyph reads bigger than the rest at the same size.
            SettingsAction::OcrCopyAll => cfg.copy_icon_size,
            _ => cfg.icon_size,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StepperRange {
    Stroke,
    Font,
    Strength,
}

impl StepperRange {
    pub fn get(self) -> (f32, f32, f32) {
        let tools = &crate::config::get().tools;
        match self {
            StepperRange::Stroke => (tools.stroke.min, f32::INFINITY, tools.stroke.step),
            StepperRange::Font => (tools.font.min, f32::INFINITY, tools.font.step),
            StepperRange::Strength => {
                let (min, max) = crate::types::tool_settings::STRENGTH;
                (min, max, tools.redact.step)
            }
        }
    }
}

#[derive(Debug, Clone)]
pub enum SettingsWidget {
    ColorSwatch(ColorTarget),
    Action {
        action: SettingsAction,
        svg: &'static str,
    },
    LabeledAction {
        action: SettingsAction,
        svg: &'static str,
        label: &'static str,
    },
    Stepper {
        label: &'static str,
        range: StepperRange,
        unit: &'static str,
    },
    Toggle {
        visual: ToggleVisual,
        field: ToggleField,
    },
    Label(&'static str),
    Value {
        field: ValueField,
    },
    Download,
    Separator,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StepperArrow {
    Up,
    Down,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ArrowHoldState {
    pub widget_idx: usize,
    pub arrow: StepperArrow,
    pub started_at: Instant,
    pub last_step_at: Instant,
    pub repeat_count: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsSource {
    Tool(Tool),
    Annotation(u64),
    OcrScanning,
    OcrAwaiting { downloading: bool }, // <- waiting for drag
    OcrNoModel { downloading: bool },
    OcrResult { downloading: bool },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToggleField {
    Bold,
    Italic,
    Outline,
    Fill,
    /// one of the two mode buttons
    Pixelate(bool),
}

impl ToggleField {
    pub fn icon_size(self) -> f32 {
        let cfg = crate::config::get();
        match self {
            // the mode icons are copies of the toolbar one, so the same size
            ToggleField::Pixelate(_) => cfg.toolbar.icons.redact,
            _ => cfg.settings_panel.icon_size,
        }
    }
}

// These descriptions contain displayed text, resolved once after localization starts.
static TEXT_WIDGETS: LazyLock<Vec<SettingsWidget>> = LazyLock::new(|| {
    vec![
        SettingsWidget::ColorSwatch(ColorTarget::Main),
        SettingsWidget::Separator,
        SettingsWidget::Stepper {
            label: "",
            range: StepperRange::Font,
            unit: "px",
        },
        SettingsWidget::Separator,
        SettingsWidget::Toggle {
            visual: ToggleVisual::Icon {
                svg: crate::ui::icons::BOLD,
            },
            field: ToggleField::Bold,
        },
        SettingsWidget::Toggle {
            visual: ToggleVisual::Icon {
                svg: crate::ui::icons::ITALIC,
            },
            field: ToggleField::Italic,
        },
        SettingsWidget::Separator,
        SettingsWidget::Toggle {
            visual: ToggleVisual::Checkbox {
                label: crate::i18n::tr(crate::i18n::keys::TOOLS_OUTLINE),
            },
            field: ToggleField::Outline,
        },
        SettingsWidget::ColorSwatch(ColorTarget::Outline),
    ]
});
static SHAPE_WIDGETS: LazyLock<Vec<SettingsWidget>> = LazyLock::new(|| {
    vec![
        SettingsWidget::ColorSwatch(ColorTarget::Main),
        SettingsWidget::Separator,
        SettingsWidget::Stepper {
            label: "",
            range: StepperRange::Stroke,
            unit: "px",
        },
        SettingsWidget::Separator,
        SettingsWidget::Toggle {
            visual: ToggleVisual::Checkbox {
                label: crate::i18n::tr(crate::i18n::keys::TOOLS_FILL),
            },
            field: ToggleField::Fill,
        },
    ]
});

pub fn widgets_for_tool(tool: Tool) -> &'static [SettingsWidget] {
    match tool {
        Tool::Pen | Tool::Highlighter | Tool::Line | Tool::Arrow | Tool::NumeratedArrow => &[
            SettingsWidget::ColorSwatch(ColorTarget::Main),
            SettingsWidget::Separator,
            SettingsWidget::Stepper {
                label: "",
                range: StepperRange::Stroke,
                unit: "px",
            },
        ],
        Tool::Text => TEXT_WIDGETS.as_slice(),
        Tool::Rectangle | Tool::Circle => SHAPE_WIDGETS.as_slice(),
        Tool::Redact => &[
            SettingsWidget::Stepper {
                label: "",
                range: StepperRange::Strength,
                unit: "%",
            },
            SettingsWidget::Separator,
            SettingsWidget::Toggle {
                visual: ToggleVisual::Icon {
                    svg: crate::ui::icons::BLURRED,
                },
                field: ToggleField::Pixelate(false),
            },
            SettingsWidget::Toggle {
                visual: ToggleVisual::Icon {
                    svg: crate::ui::icons::PIXELATED,
                },
                field: ToggleField::Pixelate(true),
            },
        ],
        Tool::Eyedropper => EYEDROPPER_WIDGETS.as_slice(),
        Tool::Ocr => OCR_WIDGETS.as_slice(),
        _ => &[],
    }
}

pub static EYEDROPPER_WIDGETS: LazyLock<Vec<SettingsWidget>> = LazyLock::new(|| {
    vec![
        SettingsWidget::Value {
            field: ValueField::Hex,
        },
        SettingsWidget::Value {
            field: ValueField::Rgb,
        },
        SettingsWidget::Separator,
        SettingsWidget::Label(crate::i18n::tr(crate::i18n::keys::COLOR_HINT_PICK)),
    ]
});

/// What the panel offers once text has been read. The hint is the answer to
/// "how do I read something else": dragging on empty space inside the tool
/// boxes out a new region - on this screen or any other - and reads it on
/// release, so nothing has to be re-picked from the toolbar.
pub static OCR_WIDGETS: LazyLock<Vec<SettingsWidget>> = LazyLock::new(|| {
    vec![
        OCR_LANGUAGES,
        SettingsWidget::Separator,
        OCR_RESCAN,
        OCR_COPY_ALL,
        SettingsWidget::Separator,
        SettingsWidget::Label(crate::i18n::tr(crate::i18n::keys::OCR_HINT_NEW_AREA)),
    ]
});

/// when downloading
pub static OCR_WIDGETS_DOWNLOADING: LazyLock<Vec<SettingsWidget>> = LazyLock::new(|| {
    vec![
        OCR_LANGUAGES,
        SettingsWidget::Separator,
        OCR_RESCAN,
        OCR_COPY_ALL,
        SettingsWidget::Separator,
        SettingsWidget::Download,
    ]
});

/// Shown while the worker thread is busy; the progress badge sits over the
/// region itself, this just keeps the panel from advertising dead buttons.
pub static OCR_SCANNING_WIDGETS: LazyLock<Vec<SettingsWidget>> = LazyLock::new(|| {
    vec![
        OCR_LANGUAGES,
        SettingsWidget::Separator,
        SettingsWidget::Label(crate::i18n::tr(crate::i18n::keys::OCR_READING)),
    ]
});

pub static OCR_AWAITING_WIDGETS: LazyLock<Vec<SettingsWidget>> =
    LazyLock::new(|| vec![OCR_LANGUAGES, ocr_scan_all()]);

pub static OCR_AWAITING_DOWNLOADING_WIDGETS: LazyLock<Vec<SettingsWidget>> = LazyLock::new(|| {
    vec![
        OCR_LANGUAGES,
        ocr_scan_all(),
        SettingsWidget::Separator,
        SettingsWidget::Download,
    ]
});

pub static OCR_NO_MODEL_WIDGETS: LazyLock<Vec<SettingsWidget>> = LazyLock::new(|| {
    vec![
        OCR_LANGUAGES,
        SettingsWidget::Separator,
        SettingsWidget::Label(crate::i18n::tr(crate::i18n::keys::OCR_HINT_MODEL)),
    ]
});

pub static OCR_DOWNLOADING_WIDGETS: LazyLock<Vec<SettingsWidget>> = LazyLock::new(|| {
    vec![
        OCR_LANGUAGES,
        SettingsWidget::Separator,
        SettingsWidget::Download,
    ]
});

const OCR_LANGUAGES: SettingsWidget = SettingsWidget::Action {
    action: SettingsAction::OcrLanguages,
    svg: crate::ui::icons::GLOBE,
};

const OCR_RESCAN: SettingsWidget = SettingsWidget::Action {
    action: SettingsAction::OcrRescan,
    svg: crate::ui::icons::RETRY,
};

fn ocr_scan_all() -> SettingsWidget {
    SettingsWidget::LabeledAction {
        action: SettingsAction::OcrScanAll,
        svg: crate::ui::icons::OCR,
        label: crate::i18n::tr(crate::i18n::keys::OCR_SCAN_ALL),
    }
}

const OCR_COPY_ALL: SettingsWidget = SettingsWidget::Action {
    action: SettingsAction::OcrCopyAll,
    svg: crate::ui::icons::COPY,
};

pub fn widgets_for_annotation(ann: &Annotation) -> &'static [SettingsWidget] {
    match &ann.shape {
        AnnotationShape::Text { .. } => widgets_for_tool(Tool::Text),
        AnnotationShape::Redact { .. } => widgets_for_tool(Tool::Redact),
        AnnotationShape::Rectangle { .. } | AnnotationShape::Circle { .. } => {
            widgets_for_tool(Tool::Rectangle)
        }
        AnnotationShape::Pen { .. }
        | AnnotationShape::Highlighter { .. }
        | AnnotationShape::Line { .. }
        | AnnotationShape::Arrow { .. }
        | AnnotationShape::NumeratedArrow { .. } => widgets_for_tool(Tool::Pen),
    }
}

impl PanelItem for SettingsWidget {
    fn size(&self) -> f32 {
        let cfg = &crate::config::get().settings_panel;
        match self {
            SettingsWidget::ColorSwatch(_) => cfg.swatch_size,
            SettingsWidget::Action { .. } => cfg.icon_button_size,
            SettingsWidget::LabeledAction { label, .. } => {
                cfg.labeled_padding * 2.0
                    + cfg.labeled_icon_size
                    + cfg.labeled_gap
                    + label.chars().count() as f32 * cfg.char_width
            }
            SettingsWidget::Stepper { .. } => cfg.stepper_width,
            SettingsWidget::Toggle { visual, .. } => match visual {
                ToggleVisual::Icon { .. } => cfg.icon_button_size,
                ToggleVisual::Checkbox { label } => {
                    cfg.checkbox_size
                        + cfg.checkbox_gap
                        + label.chars().count() as f32 * cfg.char_width
                }
            },
            SettingsWidget::Label(text) => {
                text.chars().count() as f32 * cfg.char_width + cfg.label_padding
            }
            SettingsWidget::Value { field } => field.width(),
            SettingsWidget::Download => cfg.download_width,
            SettingsWidget::Separator => cfg.separator_slot,
        }
    }

    fn trailing_padding(&self) -> f32 {
        match self {
            SettingsWidget::Separator => 0.0,
            _ => crate::config::get().settings_panel.item_gap,
        }
    }

    fn is_button(&self) -> bool {
        matches!(
            self,
            SettingsWidget::ColorSwatch(_)
                | SettingsWidget::Action { .. }
                | SettingsWidget::LabeledAction { .. }
                | SettingsWidget::Stepper { .. }
                | SettingsWidget::Toggle { .. }
                | SettingsWidget::Value { .. }
        )
    }
}

pub fn height() -> f32 {
    size::panel_height()
}

pub struct SettingsPanel {
    pub widgets: &'static [SettingsWidget],
    pub item_widths: Vec<f32>,
    pub fitted_labels: Vec<Option<String>>,
    pub available_width: f32,
    pub active_source: Option<SettingsSource>,
    pub position: (f32, f32),
    pub render_pos: (f32, f32),
    pub size: (f32, f32),
    pub monitor_idx: usize,
    pub visible: bool,
    pub attached: bool,
    pub dirty: bool,
    pub hovered: Option<usize>,
    pub hovered_arrow: Option<(usize, StepperArrow)>,
    pub selected: Option<usize>,
    pub opacity: f32,
    pub panel_pixmap: Option<Pixmap>,
    pub fields: TextFieldGroup<usize>,
    pub arrow_held: Option<ArrowHoldState>,
    pub toggled: HashMap<usize, bool>,
    pub pre_edit_snapshot: Option<crate::editor::history::Snapshot>,
    /// % of download progress if any
    pub download: Option<u8>,

    /// Scroll accumulator for scrollable fields (hex/rgba)
    /// Keeps scroll fractional state separate from raw events to avoid
    /// processing every single scroll event, trackpad or mouse wheel held
    /// will flood thousands of events that would freeze
    pub scroll: ScrollAccumulator<usize>,
}

impl Default for SettingsPanel {
    fn default() -> Self {
        Self::new()
    }
}

impl SettingsPanel {
    pub fn has_outline_swatch(&self) -> bool {
        self.widgets
            .iter()
            .any(|w| matches!(w, SettingsWidget::ColorSwatch(ColorTarget::Outline)))
    }

    pub fn new() -> Self {
        Self {
            widgets: &[],
            item_widths: Vec::new(),
            fitted_labels: Vec::new(),
            available_width: 0.0,
            active_source: None,
            position: (0.0, 0.0),
            render_pos: (0.0, 0.0),
            size: (0.0, height()),
            monitor_idx: 0,
            visible: false,
            attached: false,
            dirty: true,
            hovered: None,
            hovered_arrow: None,
            selected: None,
            opacity: 1.0,
            panel_pixmap: None,
            fields: TextFieldGroup::new(),
            arrow_held: None,
            toggled: HashMap::new(),
            scroll: ScrollAccumulator::new(),
            pre_edit_snapshot: None,
            download: None,
        }
    }

    /// Measure translated labels once when the panel contents change.
    pub fn measure_items(&mut self, fonts: &mut FontSystem) {
        let cfg = &crate::config::get().settings_panel;
        self.item_widths = self
            .widgets
            .iter()
            .map(|widget| {
                let (key, extra) = match widget {
                    SettingsWidget::LabeledAction { label, .. } => (
                        *label,
                        cfg.labeled_padding * 2.0 + cfg.labeled_icon_size + cfg.labeled_gap,
                    ),
                    SettingsWidget::Toggle {
                        visual: ToggleVisual::Checkbox { label },
                        ..
                    } => (*label, cfg.checkbox_size + cfg.checkbox_gap),
                    SettingsWidget::Label(key) => (*key, cfg.label_padding),
                    _ => return widget.size(),
                };
                crate::renderer::measure_line_width(key, crate::theme::font::label(), fonts).ceil()
                    + extra
            })
            .collect();
    }

    /// Shorten translated text when needed, preserving icons and hit targets.
    pub fn fit_to_width(&mut self, available: f32, fonts: &mut FontSystem) {
        self.available_width = available;
        self.fitted_labels = vec![None; self.widgets.len()];
        let mut excess = (self.width() - available).max(0.0);
        let cfg = &crate::config::get().settings_panel;
        // Hints are shortened first, keeping button text whenever possible.
        for hints_first in [true, false] {
            for (index, widget) in self.widgets.iter().enumerate() {
                if excess <= 0.0 {
                    return;
                }
                let (key, extra, is_hint) = match widget {
                    SettingsWidget::Label(key) => (*key, cfg.label_padding, true),
                    SettingsWidget::LabeledAction { label, .. } => (
                        *label,
                        cfg.labeled_padding * 2.0 + cfg.labeled_icon_size + cfg.labeled_gap,
                        false,
                    ),
                    SettingsWidget::Toggle {
                        visual: ToggleVisual::Checkbox { label },
                        ..
                    } => (*label, cfg.checkbox_size + cfg.checkbox_gap, false),
                    _ => continue,
                };
                if is_hint != hints_first {
                    continue;
                }
                let original_width = self.item_widths[index];
                let target = (original_width - excess).max(extra);
                let fitted = ellipsize(key, (target - extra).max(0.0), fonts);
                let width = crate::renderer::measure_line_width(
                    &fitted,
                    crate::theme::font::label(),
                    fonts,
                )
                .ceil()
                    + extra;
                self.item_widths[index] = width.min(original_width);
                excess = (excess - (original_width - self.item_widths[index])).max(0.0);
                self.fitted_labels[index] = Some(fitted);
            }
        }
    }

    /// Force a new measurement when font fallback or the monitor changes.
    pub fn invalidate_measurements(&mut self) {
        self.available_width = 0.0;
    }

    pub fn label_text<'a>(&'a self, index: usize, key: &'a str) -> &'a str {
        self.fitted_labels
            .get(index)
            .and_then(Option::as_deref)
            .unwrap_or(key)
    }

    pub fn item_width(&self, index: usize) -> f32 {
        self.item_widths
            .get(index)
            .copied()
            .unwrap_or_else(|| self.widgets[index].size())
    }

    pub fn hit_test(&self, local: (f64, f64)) -> (bool, Option<usize>) {
        let Some(rect) = self.rect() else {
            return (false, None);
        };
        let px = local.0 as f32;
        let py = local.1 as f32;

        if py < rect.top() || py > rect.bottom() || px < rect.left() || px > rect.right() {
            return (false, None);
        }

        let mut current_x = rect.left() + size::padding();
        for (idx, widget) in self.widgets.iter().enumerate() {
            let w = self.item_width(idx);
            let right = current_x + w;
            if px >= current_x && px <= right {
                return if widget.is_button() {
                    (true, Some(idx))
                } else {
                    (true, None)
                };
            }
            current_x += w + widget.trailing_padding();
        }
        (true, None)
    }

    pub fn item_height(&self) -> f32 {
        self.size.1 * crate::config::get().settings_panel.item_height
    }

    fn widget_local_rect(&self, widget_idx: usize) -> Option<(f32, f32, f32, f32)> {
        let rect = self.rect()?;
        let h = self.size.1;
        let item_h = self.item_height();
        let item_y = rect.top() + (h - item_h) / 2.0;

        let mut current_x = rect.left() + size::padding();
        for (idx, widget) in self.widgets.iter().enumerate() {
            let w = self.item_width(idx);
            if idx == widget_idx {
                return Some((current_x, item_y, w, item_h));
            }
            current_x += w + widget.trailing_padding();
        }
        None
    }

    pub fn stepper_arrow_hit(&self, widget_idx: usize, local: (f64, f64)) -> Option<StepperArrow> {
        if !matches!(
            self.widgets.get(widget_idx),
            Some(SettingsWidget::Stepper { .. })
        ) {
            return None;
        }
        let (item_x, item_y, item_w, item_h) = self.widget_local_rect(widget_idx)?;

        let px = local.0 as f32;
        let py = local.1 as f32;

        let zone_left = item_x + item_w - crate::config::get().settings_panel.stepper_arrow_zone;
        if px < zone_left || px > item_x + item_w || py < item_y || py > item_y + item_h {
            return None;
        }

        let mid_y = item_y + item_h / 2.0;
        Some(if py < mid_y {
            StepperArrow::Up
        } else {
            StepperArrow::Down
        })
    }

    // ── editing input fields ─────────────────────────────────────────
    // wrapper around TextFieldGroup: same external signature, but with dirty flag management
    pub fn begin_edit(&mut self, widget_idx: usize, initial_text: String, cursor: CursorInit) {
        self.fields.begin_edit(widget_idx, initial_text, cursor);
        self.dirty = true;
    }

    pub fn commit_edit(&mut self) -> Option<(usize, String)> {
        let result = self.fields.commit_edit();
        if result.is_some() {
            self.dirty = true;
        }
        result
    }

    pub fn is_editing(&self) -> bool {
        self.fields.is_editing()
    }

    pub fn insert_char(&mut self, ch: char) -> bool {
        let inserted = self.fields.insert_char(ch, is_stepper_char);
        if inserted {
            self.dirty = true;
        }
        inserted
    }

    pub fn handle_key(&mut self, key: SpecialKey, ctrl: bool, shift: bool) -> (bool, bool) {
        let result = self.fields.handle_key(key, ctrl, shift, is_stepper_char);
        if result.0 {
            self.dirty = true;
        }
        result
    }

    pub fn sync_value(&mut self, idx: usize, text: String) {
        self.fields.sync_value(idx, text);
    }

    pub fn widget_text_x(&self, widget_idx: usize) -> Option<f32> {
        let rect = self.rect()?;
        let mut current_x = rect.left() + size::padding();
        for (idx, widget) in self.widgets.iter().enumerate() {
            if idx == widget_idx {
                return Some(current_x + size::padding());
            }
            current_x += self.item_width(idx) + widget.trailing_padding();
        }
        None
    }

    pub fn is_toggled(&self, idx: usize) -> bool {
        self.toggled.get(&idx).copied().unwrap_or(false)
    }
    pub fn set_toggled(&mut self, idx: usize, value: bool) {
        self.toggled.insert(idx, value);
        self.dirty = true;
    }
    pub fn toggle(&mut self, idx: usize) -> bool {
        let v = !self.is_toggled(idx);
        self.set_toggled(idx, v);
        v
    }

    /// Accumulate a fractional scroll `delta` (already in "steps", not raw
    /// pixels) for the given field and return how many whole steps have
    /// accumulated since the last call (may be negative). Switching fields
    /// discards the leftover from the previous one.
    ///
    /// Delegates to [`ScrollAccumulator`], see its docs for the two
    /// flood-prevention safeguards (rate limit + step cap)
    pub fn scroll_step(&mut self, widget_idx: usize, delta: f32) -> i32 {
        self.scroll.step(widget_idx, delta)
    }

    /// scroll reset. Call on any non-scroll user action
    /// (click, key press) so stale queued events don't trigger afterwards
    pub fn cancel_scroll(&mut self) {
        self.scroll.cancel();
    }
}

impl UiPanel for SettingsPanel {
    type Item = SettingsWidget;

    fn render_pos(&self) -> (f32, f32) {
        self.render_pos
    }
    fn size(&self) -> (f32, f32) {
        self.size
    }
    fn items(&self) -> &[Self::Item] {
        self.widgets
    }
    fn padding(&self) -> f32 {
        size::padding()
    }
    fn width(&self) -> f32 {
        self.padding() * 2.0
            + self
                .widgets
                .iter()
                .enumerate()
                .map(|(index, widget)| self.item_width(index) + widget.trailing_padding())
                .sum::<f32>()
    }
    fn monitor_idx(&self) -> usize {
        self.monitor_idx
    }
    fn set_dirty(&mut self) {
        self.dirty = true;
    }
    fn is_dirty(&self) -> bool {
        self.dirty
    }
    fn is_visible(&self) -> bool {
        self.visible
    }

    fn rect(&self) -> Option<Rect> {
        if !self.visible {
            return None;
        }
        let (x, y) = self.render_pos();
        let (w, h) = self.size();
        Rect::from_xywh(x, y, w, h)
    }
}

impl HoverablePanel for SettingsPanel {
    type Hover = (Option<usize>, Option<(usize, StepperArrow)>);

    fn hovered(&self) -> Self::Hover {
        (self.hovered, self.hovered_arrow)
    }
    fn set_hovered(&mut self, hover: Self::Hover) {
        self.hovered = hover.0;
        self.hovered_arrow = hover.1;
    }
}

// ── Placement ─────────────────────────────────────────

pub fn compute_settings_placement(editor_state: &EditorState) -> ((f32, f32), usize) {
    let tb = &editor_state.toolbar;
    let available_width = editor_state.placements[tb.monitor_idx].size.0 as f32;
    let x = panel_x(
        tb.render_pos.0,
        editor_state.settings_panel.size.0,
        available_width,
    );
    if editor_state.sheet.is_some() {
        return ((x, tb.render_pos.1 + tb.size.1), tb.monitor_idx);
    }
    let panel_h = editor_state.settings_panel.size.1;
    let tb_h = tb.size.1;

    let target_y = tb.position.1;
    let margin = size::margin();
    let is_above = (target_y - panel_h - margin) >= 0.0;

    let render_y = tb.render_pos.1;

    let y = if is_above {
        render_y - panel_h - margin
    } else {
        render_y + tb_h + margin
    };

    ((x, y), tb.monitor_idx)
}

fn ellipsize(text: &str, width: f32, fonts: &mut FontSystem) -> String {
    let measure = |text: &str, fonts: &mut FontSystem| {
        crate::renderer::measure_line_width(text, crate::theme::font::label(), fonts)
    };
    if measure(text, fonts) <= width {
        return text.to_owned();
    }
    let mut result = String::new();
    if measure("…", fonts) > width {
        return result;
    }
    for ch in text.chars() {
        result.push(ch);
        if measure(&format!("{result}…"), fonts) > width {
            result.pop();
            break;
        }
    }
    result.push('…');
    result
}

/// Keep a panel that fits on the monitor within its horizontal bounds.
fn panel_x(x: f32, panel_width: f32, available_width: f32) -> f32 {
    x.clamp(0.0, (available_width - panel_width).max(0.0))
}

#[cfg(test)]
mod localization_tests {
    use super::*;

    #[test]
    fn widgets_receive_translated_text() {
        const CHILD: &str = "LUMINE_I18N_WIDGET_TEST";
        if std::env::var_os(CHILD).is_some() {
            crate::config::init(None, |config| config.general.language = "ru".into());
            crate::i18n::init();
            assert!(widgets_for_tool(Tool::Text).iter().any(|widget| matches!(
                widget,
                SettingsWidget::Toggle {
                    visual: ToggleVisual::Checkbox {
                        label: "Контур"
                    },
                    ..
                }
            )));
            assert!(OCR_WIDGETS.iter().any(|widget| matches!(
                widget,
                SettingsWidget::Label("Выделите другую область для распознавания")
            )));
            return;
        }
        let dir = std::env::temp_dir().join(format!("lumine-widget-i18n-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "ui::settings_panel::state::localization_tests::widgets_receive_translated_text",
            ])
            .env(CHILD, "1")
            .env("XDG_CONFIG_HOME", &dir)
            .status()
            .unwrap();
        std::fs::remove_dir_all(dir).unwrap();
        assert!(status.success());
    }

    #[test]
    fn placement_stays_within_monitor() {
        assert_eq!(panel_x(980.0, 320.0, 1200.0), 880.0);
        assert_eq!(panel_x(-15.0, 320.0, 1200.0), 0.0);
        assert_eq!(panel_x(30.0, 1400.0, 1200.0), 0.0);
    }

    #[test]
    fn long_button_and_checkbox_labels_fit_and_remain_clickable() {
        static WIDGETS: &[SettingsWidget] = &[
            SettingsWidget::LabeledAction {
                action: SettingsAction::OcrScanAll,
                svg: crate::ui::icons::OCR,
                label: "An exceptionally long translated button label that does not fit",
            },
            SettingsWidget::Toggle {
                visual: ToggleVisual::Checkbox {
                    label: "A very long translated checkbox label",
                },
                field: ToggleField::Fill,
            },
        ];
        let mut fonts = crate::fonts::bundled();
        let mut panel = SettingsPanel::new();
        panel.widgets = WIDGETS;
        panel.measure_items(&mut fonts);
        panel.fit_to_width(240.0, &mut fonts);
        panel.size.0 = panel.width();
        panel.visible = true;
        assert!(panel.width() <= 240.0);
        assert_ne!(
            panel.label_text(0, ""),
            "An exceptionally long translated button label that does not fit"
        );
        let first = size::padding() + panel.item_width(0) / 2.0;
        let second = size::padding()
            + panel.item_width(0)
            + WIDGETS[0].trailing_padding()
            + panel.item_width(1) / 2.0;
        assert_eq!(
            panel.hit_test((first as f64, (height() / 2.0) as f64)),
            (true, Some(0))
        );
        assert_eq!(
            panel.hit_test((second as f64, (height() / 2.0) as f64)),
            (true, Some(1))
        );
        panel.widgets = &WIDGETS[..1];
        panel.measure_items(&mut fonts);
        panel.fit_to_width(150.0, &mut fonts);
        assert!(panel.width() <= 150.0);
        assert!(panel.label_text(0, "").ends_with('…'));
        panel.widgets = &WIDGETS[1..];
        panel.measure_items(&mut fonts);
        panel.fit_to_width(120.0, &mut fonts);
        assert!(panel.width() <= 120.0);
        assert!(panel.label_text(0, "").ends_with('…'));
    }

    #[test]
    fn hints_are_shortened_before_button_text() {
        static WIDGETS: &[SettingsWidget] = &[
            SettingsWidget::Label("A very long informational hint which can be shortened"),
            SettingsWidget::LabeledAction {
                action: SettingsAction::OcrScanAll,
                svg: crate::ui::icons::OCR,
                label: "Scan all",
            },
        ];
        let mut fonts = crate::fonts::bundled();
        let mut panel = SettingsPanel::new();
        panel.widgets = WIDGETS;
        panel.measure_items(&mut fonts);
        let button_width = panel.item_width(1);
        let available = panel.width() - 70.0;
        panel.fit_to_width(available, &mut fonts);
        assert!(panel.label_text(0, "").ends_with('…'));
        assert_eq!(panel.item_width(1), button_width);
    }

    #[test]
    fn label_width_covers_shaped_text() {
        static WIDGETS: &[SettingsWidget] = &[
            SettingsWidget::Label("Выделите другую область для распознавания"),
            SettingsWidget::LabeledAction {
                action: SettingsAction::OcrScanAll,
                svg: crate::ui::icons::OCR,
                label: "Распознать всё",
            },
        ];
        let mut fonts = crate::fonts::bundled();
        let mut panel = SettingsPanel::new();
        panel.widgets = WIDGETS;
        panel.measure_items(&mut fonts);
        let cfg = &crate::config::get().settings_panel;
        let label_width = crate::renderer::measure_line_width(
            "Выделите другую область для распознавания",
            crate::theme::font::label(),
            &mut fonts,
        );
        assert!(panel.item_width(0) >= label_width + cfg.label_padding);
        panel.fit_to_width(250.0, &mut fonts);
        assert!(panel.width() <= 250.0);
        assert!(panel.label_text(0, "").ends_with('…'));
        // Re-measure to check the unbounded action width separately.
        panel.measure_items(&mut fonts);
        let action_width = crate::renderer::measure_line_width(
            "Распознать всё",
            crate::theme::font::label(),
            &mut fonts,
        );
        assert!(
            panel.item_width(1)
                >= action_width
                    + cfg.labeled_padding * 2.0
                    + cfg.labeled_icon_size
                    + cfg.labeled_gap
        );
    }
}
