// hyprland need a special approach only to find out active
// window on screen and window only capture (-w)
use std::sync::atomic::AtomicBool;

use wayland_client::globals::GlobalList;
use wayland_client::protocol::wl_buffer;
use wayland_client::{Connection, Dispatch, QueueHandle, WEnum};

use super::shm_copy::{self, Protocol, State};

mod protocol {
    pub mod __interfaces {
        use wayland_client::backend as wayland_backend;
        use wayland_client::protocol::__interfaces::*;
        use wayland_protocols_wlr::foreign_toplevel::v1::client::__interfaces::*;
        wayland_scanner::generate_interfaces!("protocols/hyprland-toplevel-export-v1.xml");
    }
    pub mod client {
        use super::__interfaces::*;
        use wayland_client;
        use wayland_client::protocol::*;
        use wayland_protocols_wlr::foreign_toplevel::v1::client::*;
        wayland_scanner::generate_client_code!("protocols/hyprland-toplevel-export-v1.xml");
    }
}

use protocol::client::hyprland_toplevel_export_frame_v1::{self, HyprlandToplevelExportFrameV1};
use protocol::client::hyprland_toplevel_export_manager_v1::HyprlandToplevelExportManagerV1;

pub(crate) async fn capture_active_window(
    conn: &Connection,
) -> Result<crate::types::Capture, Box<dyn std::error::Error>> {
    let (handle, logical_size) = active_window()?;
    let pixmap = shm_copy::capture_one::<Hyprland>(conn, handle).await?;
    Ok(crate::types::Capture {
        scale: pixmap.width() as f32 / logical_size.0 as f32,
        pixmap,
    })
}

#[derive(serde::Deserialize)]
struct ActiveWindow {
    address: String,
    size: (u32, u32),
}

fn active_window() -> Result<(u32, (u32, u32)), Box<dyn std::error::Error>> {
    let signature = std::env::var("HYPRLAND_INSTANCE_SIGNATURE")?;
    let runtime = std::env::var("XDG_RUNTIME_DIR")?;
    let socket = format!("{runtime}/hypr/{signature}/.socket.sock");
    let stop = AtomicBool::new(false);
    let window =
        crate::analysis::windows::ask::<ActiveWindow>(&socket, b"j/activewindow", "", &stop)
            .ok_or("Hyprland did not report an active window")?;
    let address = u64::from_str_radix(window.address.trim_start_matches("0x"), 16)?;
    // Hyprland's protocol takes the address's low 32 bits as its window handle.
    Ok((address as u32, window.size))
}

struct Hyprland {
    manager: HyprlandToplevelExportManagerV1,
    frames: Vec<HyprlandToplevelExportFrameV1>,
}

impl Protocol for Hyprland {
    type Source = u32;

    fn bind(globals: &GlobalList, qh: &QueueHandle<State>) -> Result<Self, String> {
        let manager = globals
            .bind::<HyprlandToplevelExportManagerV1, _, _>(qh, 1..=2, ())
            .map_err(|e| format!("hyprland_toplevel_export_manager_v1: {e}"))?;
        Ok(Self {
            manager,
            frames: Vec::new(),
        })
    }

    fn request(&mut self, handle: &u32, idx: usize, qh: &QueueHandle<State>) {
        self.frames
            .push(self.manager.capture_toplevel(0, *handle, qh, idx));
    }

    fn copy(
        &mut self,
        idx: usize,
        buffer: &wl_buffer::WlBuffer,
        _: (u32, u32),
        _: &QueueHandle<State>,
    ) {
        self.frames[idx].copy(buffer, 1);
    }

    fn destroy(self) {
        for frame in self.frames {
            frame.destroy();
        }
        self.manager.destroy();
    }
}

wayland_client::delegate_noop!(State: HyprlandToplevelExportManagerV1);

impl Dispatch<HyprlandToplevelExportFrameV1, usize> for State {
    fn event(
        state: &mut Self,
        _: &HyprlandToplevelExportFrameV1,
        event: hyprland_toplevel_export_frame_v1::Event,
        &idx: &usize,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        use hyprland_toplevel_export_frame_v1::Event;
        let slot = &mut state.slots[idx];
        match event {
            Event::Buffer {
                format,
                width,
                height,
                stride,
            } => {
                slot.size = Some((width, height));
                slot.stride = Some(stride);
                if let WEnum::Value(format) = format {
                    slot.formats.push(format);
                }
            }
            Event::BufferDone => slot.constraints_done = true,
            Event::Flags {
                flags: WEnum::Value(flags),
            } => slot.y_invert = flags.contains(hyprland_toplevel_export_frame_v1::Flags::YInvert),
            Event::Ready { .. } => slot.result = Some(Ok(())),
            Event::Failed => slot.result = Some(Err("Hyprland window capture failed".into())),
            _ => {}
        }
    }
}
