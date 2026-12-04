// ── Wayland Screen Overlay Implementation ─────────────────────────────────────
//
// this module implements the 'ScreenOverlay' trait for wayland using SCTK
// It is responsible for creating surfaces, mapping them to the correct outputs
// via xdg windows or layer_shell, managing shm pixel buffers, and driving the event loop
//
// by default, auto decides what to use, for everything a fullscreen window
// for scrolling compositors (niri, umbriel) layer, since creating a window there starts a clunky animation for a screenshot app
// and for COSMIC, since force fullscreen window is unstable, at least for now (focus grabbing + gray cosmic ui)
use rustix::{
    event::{PollFd, PollFlags, poll},
    time::Timespec,
};
use std::io::ErrorKind;
use std::os::unix::io::AsFd;
use std::time::{Duration, Instant};
use wayland_client::backend::WaylandError;

pub mod state;

use crate::backend::ScreenOverlay;
use crate::backend::wayland::utils::decor;
use crate::backend::wayland::utils::shm::{create_shm_buffer, damage_of, sync_into};
use crate::backend::wayland::utils::surface::{Background, InputRegion, Inset, Role, SurfaceData};
use crate::types::{
    CursorIcon, DamageRect, Edge, Output, OverlayEvent, WindowFrame, WindowRequest,
};
use log::warn;
use smithay_client_toolkit::compositor::{FrameCallbackData, Region};
use smithay_client_toolkit::shell::WaylandSurface;
use smithay_client_toolkit::shell::wlr_layer::{Anchor, KeyboardInteractivity, Layer};
use smithay_client_toolkit::shm::slot::SlotPool;
use state::Probe;
use wayland_protocols::xdg::shell::client::xdg_toplevel::ResizeEdge;

const CONFIGURE_TIMEOUT: Duration = Duration::from_secs(5);
const PROBE_TIMEOUT: Duration = Duration::from_millis(300);

pub struct WaylandOverlay {
    runtime: state::OverlayRunTime,
    layer: bool,
    faulted: usize,
}

impl WaylandOverlay {
    pub fn new(
        connection: wayland_client::Connection,
        layer: bool,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        let rt = state::OverlayRunTime::new(&connection)?;
        let has_layer_shell = rt.state.layer_shell.is_some();
        if layer && !has_layer_shell {
            warn!("compositor has no wlr-layer-shell, the overlay opens as a window");
        }

        Ok(Self {
            runtime: rt,
            layer: layer && has_layer_shell,
            faulted: 0,
        })
    }
}

impl WaylandOverlay {
    /// plain resizable window with the compositor's decorations, as surface 0;
    /// the app gets `Resized` before every frame of a new size
    pub fn open_window(
        &mut self,
        title: &str,
        size: (u32, u32),
        scale: f32,
    ) -> Result<(), Box<dyn std::error::Error>> {
        let rt = &mut self.runtime;
        let qh = rt.event_queue.handle();
        let state = &mut rt.state;
        state.toplevel = true;

        let surface = state.compositor_state.create_surface(&qh);
        let viewport = state
            .viewporter
            .as_ref()
            .map(|viewporter| viewporter.get_viewport(&surface, &qh, ()));
        let window = state.xdg_shell.create_window(
            surface.clone(),
            smithay_client_toolkit::shell::xdg::window::WindowDecorations::RequestServer,
            &qh,
        );
        window.set_title(title);
        window.set_app_id("lumine-capture");
        if let Some(frac) = state.frac.as_ref() {
            state.frac_scale = Some(frac.get_fractional_scale(&surface, &qh, ()));
        }
        window.commit();

        state.surfaces.insert(
            0,
            SurfaceData {
                background: None,
                surface,
                role: Role::Window(window),
                shm_buffer: None,
                mapped: false,
                input: InputRegion::Full,
                width: size.0.max(1),
                height: size.1.max(1),
                scale: if viewport.is_some() { scale } else { 1.0 },
                viewport,
                frame_sent: None,
                inset: None,
                output: None,
                states: (false, false),
                decor: None,
                active: false,
                dark: true,
                geometry: None,
                decor_painted: None,
                framed: false,
            },
        );

        let deadline = Instant::now() + CONFIGURE_TIMEOUT;
        while rt
            .state
            .surfaces
            .get(&0)
            .is_some_and(|sd| sd.shm_buffer.is_none())
        {
            rt.event_queue.roundtrip(&mut rt.state)?;
            if let Some(e) = rt.state.configure_error.take() {
                return Err(format!("can't allocate the window buffer: {e}").into());
            }
            if Instant::now() > deadline {
                return Err("compositor didn't configure the window".into());
            }
        }
        Ok(())
    }

