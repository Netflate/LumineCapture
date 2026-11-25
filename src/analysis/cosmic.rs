// Searching windows on screen
// and capture active window (-w)
use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use smithay_client_toolkit as sctk;
use smithay_client_toolkit::output::{OutputHandler, OutputState};
use tiny_skia::Rect;
use wayland_client::globals::registry_queue_init;
use wayland_client::protocol::wl_output;
use wayland_client::{Connection, Dispatch, QueueHandle, WEnum};
use wayland_protocols::ext::foreign_toplevel_list::v1::client::{
    ext_foreign_toplevel_handle_v1, ext_foreign_toplevel_list_v1,
};
use wayland_protocols::ext::workspace::v1::client::{
    ext_workspace_group_handle_v1, ext_workspace_handle_v1, ext_workspace_manager_v1,
};

// ==== Dragged along stuff, we don't really need: bindings generated from vendored XML ====
// The cosmic-protocols crate is GPL-3.0-only, but the XML files themselves have a permissive
// notice, so we just copy them as is into protocols/ and generate the code here.
// From toplevel-info we only need get_cosmic_toplevel plus state, geometry and
// ext_workspace_enter/leave, the rest is old deprecated v1 stuff.
//
// But the whole cosmic-workspace file is dead weight: it's only here because the deprecated
// workspace_enter/leave events point at its zcosmic_workspace_handle_v1. And we can't just
// delete those events, opcodes are positions in the XML, so everything after them would shift.
#[allow(unused_imports)]
mod cosmic_protocol {
    pub mod __interfaces {
        mod workspace {
            use wayland_client::backend as wayland_backend;
            use wayland_client::protocol::__interfaces::*;
            use wayland_protocols::ext::workspace::v1::client::__interfaces::*;
            wayland_scanner::generate_interfaces!("protocols/cosmic-workspace-unstable-v1.xml");
        }
        mod toplevel {
            use super::workspace::*;
            use wayland_client::backend as wayland_backend;
            use wayland_client::protocol::__interfaces::*;
            use wayland_protocols::ext::foreign_toplevel_list::v1::client::__interfaces::*;
            use wayland_protocols::ext::workspace::v1::client::__interfaces::*;
            wayland_scanner::generate_interfaces!("protocols/cosmic-toplevel-info-unstable-v1.xml");
        }
        pub use toplevel::*;
        pub use workspace::*;
    }
    pub mod client {
        use super::__interfaces::*;
        use wayland_client;
        use wayland_client::protocol::*;
        use wayland_protocols::ext::foreign_toplevel_list::v1::client::*;
        use wayland_protocols::ext::workspace::v1::client::*;
        mod workspace {
            use super::super::__interfaces::*;
            use wayland_client;
            use wayland_client::protocol::*;
            use wayland_protocols::ext::workspace::v1::client::*;
            wayland_scanner::generate_client_code!("protocols/cosmic-workspace-unstable-v1.xml");
        }
        mod toplevel {
            use super::super::__interfaces::*;
            use super::workspace::zcosmic_workspace_handle_v1;
            use wayland_client;
            use wayland_client::protocol::*;
            use wayland_protocols::ext::foreign_toplevel_list::v1::client::*;
            use wayland_protocols::ext::workspace::v1::client::*;
            wayland_scanner::generate_client_code!(
                "protocols/cosmic-toplevel-info-unstable-v1.xml"
            );
        }
        pub use toplevel::*;
        pub use workspace::*;
    }
}

use cosmic_protocol::client::{zcosmic_toplevel_handle_v1, zcosmic_toplevel_info_v1};

// ==== Needed: what we collect ====
struct Window {
    foreign: ext_foreign_toplevel_handle_v1::ExtForeignToplevelHandleV1,
    app_id: String,
    states: Option<Vec<u32>>,
    geometries: Vec<(wl_output::WlOutput, i32, i32, i32, i32)>,
    workspaces: HashSet<ext_workspace_handle_v1::ExtWorkspaceHandleV1>,
    closed: bool,
}

