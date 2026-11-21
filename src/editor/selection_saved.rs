use serde::{Deserialize, Serialize};
use tiny_skia::Rect;

use crate::types::Placement;

#[derive(Serialize, Deserialize)]
struct Saved {
    zone: [f32; 4],
    placements: Vec<Fingerprint>,
}

#[derive(Serialize, Deserialize, PartialEq)]
struct Fingerprint {
    position: (i32, i32),
    size: (i32, i32),
    scale: f32,
}

fn fingerprint(placements: &[Placement]) -> Vec<Fingerprint> {
    placements
        .iter()
        .map(|p| Fingerprint {
            position: p.position,
            size: p.size,
            scale: p.scale,
        })
        .collect()
}

pub fn matching(text: &str, placements: &[Placement], workspace: Option<Rect>) -> Option<Rect> {
    let saved: Saved = toml::from_str(text).ok()?;
    if saved.placements != fingerprint(placements) {
        return None;
    }
    let [l, t, r, b] = saved.zone;
    let zone = Rect::from_ltrb(l, t, r, b)?;
    workspace?.intersect(&zone)?;
    Some(zone)
}

fn path() -> Option<std::path::PathBuf> {
    Some(
        dirs::state_dir()?
            .join("LumineCapture")
            .join("selection.toml"),
    )
}

pub fn load(placements: &[Placement], workspace: Option<Rect>) -> Option<Rect> {
    let path = path()?;
    let text = std::fs::read_to_string(&path).ok()?;
    let result = matching(&text, placements, workspace);
    if result.is_none() {
        log::debug!("selection state: saved region does not match current workspace");
    }
    result
}

pub fn save(zone: Rect, placements: &[Placement]) {
    let Some(path) = path() else { return };
    let saved = Saved {
        zone: [zone.left(), zone.top(), zone.right(), zone.bottom()],
        placements: fingerprint(placements),
    };
    let Ok(text) = toml::to_string(&saved) else {
        return;
    };
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let tmp = path.with_extension(format!("toml.{}.tmp", std::process::id()));
    if std::fs::write(&tmp, text).is_ok() && std::fs::rename(&tmp, &path).is_err() {
        let _ = std::fs::remove_file(tmp);
    }
}
