// Picking a region with instead of manual selection: whatever lies under the pointer
// (the remembered region, windows) is highlighted, the wheel steps from the smallest one
// to the bigger ones around it, and a click or Enter takes the highlighted one.

use tiny_skia::Rect;

use crate::editor::dirty::{apply_damage_rects, expand_rect};
use crate::editor::{DamageZone, EditorState};
use crate::types::Mode;

pub(crate) fn tiny(zone: Option<Rect>) -> bool {
    zone.is_none_or(|zone| zone.width() < 5.0 && zone.height() < 5.0)
}

pub(crate) fn tiny_fresh_drag(state: &EditorState) -> bool {
    state.input.mouse_down && state.input.drag_start.is_some() && tiny(state.selection.zone)
}

pub(crate) fn render_zone(state: &EditorState) -> Option<Rect> {
    if tiny_fresh_drag(state) {
        state.selection.hover()
    } else {
        state.selection.zone.or_else(|| state.selection.hover())
    }
}

fn stack(state: &EditorState) -> Vec<Rect> {
    let Some(bounds) = state.workspace() else {
        return Vec::new();
    };
    let mut stack: Vec<_> = std::iter::once(super::shown_hint(state))
        .flatten()
        .chain(state.windows.iter().copied())
        .filter_map(|rect| rect.intersect(&bounds))
        .filter(|rect| crate::ui::window_controls::contains(*rect, state.input.pointer.global))
        .collect();
    // compositors don't tell which window is above another, so the smallest one
    // under the pointer goes first: it's usually the one aimed at
    stack.sort_by(|a, b| (a.width() * a.height()).total_cmp(&(b.width() * b.height())));
    stack.dedup();
    stack
}

pub(crate) fn damage(state: &mut EditorState, old: Option<Rect>, new: Option<Rect>) {
    let pad = (crate::config::get().selection.border_width * 2.0 + 4.0).max(8.0);
    for rect in [old, new].into_iter().flatten() {
        if let Some(rect) = expand_rect(&rect, pad) {
            state.damage_rects.push(DamageZone::Global(rect));
        }
    }
}

fn set_hover(state: &mut EditorState, old: Option<Rect>, dirty_mask: &mut u32) {
    let new = state.selection.hover();
    if old != new {
        damage(state, old, new);
        apply_damage_rects(state, dirty_mask);
    }
}

pub(crate) fn update(state: &mut EditorState, dirty_mask: &mut u32) {
    if state.input.hovering && tiny_fresh_drag(state) {
        return;
    }
    let active = state.selection.zone.is_none()
        && !state.input.mouse_down
        && state.sheet.is_none()
        && state.scroll.is_none()
        && state.mode != Mode::Pick
        && state.selected_tool == crate::tools::Tool::Selection
        && state.input.hovering
        && super::input::ui_none(state);
    let stack = if active { stack(state) } else { Vec::new() };
    let old = state.selection.hover();
    if stack != state.selection.hover_stack {
        state.selection.hover_level = 0;
        state.selection.hover_stack = stack;
        state.selection.hover_scroll.cancel();
    }
    set_hover(state, old, dirty_mask);
}

pub(crate) fn wheel(
    state: &mut EditorState,
    delta_y: f32,
    wheel: Option<(f32, f32)>,
    dirty_mask: &mut u32,
) -> bool {
    // if nothing to choose, the whell changes the tool width as usual
    if state.selection.hover().is_none()
        || state.selection.hover_stack.len() <= 1
        || !super::input::ui_none(state)
    {
        return false;
    }
    let delta = wheel
        .map(|(_, y)| -y)
        .unwrap_or_else(|| -delta_y / crate::config::get().input.scroll_step_pixels);
    let steps = state.selection.hover_scroll.step((), delta);
    let old = state.selection.hover();
    let max = state.selection.hover_stack.len() - 1;
    state.selection.hover_level =
        (state.selection.hover_level as i32 + steps).clamp(0, max as i32) as usize;
    set_hover(state, old, dirty_mask);
    true
}