struct State {
    outputs: OutputState,
    windows: Vec<Window>,
    workspaces: Vec<(ext_workspace_handle_v1::ExtWorkspaceHandleV1, bool)>,
}

// boilerplate
// OutputState is just for logical_position, since geometry comes relative to the output.
impl OutputHandler for State {
    fn output_state(&mut self) -> &mut OutputState {
        &mut self.outputs
    }
    fn new_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}
    fn update_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}
    fn output_destroyed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}
}

wayland_client::delegate_noop!(State: ignore ext_workspace_group_handle_v1::ExtWorkspaceGroupHandleV1);

impl Dispatch<zcosmic_toplevel_info_v1::ZcosmicToplevelInfoV1, (), State> for State {
    fn event(
        _: &mut State,
        _: &zcosmic_toplevel_info_v1::ZcosmicToplevelInfoV1,
        _: zcosmic_toplevel_info_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<State>,
    ) {
    }
    wayland_client::event_created_child!(State, zcosmic_toplevel_info_v1::ZcosmicToplevelInfoV1, [
        zcosmic_toplevel_info_v1::EVT_TOPLEVEL_OPCODE => (zcosmic_toplevel_handle_v1::ZcosmicToplevelHandleV1, 0usize)
    ]);
}

sctk::delegate_dispatch2!(State);

impl
    Dispatch<
        wayland_client::protocol::wl_registry::WlRegistry,
        wayland_client::globals::GlobalListContents,
    > for State
{
    fn event(
        _: &mut State,
        _: &wayland_client::protocol::wl_registry::WlRegistry,
        _: wayland_client::protocol::wl_registry::Event,
        _: &wayland_client::globals::GlobalListContents,
        _: &Connection,
        _: &QueueHandle<State>,
    ) {
    }
}

// ==== Needed: workspaces, windows and their COSMIC state ====
// workspace manager has to be bound and roundtripped before we ask for the COSMIC handles.
impl Dispatch<ext_workspace_manager_v1::ExtWorkspaceManagerV1, (), State> for State {
    fn event(
        state: &mut State,
        _: &ext_workspace_manager_v1::ExtWorkspaceManagerV1,
        event: ext_workspace_manager_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<State>,
    ) {
        if let ext_workspace_manager_v1::Event::Workspace { workspace } = event {
            state.workspaces.push((workspace, false));
        }
    }
    wayland_client::event_created_child!(State, ext_workspace_manager_v1::ExtWorkspaceManagerV1, [
        ext_workspace_manager_v1::EVT_WORKSPACE_GROUP_OPCODE => (ext_workspace_group_handle_v1::ExtWorkspaceGroupHandleV1, ()),
        ext_workspace_manager_v1::EVT_WORKSPACE_OPCODE => (ext_workspace_handle_v1::ExtWorkspaceHandleV1, ())
    ]);
}

impl Dispatch<ext_workspace_handle_v1::ExtWorkspaceHandleV1, (), State> for State {
    fn event(
        state: &mut State,
        proxy: &ext_workspace_handle_v1::ExtWorkspaceHandleV1,
        event: ext_workspace_handle_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<State>,
    ) {
        if let ext_workspace_handle_v1::Event::State { state: bytes } = event
            && let Some((_, active)) = state
                .workspaces
                .iter_mut()
                .find(|(handle, _)| handle == proxy)
        {
            *active = match bytes {
                WEnum::Value(value) => value.contains(ext_workspace_handle_v1::State::Active),
                WEnum::Unknown(_) => false,
            };
        }
    }
}