    pub fn set_min_size(&mut self, size: (u32, u32)) {
        self.runtime.state.min_size = Some(size);
    }

    pub fn window_size(&self) -> Option<((u32, u32), f32)> {
        let sd = self.runtime.state.surfaces.get(&0)?;
        Some(((sd.width, sd.height), sd.scale))
    }
}

impl ScreenOverlay for WaylandOverlay {
    /// Preloads memory for all monitors
    /// this is done in advance so as not to waste extra time on it later.
    ///
    /// function is called before capturing
    /// At this point, we can't know which monitor is active, so it's called for literally all of them.
    ///
    /// TODO: on -m, instead of preloading memory for all amonitors, preloading max possible size of one monitor
    fn prefault(&mut self) {
        let state = &mut self.runtime.state;
        let hidpi = state.viewporter.is_some();
        let size = prefault_size(state.outputs.iter(), hidpi);
        fault_in(&mut state.pool, &mut self.faulted, size);
    }

    fn present(&mut self, targets: &[usize]) -> Result<(), Box<dyn std::error::Error>> {
        let rt = &mut self.runtime;
        let qh = rt.event_queue.handle();

        if rt.state.outputs.is_empty() {
            return Err("compositor reported no outputs".into());
        }
        let hidpi = rt.state.viewporter.is_some();
        let prefault = prefault_size(
            targets.iter().filter_map(|&i| rt.state.outputs.get(i)),
            hidpi,
        );
        let outputs_snapshot: Vec<_> = targets
            .iter()
            .filter_map(|&i| rt.state.outputs.get(i))
            .map(|o| {
                let scale = if hidpi { o.scale() } else { 1.0 };
                (
                    o.wl_output.clone(),
                    o.info.logical_size.unwrap_or((0, 0)),
                    scale,
                )
            })
            .collect();

        if self.layer {
            fault_in(&mut rt.state.pool, &mut self.faulted, prefault);
        }

        // for each output
        for (i, (wl_output, (w, h), scale)) in outputs_snapshot.into_iter().enumerate() {
            let (w, h) = (w as u32, h as u32);

            let surface = rt.state.compositor_state.create_surface(&qh);

            // scale the surface layout if the viewporter protocol is available
            let viewport = rt
                .state
                .viewporter
                .as_ref()
                .map(|viewporter| viewporter.get_viewport(&surface, &qh, ()));

            let role = match rt.state.layer_shell.as_ref().filter(|_| self.layer) {
                Some(shell) => {
                    // ── creating a wayland overlay on top, with screenshot itself and etc ────────────────────
                    let namespace = match std::env::var("XDG_CURRENT_DESKTOP").as_deref() {
                        // namespace utility on kde ignores both opening & closing animations
                        Ok("KDE") => "utility",
                        _ => "lumine-capture",
                    };
                    let layer = shell.create_layer_surface(
                        &qh,
                        surface.clone(),
                        Layer::Overlay,
                        Some(namespace),
                        Some(&wl_output),
                    );
                    layer.set_anchor(Anchor::all());
                    layer.set_exclusive_zone(-1);
                    layer.set_keyboard_interactivity(KeyboardInteractivity::Exclusive);
                    Role::Layer(layer)
                }
                None => {
                    // ── creating a forced full screen window, with screenshot itself and etc ────────────────────
                    let window = rt.state.xdg_shell.create_window(
                        surface.clone(),
                        smithay_client_toolkit::shell::xdg::window::WindowDecorations::None,
                        &qh,
                    );
                    window.set_title("lumine-capture");
                    window.set_app_id("lumine-capture");
                    window.set_fullscreen(Some(&wl_output));
                    Role::Window(window)
                }
            };

            // handle fractional scaling calculations for HiDPI setups
            if let Some(frac) = rt.state.frac.as_ref() {
                rt.state.frac_scale = Some(frac.get_fractional_scale(&surface, &qh, ()));
            }

            surface.commit();

            rt.state.surfaces.insert(
                i,
                SurfaceData {
                    background: None,
                    surface,
                    viewport,
                    role,
                    shm_buffer: None,
                    mapped: false,
                    input: InputRegion::Full,
                    width: w,
                    height: h,
                    scale,
                    frame_sent: None,
                    inset: None,
                    output: Some(wl_output),
                    states: (false, false),
                    decor: None,
                    active: false,
                    dark: true,
                    geometry: None,
                    decor_painted: None,
                    framed: false,
                },
            );
        }

        // IMPORTANT PART : 15 ms gain
        // when requesting memory, linux doesn't actually allocate physical ram, it just gives us an address space
        // physical allocation happens only on first write via page faults, which takes 15 ms on my machine
        // so instead of triggering page faults after receiving the screenshot, we do it
        // now while waiting for wayland configure anyways

        // we fill this memory with zeros to force physical page allocation before getting the screenshot
        // so when it arrives, pages are already mapped, giving us some speed gain
        rt.event_queue.flush()?;
        if !self.layer {
            fault_in(&mut rt.state.pool, &mut self.faulted, prefault);
        }

        let deadline = Instant::now() + CONFIGURE_TIMEOUT;
        while rt.state.surfaces.values().any(|sd| sd.shm_buffer.is_none()) {
            // freezes untill configure_surface create necessary buffers in state/compositor_shm.rs
            // if we continue without waiting compositor response, app will crash
            rt.event_queue.roundtrip(&mut rt.state)?;
            if let Some(e) = rt.state.configure_error.take() {
                return Err(format!("can't allocate overlay buffer: {e}").into());
            }
            if Instant::now() > deadline {
                return Err("compositor didn't configure the overlay windows, \
                            try general.overlay = \"window\""
                    .into());
            }
        }

        Ok(())
    }

