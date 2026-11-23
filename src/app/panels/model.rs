// popover with list of model languages

use crate::editor::EditorState;
use crate::editor::dirty::apply_damage_rects;
use crate::ocr::models::{MODELS, ModelEvent, ModelStatus};
use crate::ui::model_popover::{ModelPopoverElement, ModelRow};
use crate::ui::panel::{UiPanel, emit_panel_damage, sync_panel_hover, sync_panel_rect};
use crate::ui::settings_panel::{SettingsAction, SettingsWidget};
use crate::ui::toast::ToastKind;

use super::settings::{compute_dropdown_placement, update_settings_panel};

pub fn update_model_popover(editor_state: &mut EditorState, dirty_mask: &mut u32) {
    let old_rect = editor_state.model_popover.rect();
    let old_monitor = editor_state.model_popover.monitor_idx;

    if editor_state.model_popover.is_visible() {
        let size = editor_state.model_popover.size;
        // list hangs from the left edge of the panel, not from its button
        let anchor = editor_state.settings_panel.render_pos.0;
        let (pos, monitor_idx) =
            compute_dropdown_placement(editor_state, size, crate::theme::size::margin(), anchor);
        editor_state.model_popover.position = pos;
        editor_state.model_popover.render_pos = pos;
        editor_state.model_popover.monitor_idx = monitor_idx;
    }

    let models = &editor_state.ocr.models;
    let no_model = models.installed_count() == 0;
    let rows = (0..MODELS.len()).map(|idx| ModelRow {
        status: models.status(idx),
        active: models.active() == Some(idx),
        size: models.download_size(idx),
        recommended: no_model && models.recommended() == idx,
    });
    let rows_changed = editor_state.model_popover.sync_rows(rows);

    sync_panel_rect(
        &mut editor_state.model_popover,
        old_rect,
        old_monitor,
        rows_changed,
        &mut editor_state.damage_rects,
        dirty_mask,
    );

    if editor_state.model_popover.rect().is_some() {
        let hovered = editor_state
            .model_popover
            .element_at(editor_state.input.pointer.local);
        sync_panel_hover(
            &mut editor_state.model_popover,
            hovered,
            &mut editor_state.damage_rects,
            dirty_mask,
        );
    }

    sync_languages_button(editor_state, dirty_mask);
}

fn sync_languages_button(editor_state: &mut EditorState, dirty_mask: &mut u32) {
    let panel = &mut editor_state.settings_panel;
    let Some(idx) = panel.widgets.iter().position(|w| {
        matches!(
            w,
            SettingsWidget::Action {
                action: SettingsAction::OcrLanguages,
                ..
            }
        )
    }) else {
        return;
    };

    let selected = if editor_state.model_popover.open {
        Some(idx)
    } else {
        panel.selected.filter(|&s| s != idx)
    };
    if panel.selected == selected {
        return;
    }
    panel.selected = selected;
    panel.dirty = true;
    if let Some(rect) = panel.rect() {
        emit_panel_damage(
            rect,
            panel.monitor_idx,
            &mut editor_state.damage_rects,
            dirty_mask,
        );
    }
}

pub fn toggle_model_popover(editor_state: &mut EditorState, dirty_mask: &mut u32) {
    editor_state.model_popover.open = !editor_state.model_popover.open;
    if editor_state.model_popover.open {
        let active = editor_state.ocr.models.active().unwrap_or(0) as f32;
        let cfg = crate::ui::model_popover::cfg();
        let top = active * cfg.row_height;
        let bottom = top + cfg.row_height;
        let viewport = cfg.visible_rows.min(MODELS.len() as f32) * cfg.row_height;
        if top < editor_state.model_popover.scroll {
            editor_state.model_popover.scroll = top;
        } else if bottom > editor_state.model_popover.scroll + viewport {
            editor_state.model_popover.scroll = bottom - viewport;
        }
    }
    update_model_popover(editor_state, dirty_mask);
}

pub fn scroll_model_popover(
    editor_state: &mut EditorState,
    delta: f32,
    wheel: Option<f32>,
    dirty_mask: &mut u32,
) -> bool {
    if !editor_state.model_popover.open
        || !editor_state
            .model_popover
            .hit_test(editor_state.input.pointer.local)
    {
        return false;
    }
    let cfg = crate::ui::model_popover::cfg();
    let rows = MODELS.len() as f32;
    let viewport = cfg.visible_rows.min(rows) * cfg.row_height;
    let max_scroll = (rows * cfg.row_height - viewport).max(0.0);
    let amount = wheel.map_or(delta, |clicks| clicks * cfg.row_height);
    let old = editor_state.model_popover.scroll;
    editor_state.model_popover.scroll = (old - amount).clamp(0.0, max_scroll);
    let changed = old != editor_state.model_popover.scroll;
    if changed {
        editor_state.model_popover.dirty = true;
        if let Some(rect) = editor_state.model_popover.rect() {
            crate::ui::panel::emit_panel_damage(
                rect,
                editor_state.model_popover.monitor_idx,
                &mut editor_state.damage_rects,
                dirty_mask,
            );
        }
    }
    true
}

pub fn close_model_popover(editor_state: &mut EditorState, dirty_mask: &mut u32) {
    editor_state.model_popover.open = false;
    update_model_popover(editor_state, dirty_mask);
}

pub fn handle_model_popover_click(editor_state: &mut EditorState, dirty_mask: &mut u32) {
    let Some(element) = editor_state
        .model_popover
        .element_at(editor_state.input.pointer.local)
    else {
        return;
    };
    let (idx, on_button) = match element {
        ModelPopoverElement::Row(idx) => (idx, false),
        ModelPopoverElement::Button(idx) => (idx, true),
    };
    let is_active = editor_state.ocr.models.active() == Some(idx);

    match editor_state.ocr.models.status(idx) {
        ModelStatus::Installed if !on_button => {
            crate::tools::ocr::use_model(editor_state, idx, dirty_mask)
        }
        ModelStatus::Installed if !is_active => editor_state.ocr.models.remove(idx),
        ModelStatus::Missing | ModelStatus::Failed => {
            editor_state.toasts.dismiss(ToastKind::OcrDownloadFailed);
            editor_state.ocr.models.download(idx);
        }
        ModelStatus::Queued | ModelStatus::Downloading(_) if on_button => {
            crate::tools::ocr::cancel_model_download(editor_state, idx)
        }
        _ => {}
    }

    update_settings_panel(editor_state, dirty_mask);
    update_model_popover(editor_state, dirty_mask);
}

/// once per iteration takes the download progress and updates everything that use it
pub fn tick_model_downloads(editor_state: &mut EditorState, dirty_mask: &mut u32) {
    let events = editor_state.ocr.models.poll();
    if events.is_empty() {
        return;
    }

    for event in events {
        match event {
            ModelEvent::Progress => {}
            ModelEvent::Ready(idx) => crate::tools::ocr::model_ready(editor_state, idx, dirty_mask),
            ModelEvent::Failed(idx, e) => crate::tools::ocr::model_failed(editor_state, idx, &e),
        }
    }

    update_settings_panel(editor_state, dirty_mask);
    if editor_state.model_popover.is_visible() {
        update_model_popover(editor_state, dirty_mask);
    }
    apply_damage_rects(editor_state, dirty_mask);
}