impl Dispatch<ext_foreign_toplevel_list_v1::ExtForeignToplevelListV1, (), State> for State {
    fn event(
        state: &mut State,
        _: &ext_foreign_toplevel_list_v1::ExtForeignToplevelListV1,
        event: ext_foreign_toplevel_list_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<State>,
    ) {
        if let ext_foreign_toplevel_list_v1::Event::Toplevel { toplevel } = event {
            state.windows.push(Window {
                foreign: toplevel,
                app_id: String::new(),
                states: None,
                geometries: Vec::new(),
                workspaces: HashSet::new(),
                closed: false,
            });
        }
    }
    wayland_client::event_created_child!(State, ext_foreign_toplevel_list_v1::ExtForeignToplevelListV1, [
        ext_foreign_toplevel_list_v1::EVT_TOPLEVEL_OPCODE => (ext_foreign_toplevel_handle_v1::ExtForeignToplevelHandleV1, ())
    ]);
}

impl Dispatch<ext_foreign_toplevel_handle_v1::ExtForeignToplevelHandleV1, (), State> for State {
    fn event(
        state: &mut State,
        proxy: &ext_foreign_toplevel_handle_v1::ExtForeignToplevelHandleV1,
        event: ext_foreign_toplevel_handle_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<State>,
    ) {
        if let Some(window) = state
            .windows
            .iter_mut()
            .find(|window| window.foreign == *proxy)
        {
            match event {
                ext_foreign_toplevel_handle_v1::Event::AppId { app_id } => window.app_id = app_id,
                ext_foreign_toplevel_handle_v1::Event::Closed => window.closed = true,
                _ => {}
            }
        }
    }
}

impl Dispatch<zcosmic_toplevel_handle_v1::ZcosmicToplevelHandleV1, usize, State> for State {
    fn event(
        state: &mut State,
        _: &zcosmic_toplevel_handle_v1::ZcosmicToplevelHandleV1,
        event: zcosmic_toplevel_handle_v1::Event,
        index: &usize,
        _: &Connection,
        _: &QueueHandle<State>,
    ) {
        if let Some(window) = state.windows.get_mut(*index) {
            match event {
                zcosmic_toplevel_handle_v1::Event::State { state: bytes } => {
                    window.states = Some(
                        bytes
                            .as_chunks::<4>()
                            .0
                            .iter()
                            .map(|b| u32::from_ne_bytes(*b))
                            .collect(),
                    )
                }
                zcosmic_toplevel_handle_v1::Event::Geometry {
                    output,
                    x,
                    y,
                    width,
                    height,
                } => window.geometries.push((output, x, y, width, height)),
                zcosmic_toplevel_handle_v1::Event::ExtWorkspaceEnter { workspace } => {
                    window.workspaces.insert(workspace);
                }
                zcosmic_toplevel_handle_v1::Event::ExtWorkspaceLeave { workspace } => {
                    window.workspaces.remove(&workspace);
                }
                _ => {}
            }
        }
    }
}

// ==== Needed: the query itself ====
pub(super) fn query(stop: &AtomicBool) -> Option<super::Found> {
    let result = query_inner(stop);
    if let Err(error) = &result {
        log::debug!("COSMIC window query failed: {error}");
    }
    result.ok().flatten()
}

fn enumerate(
    conn: &Connection,
    stop: &AtomicBool,
) -> Result<Option<State>, Box<dyn std::error::Error>> {
    let (globals, mut queue) = registry_queue_init(conn)?;
    let qh = queue.handle();
    let _workspace_manager =
        globals.bind::<ext_workspace_manager_v1::ExtWorkspaceManagerV1, _, _>(&qh, 1..=1, ())?;
    let _foreign = globals.bind::<ext_foreign_toplevel_list_v1::ExtForeignToplevelListV1, _, _>(
        &qh,
        1..=1,
        (),
    )?;
    let cosmic = globals
        .bind::<zcosmic_toplevel_info_v1::ZcosmicToplevelInfoV1, _, _>(&qh, 3..=3, ())
        .map_err(|error| format!("COSMIC toplevel-info bind: {error}"))?;
    let mut state = State {
        outputs: OutputState::new(&globals, &qh),
        windows: Vec::new(),
        workspaces: Vec::new(),
    };
    if stop.load(Ordering::Relaxed) {
        return Ok(None);
    }
    queue.roundtrip(&mut state)?;
    for (index, window) in state.windows.iter().enumerate() {
        cosmic.get_cosmic_toplevel(&window.foreign, &qh, index);
    }
    let deadline = Instant::now() + Duration::from_secs(1);
    while !state
        .windows
        .iter()
        .all(|window| window.states.is_some() || window.closed)
    {
        if stop.load(Ordering::Relaxed) {
            return Ok(None);
        }
        if Instant::now() >= deadline {
            return Err("COSMIC window states did not arrive in time".into());
        }
        thread::sleep(Duration::from_millis(20));
        queue.roundtrip(&mut state)?;
    }
    Ok(Some(state))
}