    fn stage_frame(
        &mut self,
        monitor_idx: usize,
        pixels: &[u8],
        damage: Option<DamageRect>,
    ) -> Result<(), Box<dyn std::error::Error>> {
        let rt = &mut self.runtime;
        let qh = rt.event_queue.handle();
        let sd = rt
            .state
            .surfaces
            .get_mut(&monitor_idx)
            .ok_or("surface not found")?;

        let pool = &mut rt.state.pool;
        let (cw, ch) = sd.buffer_size();
        let (bw, bh) = sd.shm_size();
        // drawn before resize, `Resized` is already queued for the right one
        if rt.state.toplevel && pixels.len() != cw as usize * ch as usize * 4 {
            return Ok(());
        }

        let inset = sd.inset;
        let scale = sd.scale;
        let buffer = sd
            .shm_buffer
            .as_mut()
            .ok_or("SHM buffer is not configured yet")?;

        let decor = if rt.state.toplevel { sd.decor } else { None };
        let mut changed = match (inset, decor) {
            (None, Some(decor)) => {
                let fresh = buffer.fresh;
                let full_repaint = fresh || sd.decor_painted != Some(decor);
                let rect = if full_repaint {
                    (0, 0, cw, ch)
                } else {
                    damage.unwrap_or((0, 0, cw, ch))
                };
                let mut changed = match buffer.canvas(pool) {
                    Some(dst) => sync_into(
                        dst,
                        bw,
                        (decor.margin_px, decor.margin_px),
                        pixels,
                        cw,
                        (0, 0),
                        rect,
                    ),
                    None => Vec::new(),
                };
                if let Some(dst) = buffer.canvas(pool) {
                    if full_repaint {
                        decor::paint_shadow(dst, (bw, bh), (cw, ch), &decor);
                        decor::compose_edges(
                            dst,
                            (bw, bh),
                            (cw, ch),
                            &decor,
                            (decor.margin_px, decor.margin_px, cw, ch),
                        );
                        changed = vec![(0, 0, bw, bh)];
                        sd.decor_painted = Some(decor);
                    } else {
                        for &(x, y, w, h) in &changed {
                            decor::compose_edges(dst, (bw, bh), (cw, ch), &decor, (x, y, w, h));
                        }
                    }
                }
                changed
            }
            (None, None) => buffer.sync_rect(pool, pixels, bw, damage.unwrap_or((0, 0, bw, bh))),
            (Some(inset), _) => {
                let (sw, sh) = crate::types::px_size(inset.canvas, scale);
                if pixels.len() != sw as usize * sh as usize * 4 {
                    return Ok(());
                }
                let px = |v: i32| (v as f32 * scale).round().max(0.0) as u32;
                let origin = (px(inset.origin.0), px(inset.origin.1));
                let damage = damage.unwrap_or((0, 0, sw, sh));
                buffer.sync_window(pool, pixels, (bw, sw), origin, damage)
            }
        };
        if decor.is_none() {
            changed = damage_of(std::mem::take(&mut buffer.fresh), (bw, bh), changed);
        } else {
            buffer.fresh = false;
        }
        if changed.is_empty() {
            // still committed: a cleared background (synchronized subsurface) applies only
            // with the parent's commit. No frame callback, nothing will be shown
            sd.surface.commit();
            return Ok(());
        }
        if let Some((x, y, w, h)) = sd.geometry.take()
            && let crate::backend::wayland::utils::surface::Role::Window(window) = &sd.role
        {
            use smithay_client_toolkit::shell::xdg::XdgSurface;
            window.xdg_surface().set_window_geometry(x, y, w, h);
        }
        sd.surface.attach(Some(buffer.wl_buffer()), 0, 0);
        for (x, y, w, h) in changed {
            sd.surface
                .damage_buffer(x as i32, y as i32, w as i32, h as i32);
        }

        // next frame of this surface waits until the compositor has shown this one
        sd.surface.frame(&qh, FrameCallbackData(sd.surface.clone()));
        sd.frame_sent = Some(Instant::now());
        sd.surface.commit();
        Ok(())
    }

