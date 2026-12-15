use tiny_skia::{Pixmap, Rect};

use crate::ocr::models::{MODELS, ModelStatus};
use crate::renderer::Painter;
use crate::renderer::text::TextStyle;
use crate::theme::{Rgba, color, font, radius, stroke};
use crate::ui::icons;
use crate::ui::model_popover::{
    ModelPopover, ModelPopoverElement, ModelRow, button_geom, cfg, list_viewport, note_font_size,
    row_geom,
};
use crate::ui::panel::UiPanel;

const TITLE: &str = crate::i18n::keys::MODELS_TITLE;
const TITLE_ENGLISH: &str = crate::i18n::keys::MODELS_ENGLISH_INCLUDED;
const TITLE_NO_MODEL: &str = crate::i18n::keys::MODELS_CHOOSE;
const RECOMMENDED: &str = crate::i18n::keys::MODELS_RECOMMENDED;

pub fn draw_model_popover(p: &mut Painter, popover: &mut ModelPopover) {
    let Some(rect) = popover.rect() else {
        return;
    };

    let mut cache = popover.pixmap.take();
    p.panel(
        &mut cache,
        (rect.left(), rect.top()),
        popover.size,
        popover.opacity,
        true,
        |p| draw_content(p, popover),
    );
    popover.pixmap = cache;
}

fn draw_content(p: &mut Painter, popover: &ModelPopover) {
    let picker_cfg = cfg();
    let (w, h) = popover.size;
    if let Some(bg) = Rect::from_xywh(0.0, 0.0, w, h) {
        p.fill_rounded(bg, radius::panel(), picker_cfg.background.get());
    }

    let title_x = picker_cfg.padding + picker_cfg.row_padding;
    let title_w = picker_cfg.width - title_x * 2.0;
    let no_model = popover
        .rows
        .iter()
        .all(|row| row.status != ModelStatus::Installed);
    let parts: &[(&str, Rgba, f32)] = if no_model {
        &[(
            crate::i18n::tr(TITLE_NO_MODEL),
            color::active(),
            font::label(),
        )]
    } else {
        &[
            (crate::i18n::tr(TITLE), color::muted(), note_font_size()),
            (
                crate::i18n::tr(TITLE_ENGLISH),
                color::active(),
                note_font_size(),
            ),
        ]
    };
    let mut x = title_x;
    for &(text, text_color, size) in parts {
        if let Some(rect) = Rect::from_xywh(
            x,
            picker_cfg.padding,
            (title_x + title_w - x).max(1.0),
            picker_cfg.title_height,
        ) {
            p.text(rect, text, TextStyle::new(size, text_color.color()));
        }
        // title_gap: between the title's dot and its highlighted part
        x += p.measure(text, size) + picker_cfg.title_gap;
    }

    let Some(viewport) = list_viewport() else {
        return;
    };
    let scale = p.scale();
    let vw = (viewport.width() * scale).ceil().max(1.0) as u32;
    let vh = (viewport.height() * scale).ceil().max(1.0) as u32;
    let Some(mut clipped) = Pixmap::new(vw, vh) else {
        return;
    };
    {
        let mut list = p
            .sub(&mut clipped)
            .with_origin((viewport.left(), viewport.top()));
        for (idx, row) in popover.rows.iter().enumerate() {
            draw_row(&mut list, idx, *row, popover.hovered, popover.scroll);
        }
    }
    p.draw_pixmap(
        (viewport.left() * scale).round() as i32,
        (viewport.top() * scale).round() as i32,
        &clipped,
    );

    let full = picker_cfg.row_height * MODELS.len() as f32;
    if full > viewport.height() {
        let thumb_h = (viewport.height() * viewport.height() / full).max(12.0);
        let track = (viewport.height() - thumb_h).max(0.0);
        let max_scroll = full - viewport.height();
        let thumb_y = viewport.top() + track * popover.scroll / max_scroll;
        if let Some(thumb) = Rect::from_xywh(
            picker_cfg.width - picker_cfg.padding - 2.0,
            thumb_y,
            2.0,
            thumb_h,
        ) {
            p.fill_rounded(thumb, 1.0, color::foreground().with_alpha(90).color());
        }
    }
}

