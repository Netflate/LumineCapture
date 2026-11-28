use std::cmp::Reverse;
use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use serde::Deserialize;
use serde::de::DeserializeOwned;
use tiny_skia::Rect;

use super::{Found, Snapshot};

#[derive(Deserialize)]
struct NiriWindow {
    workspace_id: Option<u64>,
    is_floating: bool,
    is_focused: bool,
    #[serde(default)]
    focus_timestamp: Option<NiriFocusTimestamp>,
    layout: NiriLayout,
}

#[derive(Clone, Copy, Deserialize, Eq, Ord, PartialEq, PartialOrd)]
struct NiriFocusTimestamp {
    secs: u64,
    nanos: u32,
}

#[derive(Deserialize)]
struct NiriLayout {
    tile_pos_in_workspace_view: Option<(f64, f64)>,
    window_offset_in_tile: (f64, f64),
    window_size: (i32, i32),
}

#[derive(Deserialize)]
struct NiriWorkspace {
    id: u64,
    output: Option<String>,
    is_active: bool,
}

#[derive(Deserialize)]
struct NiriOutput {
    logical: Option<NiriLogical>,
}

#[derive(Deserialize)]
struct NiriLogical {
    x: i32,
    y: i32,
    width: u32,
    height: u32,
}

#[derive(Deserialize)]
struct HyprClient {
    at: (i32, i32),
    size: (i32, i32),
    mapped: bool,
    hidden: bool,
    fullscreen: u8,
    floating: bool,
    #[serde(rename = "focusHistoryID")]
    focus_history_id: i64,
    workspace: HyprWorkspace,
}

#[derive(Deserialize)]
struct HyprWorkspace {
    #[serde(default)]
    id: i64,
}

#[derive(Deserialize)]
struct HyprMonitor {
    #[serde(rename = "activeWorkspace")]
    active_workspace: HyprWorkspace,
    #[serde(rename = "specialWorkspace")]
    special_workspace: HyprWorkspace,
}

#[derive(Deserialize)]
struct SwayNode {
    #[serde(default)]
    id: i64,
    name: Option<String>,
    #[serde(default)]
    layout: String,
    #[serde(default)]
    focus: Vec<i64>,
    #[serde(default)]
    fullscreen_mode: i32,
    rect: SwayRect,
    #[serde(default)]
    nodes: Vec<SwayNode>,
    #[serde(default)]
    floating_nodes: Vec<SwayNode>,
    pid: Option<i32>,
}

#[derive(Deserialize)]
struct SwayRect {
    x: i32,
    y: i32,
    width: i32,
    height: i32,
}

pub fn find(_snapshot: &Snapshot, stop: &AtomicBool) -> Option<Found> {
    if crate::backend::desktop_is("KDE") {
        query_windows("KWin", super::kwin::query(stop))
    } else if crate::backend::desktop_is("GNOME") {
        query_windows("GNOME", gnome_query(stop))
    } else if crate::backend::desktop_is("COSMIC") {
        super::cosmic::query(stop)
    } else if let Some(socket) = std::env::var_os("NIRI_SOCKET") {
        niri_windows(&socket.to_string_lossy(), stop)
    } else if let Some(signature) = std::env::var_os("HYPRLAND_INSTANCE_SIGNATURE") {
        hyprland(&signature.to_string_lossy(), stop)
    } else if let Some(socket) = std::env::var_os("SWAYSOCK") {
        sway(&socket.to_string_lossy(), stop)
    } else {
        None
    }
}

fn query_windows(
    label: &str,
    future: impl Future<Output = zbus::Result<Option<Vec<Rect>>>>,
) -> Option<Found> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .ok()?;
    match runtime.block_on(future) {
        Ok(Some(rects)) => Some(Found::windows(rects)),
        Ok(None) => None,
        Err(error) => {
            log::debug!("{label} window query failed: {error}");
            None
        }
    }
}

async fn gnome_query(stop: &AtomicBool) -> zbus::Result<Option<Vec<Rect>>> {
    if stopped(stop) {
        return Ok(None);
    }
    let conn = zbus::connection::Builder::session()?
        .method_timeout(Duration::from_secs(1))
        .build()
        .await?;
    Ok(Some(
        crate::backend::gnome::windows(&conn)
            .await?
            .into_iter()
            .filter_map(|(x, y, w, h)| Rect::from_xywh(x as f32, y as f32, w as f32, h as f32))
            .collect(),
    ))
}

fn niri_windows(socket: &str, stop: &AtomicBool) -> Option<Found> {
    let mut windows = ask::<Vec<NiriWindow>>(socket, b"\"Windows\"\n", "/Ok/Windows", stop)?;
    windows.sort_by_key(|w| (!w.is_floating, !w.is_focused, Reverse(w.focus_timestamp)));
    let workspaces =
        ask::<Vec<NiriWorkspace>>(socket, b"\"Workspaces\"\n", "/Ok/Workspaces", stop)?;
    let outputs = ask::<std::collections::HashMap<String, NiriOutput>>(
        socket,
        b"\"Outputs\"\n",
        "/Ok/Outputs",
        stop,
    )?;
    let active: Vec<_> = workspaces.iter().filter(|w| w.is_active).collect();
    let mut rects = Vec::new();
    for window in windows {
        let Some(pos) = window.layout.tile_pos_in_workspace_view else {
            continue;
        };
        let Some(workspace) = active.iter().find(|w| Some(w.id) == window.workspace_id) else {
            continue;
        };
        let Some(output) = workspace.output.as_ref().and_then(|name| outputs.get(name)) else {
            continue;
        };
        let Some(logical) = &output.logical else {
            continue;
        };
        let Some(output_rect) = Rect::from_xywh(
            logical.x as f32,
            logical.y as f32,
            logical.width as f32,
            logical.height as f32,
        ) else {
            continue;
        };
        let x = logical.x as f64 + pos.0 + window.layout.window_offset_in_tile.0;
        let y = logical.y as f64 + pos.1 + window.layout.window_offset_in_tile.1;
        if let Some(rect) = Rect::from_xywh(
            x as f32,
            y as f32,
            window.layout.window_size.0 as f32,
            window.layout.window_size.1 as f32,
        )
        .and_then(|rect| rect.intersect(&output_rect))
        {
            rects.push(rect);
        }
    }
    Some(Found::windows(rects))
}