    fn flush(&mut self) -> Result<(), Box<dyn std::error::Error>> {
        self.runtime.event_queue.flush()?;
        Ok(())
    }

    fn next_event(
        &mut self,
        timeout: Option<Duration>,
    ) -> Result<OverlayEvent, Box<dyn std::error::Error>> {
        let rt = &mut self.runtime;

        loop {
            // prepare the wayland connection socket for reading incoming server events
            if let Some(guard) = rt.event_queue.prepare_read() {
                match guard.read() {
                    Ok(_) => {}
                    Err(WaylandError::Io(e)) if e.kind() == ErrorKind::WouldBlock => {}
                    Err(e) => return Err(e.into()),
                }
            }
            rt.event_queue.dispatch_pending(&mut rt.state)?;
            rt.state.apply_resize();

            // flush before sleeping (pongs and other replies queued in dispatch must leave now)
            // otherwise kde will mark the window as freezed
            match rt.event_queue.flush() {
                Ok(()) => {}
                Err(WaylandError::Io(e)) if e.kind() == ErrorKind::WouldBlock => {}
                Err(e) => return Err(e.into()),
            }

            if let Some(ev) = rt.state.events.pop_front() {
                // optimization: coalesce sequential mouse move events.
                // we only care about the latest mouse coordinate in the event queue per frame
                if let OverlayEvent::PointerMove { .. } = ev {
                    let mut latest_move = ev;
                    while let Some(
                        OverlayEvent::PointerMove { .. } | OverlayEvent::FrameDone { .. },
                    ) = rt.state.events.front()
                    {
                        let ev = rt.state.events.pop_front().unwrap();
                        if let OverlayEvent::PointerMove { .. } = ev {
                            latest_move = ev;
                        }
                    }
                    return Ok(latest_move);
                }
                if let OverlayEvent::FrameDone { .. } = ev
                    && !rt.state.events.is_empty()
                {
                    continue;
                }
                return Ok(ev);
            }

            // block and wait until the Wayland connection file descriptor has data available (poll)
            let fd = rt.event_queue.as_fd();
            let mut fds = [PollFd::new(&fd, PollFlags::IN)];
            let deadline = timeout.map(|t| Timespec {
                tv_sec: t.as_secs() as i64,
                tv_nsec: t.subsec_nanos() as i64,
            });

            poll(&mut fds, deadline.as_ref())?;

            if fds[0].revents().intersects(PollFlags::ERR | PollFlags::HUP) {
                return Err("Wayland connection closed".into());
            }
            // but if poll timed out without events, emit a Tick event to drive internal ui animations
            if !fds[0].revents().contains(PollFlags::IN) {
                return Ok(OverlayEvent::Tick);
            }
        }
    }

    fn client_frame(&self) -> Option<WindowFrame> {
        let state = &self.runtime.state;
        if state.toplevel { state.frame } else { None }
    }

