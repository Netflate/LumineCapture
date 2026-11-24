use crate::interaction::ScrollAccumulator;
use tiny_skia::Rect;

pub struct SelectionState {
    pub zone: Option<Rect>,
    pub hover_level: usize,
    pub hover_stack: Vec<Rect>,
    pub hover_scroll: ScrollAccumulator<()>,
    pub hint: Option<Rect>,
    pub prev_hint_shown: Option<Rect>,
    pub prev_zone: Option<Rect>,
    pub active_handle: SelectionHandle,
    pub drag_origin: Option<(f64, f64)>,
    pub selection_at_drag_start: Option<Rect>,
    /// window's crop as it was when a gesture on it began
    /// undo gets it back
    pub crop_from: Option<Option<Rect>>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SelectionHandle {
    TopLeft,
    Top,
    TopRight,
    Left,
    Right,
    BottomLeft,
    Bottom,
    BottomRight,
    Move,
    None,
}

impl Default for SelectionState {
    fn default() -> Self {
        Self {
            zone: None,
            hover_level: 0,
            hover_stack: Vec::new(),
            hover_scroll: ScrollAccumulator::new(),
            hint: None,
            prev_hint_shown: None,
            prev_zone: None,
            active_handle: SelectionHandle::None,
            drag_origin: None,
            selection_at_drag_start: None,
            crop_from: None,
        }
    }
}

impl SelectionState {
    pub fn hover(&self) -> Option<Rect> {
        self.hover_stack.get(self.hover_level).copied()
    }

    pub fn set_drag(
        &mut self,
        handle: SelectionHandle,
        origin: Option<(f64, f64)>,
        zone: Option<Rect>,
    ) {
        self.active_handle = handle;
        self.drag_origin = origin;
        self.selection_at_drag_start = zone;
    }
}

pub struct SelectionEdges {
    pub left: bool,
    pub right: bool,
    pub top: bool,
    pub bottom: bool,
}
