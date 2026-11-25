// ── Wayland ext-image-copy-capture backend ─────────────────────────────────
//
// Bypasses xdg-desktop-portal entirely, uses standard Wayland which is faster
// and doesn't ask for monitor choice as Portal does
use async_trait::async_trait;
use wayland_client::globals::GlobalList;
use wayland_client::protocol::{wl_buffer, wl_output};
use wayland_client::{Connection, Dispatch, Proxy, QueueHandle, WEnum};
use wayland_protocols::ext::foreign_toplevel_list::v1::client::ext_foreign_toplevel_handle_v1::ExtForeignToplevelHandleV1;
use wayland_protocols::ext::image_capture_source::v1::client::{
    ext_foreign_toplevel_image_capture_source_manager_v1::ExtForeignToplevelImageCaptureSourceManagerV1,
    ext_image_capture_source_v1::ExtImageCaptureSourceV1,
    ext_output_image_capture_source_manager_v1::ExtOutputImageCaptureSourceManagerV1,
};
use wayland_protocols::ext::image_copy_capture::v1::client::{
    ext_image_copy_capture_frame_v1::{self, ExtImageCopyCaptureFrameV1},
    ext_image_copy_capture_manager_v1::{ExtImageCopyCaptureManagerV1, Options},
    ext_image_copy_capture_session_v1::{self, ExtImageCopyCaptureSessionV1},
};

use super::shm_copy::{self, Protocol, State};
use crate::backend::CaptureMethod;
use crate::types::{CaptureResult, Output};

pub struct ImageCopyMethod {
    conn: Connection,
}

impl ImageCopyMethod {
    pub fn new(conn: Connection) -> Self {
        Self { conn }
    }
}

pub fn supported(conn: &Connection) -> bool {
    shm_copy::supported(
        conn,
        &[
            "ext_output_image_capture_source_manager_v1",
            "ext_image_copy_capture_manager_v1",
        ],
    )
}

#[async_trait]
impl CaptureMethod for ImageCopyMethod {
    async fn capture_frame(
        &self,
        outputs: &[Output],
    ) -> Result<CaptureResult, Box<dyn std::error::Error>> {
        shm_copy::capture::<ImageCopy<ExtOutputImageCaptureSourceManagerV1>>(&self.conn, outputs)
            .await
    }

    async fn capture_active_window(
        &self,
    ) -> Result<crate::types::Capture, Box<dyn std::error::Error>> {
        let (toplevel, logical_width) = crate::analysis::cosmic::active_window(&self.conn)?;
        let (pixels, (width, height)) = shm_copy::capture_one::<
            ImageCopy<ExtForeignToplevelImageCaptureSourceManagerV1>,
        >(&self.conn, toplevel)
        .await?;
        let size = tiny_skia::IntSize::from_wh(width, height)
            .ok_or("COSMIC returned an empty window image")?;
        let pixmap = tiny_skia::Pixmap::from_vec(pixels, size)
            .ok_or("COSMIC returned fewer pixels than the window image size")?;
        Ok(crate::types::Capture {
            pixmap,
            scale: width as f32 / logical_width as f32,
        })
    }
}

trait SourceManager: Sized + Send + 'static {
    type Source: Send;

    fn create_source(
        &self,
        source: &Self::Source,
        qh: &QueueHandle<State>,
    ) -> ExtImageCaptureSourceV1;
    fn destroy_manager(self);
}

impl SourceManager for ExtOutputImageCaptureSourceManagerV1 {
    type Source = wl_output::WlOutput;

    fn create_source(
        &self,
        source: &Self::Source,
        qh: &QueueHandle<State>,
    ) -> ExtImageCaptureSourceV1 {
        ExtOutputImageCaptureSourceManagerV1::create_source(self, source, qh, ())
    }

    fn destroy_manager(self) {
        self.destroy();
    }
}

impl SourceManager for ExtForeignToplevelImageCaptureSourceManagerV1 {
    type Source = ExtForeignToplevelHandleV1;

    fn create_source(
        &self,
        source: &Self::Source,
        qh: &QueueHandle<State>,
    ) -> ExtImageCaptureSourceV1 {
        ExtForeignToplevelImageCaptureSourceManagerV1::create_source(self, source, qh, ())
    }