    fn set_frame_dark(&mut self, dark: bool) {
        if let Some(sd) = self.runtime.state.surfaces.get_mut(&0) {
            sd.dark = dark;
            if let Some(decor) = sd.decor.as_mut() {
                decor.dark = dark;
            }
        }
    }

    fn window_request(&mut self, request: WindowRequest) {
        let rt = &mut self.runtime;
        let state = &rt.state;
        let (Some(sd), Some(seat)) = (state.surfaces.get(&0), state.wl_seat.as_ref()) else {
            return;
        };
        let Role::Window(window) = &sd.role else {
            return;
        };
        let serial = state.press_serial;
        match request {
            WindowRequest::Move => window.move_(seat, serial),
            WindowRequest::Resize(edge) => window.resize(seat, serial, resize_edge(edge)),
            WindowRequest::Menu((x, y)) => {
                let m = sd.margin();
                window.show_window_menu(seat, serial, (x + m, y + m))
            }
            WindowRequest::ToggleMaximized if sd.states.0 => window.unset_maximized(),
            WindowRequest::ToggleMaximized => window.set_maximized(),
        }
        let _ = rt.event_queue.flush();
    }

    fn discovered_outputs(&self) -> &[Output] {
        &self.runtime.state.outputs
    }

    fn hidpi(&self) -> bool {
        self.runtime.state.viewporter.is_some()
    }

    fn ready(&self, monitor_idx: usize) -> bool {
        self.runtime
            .state
            .surfaces
            .get(&monitor_idx)
            .and_then(|sd| sd.frame_sent)
            .is_none_or(|sent| sent.elapsed() >= crate::backend::FRAME_FALLBACK)
    }

    fn active_output(&mut self) -> Option<usize> {
        let rt = &mut self.runtime;
        let qh = rt.event_queue.handle();
        let shell = rt.state.layer_shell.as_ref()?;

        let surface = rt.state.compositor_state.create_surface(&qh);
        let layer =
            shell.create_layer_surface(&qh, surface, Layer::Overlay, Some("lumine-probe"), None);
        layer.set_size(1, 1);
        layer.set_keyboard_interactivity(KeyboardInteractivity::None);
        if let Ok(region) = Region::new(&rt.state.compositor_state) {
            layer
                .wl_surface()
                .set_input_region(Some(region.wl_region()));
        }
        layer.commit();
        rt.state.probe = Some(Probe {
            layer,
            buffer: None,
            output: None,
        });

        let deadline = Instant::now() + PROBE_TIMEOUT;
        while rt.state.probe.as_ref().is_some_and(|p| p.output.is_none())
            && Instant::now() < deadline
        {
            if rt.event_queue.roundtrip(&mut rt.state).is_err() {
                break;
            }
            if rt.state.probe.as_ref().is_some_and(|p| p.output.is_none()) {
                std::thread::sleep(Duration::from_millis(2));
            }
        }

        let output = rt.state.probe.take()?.output?;
        let _ = rt.event_queue.flush();
        rt.state.outputs.iter().position(|o| o.wl_output == output)
    }

    fn retain_outputs(&mut self, keep: &[usize]) -> Result<(), Box<dyn std::error::Error>> {
        let rt = &mut self.runtime;
        let remap = |idx: usize| keep.iter().position(|&k| k == idx);

        for (idx, sd) in std::mem::take(&mut rt.state.surfaces) {
            if let Some(new_idx) = remap(idx) {
                rt.state.surfaces.insert(new_idx, sd);
            }
        }

        rt.state.pointer_surface_idx = rt.state.pointer_surface_idx.and_then(remap);
        rt.state.events.retain_mut(|ev| match ev {
            OverlayEvent::PointerMove { monitor_idx, .. }
            | OverlayEvent::Focus { monitor_idx }
            | OverlayEvent::FrameDone { monitor_idx } => match remap(*monitor_idx) {
                Some(idx) => {
                    *monitor_idx = idx;
                    true
                }
                None => false,
            },
            _ => true,
        });

        rt.event_queue.flush()?;
        Ok(())
    }