pub(crate) fn ask<T: DeserializeOwned>(
    socket: &str,
    message: &[u8],
    answer: &str,
    stop: &AtomicBool,
) -> Option<T> {
    if stopped(stop) {
        return None;
    }
    let result = (|| {
        let mut stream = UnixStream::connect(socket)?;
        set_timeouts(&stream)?;
        stream.write_all(message)?;
        let response = if message.starts_with(b"i3-ipc") {
            let mut header = [0; 14];
            stream.read_exact(&mut header)?;
            let length = u32::from_ne_bytes([header[6], header[7], header[8], header[9]]) as usize;
            let mut response = vec![0; length];
            stream.read_exact(&mut response)?;
            response
        } else {
            stream.shutdown(std::net::Shutdown::Write)?;
            let mut response = Vec::new();
            stream.read_to_end(&mut response)?;
            response
        };
        let mut value: serde_json::Value =
            serde_json::from_slice(&response).map_err(std::io::Error::other)?;
        let answer = value
            .pointer_mut(answer)
            .map(serde_json::Value::take)
            .unwrap_or_default();
        serde_json::from_value(answer).map_err(std::io::Error::other)
    })();
    match result {
        Ok(value) => Some(value),
        Err(error) => {
            log::debug!("window request to {socket} failed: {error}");
            None
        }
    }
}

fn hyprland(signature: &str, stop: &AtomicBool) -> Option<Found> {
    let runtime = std::env::var("XDG_RUNTIME_DIR").ok()?;
    let base = format!("{runtime}/hypr/{signature}/.socket.sock");
    let mut clients = ask::<Vec<HyprClient>>(&base, b"j/clients", "", stop)?;
    clients.sort_by_key(|c| (c.fullscreen & 2 == 0, !c.floating, c.focus_history_id));
    let monitors = ask::<Vec<HyprMonitor>>(&base, b"j/monitors", "", stop)?;
    let mut workspaces = Vec::new();
    for monitor in monitors {
        if monitor.active_workspace.id != 0 {
            workspaces.push(monitor.active_workspace.id);
        }
        if monitor.special_workspace.id != 0 {
            workspaces.push(monitor.special_workspace.id);
        }
    }
    let rects = clients
        .into_iter()
        .filter(|c| c.mapped && !c.hidden && workspaces.contains(&c.workspace.id))
        .filter_map(|c| {
            Rect::from_xywh(
                c.at.0 as f32,
                c.at.1 as f32,
                c.size.0 as f32,
                c.size.1 as f32,
            )
        })
        .collect();
    Some(Found::windows(rects))
}

fn sway(socket: &str, stop: &AtomicBool) -> Option<Found> {
    let request = [
        b"i3-ipc".as_slice(),
        &0u32.to_ne_bytes(),
        &4u32.to_ne_bytes(),
    ]
    .concat();
    let tree = ask::<SwayNode>(socket, &request, "", stop)?;
    fn walk(node: &SwayNode, rects: &mut Vec<Rect>) {
        let ours = |node: &SwayNode| node.pid == Some(std::process::id() as i32);
        if node.layout == "output" && node.name.as_deref() == Some("__i3") {
            return;
        }
        for child in node.floating_nodes.iter().rev() {
            walk(child, rects);
        }
        if matches!(node.layout.as_str(), "output" | "tabbed" | "stacked") {
            if let Some(child) = node
                .focus
                .iter()
                .find_map(|id| (node.nodes.iter()).find(|child| child.id == *id && !ours(child)))
            {
                walk(child, rects);
            }
        } else {
            for child in &node.nodes {
                walk(child, rects);
            }
        }
        if node.pid.is_some()
            && !ours(node)
            && let Some(rect) = Rect::from_xywh(
                node.rect.x as f32,
                node.rect.y as f32,
                node.rect.width as f32,
                node.rect.height as f32,
            )
        {
            if node.fullscreen_mode > 0 {
                rects.insert(0, rect);
            } else {
                rects.push(rect);
            }
        }
    }
    let mut rects = Vec::new();
    walk(&tree, &mut rects);
    Some(Found::windows(rects))
}

fn set_timeouts(stream: &UnixStream) -> std::io::Result<()> {
    let timeout = Some(Duration::from_millis(500));
    stream.set_read_timeout(timeout)?;
    stream.set_write_timeout(timeout)
}

fn stopped(stop: &AtomicBool) -> bool {
    stop.load(Ordering::Relaxed)
}