    fn destroy_manager(self) {
        self.destroy();
    }
}

struct ImageCopy<M: SourceManager> {
    sources_mgr: M,
    copy_mgr: ExtImageCopyCaptureManagerV1,
    sessions: Vec<(ExtImageCaptureSourceV1, ExtImageCopyCaptureSessionV1)>,
    frames: Vec<ExtImageCopyCaptureFrameV1>,
}

impl<M> Protocol for ImageCopy<M>
where
    M: SourceManager + Proxy,
    State: Dispatch<M, ()>,
{
    type Source = M::Source;
    fn bind(globals: &GlobalList, qh: &QueueHandle<State>) -> Result<Self, String> {
        Ok(Self {
            sources_mgr: globals
                .bind::<M, _, _>(qh, 1..=1, ())
                .map_err(|e| format!("{}: {e}", M::interface().name))?,
            copy_mgr: globals
                .bind::<ExtImageCopyCaptureManagerV1, _, _>(qh, 1..=1, ())
                .map_err(|e| format!("ext_image_copy_capture_manager_v1: {e}"))?,
            sessions: Vec::new(),
            frames: Vec::new(),
        })
    }

    fn request(&mut self, output: &Self::Source, idx: usize, qh: &QueueHandle<State>) {
        let source = self.sources_mgr.create_source(output, qh);
        let session = self
            .copy_mgr
            .create_session(&source, Options::empty(), qh, idx);
        self.sessions.push((source, session));
    }

    fn copy(
        &mut self,
        idx: usize,
        buffer: &wl_buffer::WlBuffer,
        (w, h): (u32, u32),
        qh: &QueueHandle<State>,
    ) {
        let frame = self.sessions[idx].1.create_frame(qh, idx);
        frame.attach_buffer(buffer);
        frame.damage_buffer(0, 0, w as i32, h as i32);
        frame.capture();
        self.frames.push(frame);
    }

    fn destroy(self) {
        for frame in self.frames {
            frame.destroy();
        }
        for (source, session) in self.sessions {
            session.destroy();
            source.destroy();
        }
        self.copy_mgr.destroy();
        self.sources_mgr.destroy_manager();
    }
}

wayland_client::delegate_noop!(State: ExtForeignToplevelImageCaptureSourceManagerV1);

wayland_client::delegate_noop!(State: ExtOutputImageCaptureSourceManagerV1);
wayland_client::delegate_noop!(State: ExtImageCaptureSourceV1);
wayland_client::delegate_noop!(State: ExtImageCopyCaptureManagerV1);

impl Dispatch<ExtImageCopyCaptureSessionV1, usize> for State {
    fn event(
        state: &mut Self,
        _: &ExtImageCopyCaptureSessionV1,
        event: ext_image_copy_capture_session_v1::Event,
        &idx: &usize,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        use ext_image_copy_capture_session_v1::Event;
        let slot = &mut state.slots[idx];
        match event {
            Event::BufferSize { width, height } => {
                slot.size = Some((width, height));
                slot.stride = width * 4;
            }
            Event::ShmFormat {
                format: WEnum::Value(format),
            } => slot.formats.push(format),
            Event::Done => slot.constraints_done = true,
            Event::Stopped => {
                slot.result
                    .get_or_insert(Err("capture session stopped".into()));
            }
            _ => {}
        }
    }
}

impl Dispatch<ExtImageCopyCaptureFrameV1, usize> for State {
    fn event(
        state: &mut Self,
        _: &ExtImageCopyCaptureFrameV1,
        event: ext_image_copy_capture_frame_v1::Event,
        &idx: &usize,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        use ext_image_copy_capture_frame_v1::Event;
        let slot = &mut state.slots[idx];
        match event {
            Event::Transform {
                transform: WEnum::Value(t),
            } => slot.transform = Some(t),
            Event::Ready => slot.result = Some(Ok(())),
            Event::Failed { reason } => {
                slot.result = Some(Err(format!("capture failed: {reason:?}")))
            }
            _ => {}
        }
    }
}