    fn set_background(
        &mut self,
        monitor_idx: usize,
        pixels: &[u8],
        width: u32,
        height: u32,
    ) -> Result<(), Box<dyn std::error::Error>> {
        let rt = &mut self.runtime;
        let qh = rt.event_queue.handle();
        let state = &mut rt.state;

        let subcompositor = state
            .subcompositor
            .as_ref()
            .ok_or("compositor has no wl_subcompositor")?;
        let sd = state
            .surfaces
            .get_mut(&monitor_idx)
            .ok_or("surface not found")?;
        if state.viewporter.is_none() && (width, height) != (sd.width, sd.height) {
            return Err("can't scale the background without wp_viewporter".into());
        }

        // Layer-shell configures can round the fullscreen area differently from the output.
        // The snapshot covers the output, so use its logical size for the preview viewport.
        let logical_size = state
            .viewporter
            .as_ref()
            .and(sd.output.as_ref())
            .and_then(|wl_output| state.outputs.iter().find(|o| &o.wl_output == wl_output))
            .and_then(|output| output.info.logical_size)
            .filter(|&(w, h)| w > 0 && h > 0)
            .map_or((width, height), |(w, h)| (w as u32, h as u32));

        let (subsurface, surface) = subcompositor.create_subsurface(sd.surface.clone(), &qh);
        subsurface.place_below(&sd.surface);
        let viewport = state.viewporter.as_ref().map(|viewporter| {
            let viewport = viewporter.get_viewport(&surface, &qh, ());
            viewport.set_destination(logical_size.0 as i32, logical_size.1 as i32);
            viewport
        });
        if let Ok(region) = Region::new(&state.compositor_state) {
            surface.set_input_region(Some(region.wl_region()));
        }

        let (bw, bh) = crate::types::px_size(logical_size, sd.scale);
        let buffer = create_shm_buffer(&mut state.pool, bw, bh)?;
        buffer.write_pixels(&mut state.pool, pixels, width);
        surface.attach(Some(buffer.wl_buffer()), 0, 0);
        surface.damage_buffer(0, 0, bw as i32, bh as i32);
        surface.commit();

        sd.background = Some(Background {
            subsurface,
            surface,
            viewport,
            buffer,
        });
        Ok(())
    }

    /// Used for GNOME, since it hides everything under a fullscreen window
    /// so transparent fullscreen window we use for scrolling screenshots doesn't work there
    fn set_maximized(
        &mut self,
        monitor_idx: usize,
        on: bool,
    ) -> Result<Option<(u32, u32)>, Box<dyn std::error::Error>> {
        let rt = &mut self.runtime;
        let sd = rt
            .state
            .surfaces
            .get_mut(&monitor_idx)
            .ok_or("surface not found")?;
        let Role::Window(window) = &sd.role else {
            return Err("only a window can be maximized".into());
        };

        if !on {
            if sd.inset.is_none() {
                return Ok(None);
            }
            window.unset_maximized();
            window.set_fullscreen(sd.output.as_ref());
            sd.surface.commit();
            rt.event_queue.flush()?;
            await_states(rt, monitor_idx, (false, true), "fullscreen")?;

            let sd = rt
                .state
                .surfaces
                .get_mut(&monitor_idx)
                .ok_or("surface not found")?;
            sd.inset = None;
            sd.apply_input(&rt.state.compositor_state);
            sd.surface.commit();
            rt.event_queue.flush()?;
            return Ok(None);
        }

        if sd.inset.is_some() {
            return Ok(Some((sd.width, sd.height)));
        }
        let canvas = (sd.width, sd.height);
        window.unset_fullscreen();
        window.set_maximized();
        sd.surface.commit();
        rt.event_queue.flush()?;
        await_states(rt, monitor_idx, (true, false), "maximize")?;

        // after switching from fullscreen to maxsimized, screenshot position changes to wrong
        // a guess, the app measures the real position and corrects it with `set_window_origin`
        let sd = rt
            .state
            .surfaces
            .get_mut(&monitor_idx)
            .ok_or("surface not found")?;
        let origin = (
            canvas.0 as i32 - sd.width as i32,
            canvas.1 as i32 - sd.height as i32,
        );
        sd.inset = Some(Inset { canvas, origin });
        let size = (sd.width, sd.height);
        sd.apply_input(&rt.state.compositor_state);
        sd.surface.commit();
        rt.event_queue.flush()?;
        Ok(Some(size))
    }