fn draw_row(
    p: &mut Painter,
    idx: usize,
    row: ModelRow,
    hovered: Option<ModelPopoverElement>,
    scroll: f32,
) {
    let (Some(rect), Some(button), Some(model)) = (
        row_geom((0.0, 0.0), idx, scroll),
        button_geom((0.0, 0.0), idx, scroll),
        MODELS.get(idx),
    ) else {
        return;
    };
    let cfg = cfg();
    let row_hovered = hovered == Some(ModelPopoverElement::Row(idx));
    let button_hovered = hovered == Some(ModelPopoverElement::Button(idx));

    let row_selected = row.active || row.recommended;
    if row_hovered || row_selected {
        p.item_border(
            rect.left(),
            rect.top(),
            rect.width(),
            rect.height(),
            radius::item(),
            stroke::border(),
            row_hovered,
            row_selected,
        );
    }

    let left = rect.left() + cfg.row_padding;
    let text_w = (button.left() - cfg.status_width - left).max(0.0);

    let name_color = if row.active {
        color::active()
    } else {
        color::foreground()
    };
    if let Some(name_rect) =
        Rect::from_xywh(left, rect.top() + cfg.name_top, text_w, cfg.name_height)
    {
        p.text(
            name_rect,
            crate::i18n::tr(model.name_key),
            TextStyle::new(font::label(), name_color.color()),
        );
    }

    match row.status {
        ModelStatus::Queued => p.progress_bar(left, rect.top() + cfg.bar_top, text_w, 0),
        ModelStatus::Downloading(percent) => {
            p.progress_bar(left, rect.top() + cfg.bar_top, text_w, percent)
        }
        _ => {
            if let Some(note_rect) =
                Rect::from_xywh(left, rect.top() + cfg.note_top, text_w, cfg.note_height)
            {
                let (note, note_color) = if row.recommended {
                    (crate::i18n::tr(RECOMMENDED), color::active())
                } else {
                    (crate::i18n::tr(model.note_key), color::muted())
                };
                p.text(
                    note_rect,
                    note,
                    TextStyle::new(note_font_size(), note_color.color()),
                );
            }
        }
    }

    let status_text = match row.status {
        ModelStatus::Missing => size_label(row.size),
        ModelStatus::Queued => crate::i18n::tr(crate::i18n::keys::GENERAL_WAITING).to_string(),
        ModelStatus::Downloading(percent) => format!("{percent}%"),
        ModelStatus::Failed => crate::i18n::tr(crate::i18n::keys::GENERAL_FAILED).to_string(),
        ModelStatus::Installed => String::new(),
    };
    if let Some(status_rect) = Rect::from_xywh(
        button.left() - cfg.status_width,
        rect.top(),
        cfg.status_width,
        cfg.row_height,
    ) {
        p.text(
            status_rect,
            &status_text,
            TextStyle::new(note_font_size(), color::muted().color()).center(),
        );
    }

    let checked = row.active && row.status == ModelStatus::Installed;
    let icon = match row.status {
        ModelStatus::Missing => icons::DOWNLOAD,
        ModelStatus::Failed => icons::RETRY,
        ModelStatus::Queued | ModelStatus::Downloading(_) => icons::CLOSE,
        ModelStatus::Installed if checked => icons::CHECK,
        ModelStatus::Installed if row_hovered || button_hovered => icons::TRASH,
        ModelStatus::Installed => return,
    };

    if !checked && button_hovered {
        p.item_border(
            button.left(),
            button.top(),
            cfg.button_size,
            cfg.button_size,
            radius::item(),
            stroke::border(),
            true,
            false,
        );
    }
    let tint = if checked {
        color::active()
    } else if button_hovered {
        color::hover()
    } else {
        color::foreground()
    };
    p.icon(
        icon,
        cfg.icon_size,
        button.left() + (cfg.button_size - cfg.icon_size) / 2.0,
        button.top() + (cfg.button_size - cfg.icon_size) / 2.0,
        tint.usvg(),
    );
}

fn size_label(bytes: u64) -> String {
    format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
}