pub(crate) fn active_window(
    conn: &Connection,
) -> Result<
    (
        ext_foreign_toplevel_handle_v1::ExtForeignToplevelHandleV1,
        i32,
    ),
    Box<dyn std::error::Error>,
> {
    let stop = AtomicBool::new(false);
    let state = match enumerate(conn, &stop) {
        Ok(Some(state)) => state,
        Ok(None) => return Err("COSMIC window lookup was cancelled".into()),
        Err(error) => {
            log::debug!("COSMIC active-window lookup failed: {error}");
            return Err(
                "capturing the active window isn't supported on this compositor yet".into(),
            );
        }
    };
    for window in state.windows {
        let Some(states) = &window.states else {
            continue;
        };
        if window.closed
            || states.contains(&(zcosmic_toplevel_handle_v1::State::Minimized as u32))
            || !states.contains(&(zcosmic_toplevel_handle_v1::State::Activated as u32))
        {
            continue;
        }
        if let Some((_, _, _, width, _)) = window
            .geometries
            .iter()
            .find(|(_, _, _, width, height)| *width > 0 && *height > 0)
        {
            return Ok((window.foreign, *width));
        }
        return Err("COSMIC did not report active-window geometry".into());
    }
    Err("COSMIC did not report an active window".into())
}

fn query_inner(stop: &AtomicBool) -> Result<Option<super::Found>, Box<dyn std::error::Error>> {
    let conn = Connection::connect_to_env()?;
    let Some(state) = enumerate(&conn, stop)? else {
        return Ok(None);
    };
    let active: HashSet<_> = state
        .workspaces
        .iter()
        .filter(|(_, active)| *active)
        .map(|(handle, _)| handle)
        .collect();
    let mut rects = Vec::new();
    let mut activated = None;
    for window in state.windows {
        if window.closed {
            continue;
        }
        let Some(states) = window.states else {
            continue;
        };
        if states.contains(&(zcosmic_toplevel_handle_v1::State::Minimized as u32))
            || (window.app_id == "lumine-capture"
                && states.contains(&(zcosmic_toplevel_handle_v1::State::Fullscreen as u32)))
        {
            continue;
        }
        if !states.contains(&(zcosmic_toplevel_handle_v1::State::Sticky as u32))
            && !window
                .workspaces
                .iter()
                .any(|workspace| active.contains(workspace))
        {
            continue;
        }
        let is_activated = states.contains(&(zcosmic_toplevel_handle_v1::State::Activated as u32));
        for (output, x, y, width, height) in window.geometries {
            let Some((out_x, out_y)) = state
                .outputs
                .info(&output)
                .and_then(|info| info.logical_position)
            else {
                continue;
            };
            if let Some(rect) = Rect::from_xywh(
                (out_x + x) as f32,
                (out_y + y) as f32,
                width as f32,
                height as f32,
            ) {
                if is_activated {
                    activated = Some(rects.len());
                }
                rects.push(rect);
                break;
            }
        }
    }
    // There's no stacking order in the protocol, so the activated window is the only one
    // we know is on top, at least that's my best guess.
    // Our layer-shell overlay doesn't steal activated either, it follows the workspace focus stack, not keyboard focus.
    if let Some(index) = activated {
        rects.swap(0, index);
    }
    let known = usize::from(activated.is_some());
    Ok(Some(super::Found::Windows { rects, known }))
}