    fn set_window_origin(&mut self, monitor_idx: usize, origin: (i32, i32)) {
        let rt = &mut self.runtime;
        let Some(sd) = rt.state.surfaces.get_mut(&monitor_idx) else {
            return;
        };
        let Some(inset) = sd.inset.as_mut() else {
            return;
        };
        inset.origin = origin;
        if let Some(buffer) = sd.shm_buffer.as_mut() {
            // window now shows other pixels, nothing may be skipped as unchanged
            buffer.fresh = true;
        }
        sd.apply_input(&rt.state.compositor_state);
        sd.surface.commit();
        let _ = rt.event_queue.flush();
    }

    fn set_cursor(&mut self, icon: CursorIcon) {
        self.runtime.state.apply_cursor(icon);
    }

    fn set_ime(&mut self, area: Option<(i32, i32, i32, i32)>) {
        let rt = &mut self.runtime;
        if rt.state.set_ime(area) {
            let _ = rt.event_queue.flush();
        }
    }

    fn clear_background(&mut self, monitor_idx: usize) -> Result<(), Box<dyn std::error::Error>> {
        let rt = &mut self.runtime;
        let Some(sd) = rt.state.surfaces.get_mut(&monitor_idx) else {
            return Err("surface not found".into());
        };
        // detach buffer from background subsurface so live content reveals
        if let Some(background) = sd.background.take() {
            background.surface.attach(None, 0, 0);
            background.surface.commit();
        }
        rt.event_queue.flush()?;
        Ok(())
    }

    fn set_input_hole(&mut self, monitor_idx: usize, hole: Option<crate::backend::InputHole>) {
        let rt = &mut self.runtime;
        let Some(sd) = rt.state.surfaces.get_mut(&monitor_idx) else {
            return;
        };
        sd.input = hole.map_or(InputRegion::Full, InputRegion::Hole);

        // unmapped surfaces cannot commit state; defer until configure
        if !sd.mapped {
            return;
        }
        sd.apply_input(&rt.state.compositor_state);
        sd.surface.commit();
        let _ = rt.event_queue.flush();
    }
}

fn await_states(
    rt: &mut state::OverlayRunTime,
    monitor_idx: usize,
    want: (bool, bool),
    what: &str,
) -> Result<(), Box<dyn std::error::Error>> {
    let deadline = Instant::now() + CONFIGURE_TIMEOUT;
    while rt
        .state
        .surfaces
        .get(&monitor_idx)
        .ok_or("surface not found")?
        .states
        != want
    {
        rt.event_queue.roundtrip(&mut rt.state)?;
        if let Some(e) = rt.state.configure_error.take() {
            return Err(format!("can't allocate the overlay buffer: {e}").into());
        }
        if Instant::now() > deadline {
            return Err(format!("compositor didn't {what} the overlay").into());
        }
    }
    Ok(())
}

fn prefault_size<'a>(outputs: impl Iterator<Item = &'a Output>, hidpi: bool) -> usize {
    outputs
        .flat_map(|o| {
            let (w, h) = o.info.logical_size.unwrap_or((0, 0));
            let scale = if hidpi { o.scale() } else { 1.0 };
            let (pw, ph) = crate::types::px_size((w.max(0) as u32, h.max(0) as u32), scale);
            let top = (pw as i32, ph as i32);
            let background = o
                .info
                .modes
                .iter()
                .find(|m| m.current)
                .map_or((0, 0), |m| m.dimensions);
            [top, background]
        })
        // every buffer get rounded to 64 byte, since when working with uneven resolution
        // it would cause to use realloc which cause bugs and overall not effecient
        .map(|(w, h)| (w.max(0) as usize * h.max(0) as usize * 4).next_multiple_of(64))
        .sum()
}

fn fault_in(pool: &mut SlotPool, faulted: &mut usize, size: usize) {
    if size <= *faulted {
        return;
    }
    if let Ok(slot) = pool.new_slot(size) {
        pool.raw_data_mut(&slot).fill(0);
        *faulted = size;
    }
}

fn resize_edge(edge: Edge) -> ResizeEdge {
    match edge {
        Edge::Top => ResizeEdge::Top,
        Edge::Bottom => ResizeEdge::Bottom,
        Edge::Left => ResizeEdge::Left,
        Edge::Right => ResizeEdge::Right,
        Edge::TopLeft => ResizeEdge::TopLeft,
        Edge::TopRight => ResizeEdge::TopRight,
        Edge::BottomLeft => ResizeEdge::BottomLeft,
        Edge::BottomRight => ResizeEdge::BottomRight,
    }
}
