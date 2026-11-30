//! ext_image_copy_capture_v1 with ext_image_capture_source_v1 (output sources): the standard screenshot / screen recording protocol
//! (recent grim, wf-recorder, OBS, xdg-desktop-portal-wlr). A session describes the buffers it accepts (shm, `XRGB8888` or `ARGB8888`,
//! output size); every frame gets a buffer and is filled by the same capture pass as `zwlr_screencopy` (`State::capture_screen`).
//! Not offered: window sources (foreign-toplevel capture), dma-bufs, cursor sessions (they stay silent, no cursor ever enters).

use crate::screencopy::write_pixels;
use crate::shm::ShmBuffer;
use crate::state::State;
use std::sync::{Arc, Mutex};
use wayland_protocols::ext::image_capture_source::v1::server::{
    ext_image_capture_source_v1::{self, ExtImageCaptureSourceV1},
    ext_output_image_capture_source_manager_v1::{self, ExtOutputImageCaptureSourceManagerV1},
};
use wayland_protocols::ext::image_copy_capture::v1::server::{
    ext_image_copy_capture_cursor_session_v1::{self, ExtImageCopyCaptureCursorSessionV1},
    ext_image_copy_capture_frame_v1::{self, ExtImageCopyCaptureFrameV1, FailureReason},
    ext_image_copy_capture_manager_v1::{self, ExtImageCopyCaptureManagerV1, Options},
    ext_image_copy_capture_session_v1::{self, ExtImageCopyCaptureSessionV1},
};
use wayland_server::protocol::{wl_buffer::WlBuffer, wl_shm::Format};
use wayland_server::{Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New, Resource, WEnum};

pub fn init(dh: &DisplayHandle) {
    dh.create_global::<State, ExtOutputImageCaptureSourceManagerV1, ()>(1, ());
    dh.create_global::<State, ExtImageCopyCaptureManagerV1, ()>(1, ());
}

pub struct SessionData {
    paint_cursors: bool,
    size: (u32, u32),
    /// a frame was created and has not finished yet
    busy: Mutex<bool>,
}

pub struct FrameData {
    session: Arc<SessionData>,
    buffer: Mutex<Option<WlBuffer>>,
    captured: Mutex<bool>,
}

pub struct Pending {
    frame: ExtImageCopyCaptureFrameV1,
}

impl GlobalDispatch<ExtOutputImageCaptureSourceManagerV1, ()> for State {
    fn bind(_: &mut Self, _: &DisplayHandle, _: &Client, res: New<ExtOutputImageCaptureSourceManagerV1>, _: &(), init: &mut DataInit<'_, Self>) {
        init.init(res, ());
    }
}

impl Dispatch<ExtOutputImageCaptureSourceManagerV1, ()> for State {
    fn request(_: &mut Self, _: &Client, _: &ExtOutputImageCaptureSourceManagerV1, req: ext_output_image_capture_source_manager_v1::Request, _: &(), _: &DisplayHandle, init: &mut DataInit<'_, Self>) {
        if let ext_output_image_capture_source_manager_v1::Request::CreateSource { source, .. } = req {
            init.init(source, ());
        }
    }
}

impl Dispatch<ExtImageCaptureSourceV1, ()> for State {
    fn request(_: &mut Self, _: &Client, _: &ExtImageCaptureSourceV1, _: ext_image_capture_source_v1::Request, _: &(), _: &DisplayHandle, _: &mut DataInit<'_, Self>) {}
}

impl GlobalDispatch<ExtImageCopyCaptureManagerV1, ()> for State {
    fn bind(_: &mut Self, _: &DisplayHandle, _: &Client, res: New<ExtImageCopyCaptureManagerV1>, _: &(), init: &mut DataInit<'_, Self>) {
        init.init(res, ());
    }
}

impl Dispatch<ExtImageCopyCaptureManagerV1, ()> for State {
    fn request(state: &mut Self, _: &Client, mgr: &ExtImageCopyCaptureManagerV1, req: ext_image_copy_capture_manager_v1::Request, _: &(), _: &DisplayHandle, init: &mut DataInit<'_, Self>) {
        match req {
            ext_image_copy_capture_manager_v1::Request::CreateSession { session, options, .. } => {
                let opts = match options {
                    WEnum::Value(o) => o,
                    WEnum::Unknown(u) => Options::from_bits_truncate(u),
                };
                let _ = mgr;
                let size = (state.output_size.0.max(1) as u32, state.output_size.1.max(1) as u32);
                let data = Arc::new(SessionData { paint_cursors: opts.contains(Options::PaintCursors), size, busy: Mutex::new(false) });
                let s = init.init(session, data);
                s.buffer_size(size.0, size.1);
                s.shm_format(Format::Xrgb8888);
                s.shm_format(Format::Argb8888);
                s.done();
            }
            ext_image_copy_capture_manager_v1::Request::CreatePointerCursorSession { session, .. } => {
                // no cursor image to offer: the session never reports the pointer entering
                init.init(session, ());
            }
            _ => {}
        }
    }
}

impl Dispatch<ExtImageCopyCaptureCursorSessionV1, ()> for State {
    fn request(_: &mut Self, _: &Client, _: &ExtImageCopyCaptureCursorSessionV1, req: ext_image_copy_capture_cursor_session_v1::Request, _: &(), _: &DisplayHandle, init: &mut DataInit<'_, Self>) {
        if let ext_image_copy_capture_cursor_session_v1::Request::GetCaptureSession { session } = req {
            let data = Arc::new(SessionData { paint_cursors: false, size: (0, 0), busy: Mutex::new(false) });
            init.init(session, data).stopped();
        }
    }
}

impl Dispatch<ExtImageCopyCaptureSessionV1, Arc<SessionData>> for State {
    fn request(_: &mut Self, _: &Client, session: &ExtImageCopyCaptureSessionV1, req: ext_image_copy_capture_session_v1::Request, data: &Arc<SessionData>, _: &DisplayHandle, init: &mut DataInit<'_, Self>) {
        if let ext_image_copy_capture_session_v1::Request::CreateFrame { frame } = req {
            if std::mem::replace(&mut *data.busy.lock().unwrap(), true) {
                return session.post_error(ext_image_copy_capture_session_v1::Error::DuplicateFrame, "a frame is still being captured");
            }
            init.init(frame, FrameData { session: data.clone(), buffer: Mutex::new(None), captured: Mutex::new(false) });
        }
    }
}

impl Dispatch<ExtImageCopyCaptureFrameV1, FrameData> for State {
    fn request(state: &mut Self, _: &Client, frame: &ExtImageCopyCaptureFrameV1, req: ext_image_copy_capture_frame_v1::Request, data: &FrameData, _: &DisplayHandle, _: &mut DataInit<'_, Self>) {
        use ext_image_copy_capture_frame_v1::Request as R;
        match req {
            R::AttachBuffer { buffer } => {
                if !*data.captured.lock().unwrap() {
                    *data.buffer.lock().unwrap() = Some(buffer);
                }
            }
            R::DamageBuffer { x, y, width, height } => {
                if x < 0 || y < 0 || width <= 0 || height <= 0 {
                    frame.post_error(ext_image_copy_capture_frame_v1::Error::InvalidBufferDamage, "invalid buffer damage");
                }
            }
            R::Capture => {
                if std::mem::replace(&mut *data.captured.lock().unwrap(), true) {
                    return frame.post_error(ext_image_copy_capture_frame_v1::Error::AlreadyCaptured, "capture was already requested");
                }
                let Some(buffer) = data.buffer.lock().unwrap().clone() else {
                    return frame.post_error(ext_image_copy_capture_frame_v1::Error::NoBuffer, "capture without a buffer");
                };
                let (w, h) = data.session.size;
                let ok = w > 0
                    && buffer.is_alive()
                    && buffer.data::<ShmBuffer>().is_some_and(|b| b.width as u32 == w && b.height as u32 == h && b.stride as u32 >= w * 4 && matches!(b.format, Format::Xrgb8888 | Format::Argb8888));
                if !ok {
                    *data.session.busy.lock().unwrap() = false;
                    return frame.failed(FailureReason::BufferConstraints);
                }
                state.image_copies.push(Pending { frame: frame.clone() });
            }
            _ => {}
        }
    }

    fn destroyed(_: &mut State, _: wayland_server::backend::ClientId, _: &ExtImageCopyCaptureFrameV1, data: &FrameData) {
        *data.session.busy.lock().unwrap() = false;
    }
}

impl State {
    /// Fills the pending ext frames (called by `process_screencopies`, which already holds the shots for the cursor settings).
    pub(crate) fn process_image_copies(&mut self) {
        self.image_copies.retain(|p| p.frame.is_alive());
        if self.image_copies.is_empty() {
            return;
        }
        let pending = std::mem::take(&mut self.image_copies);
        let mut shots: [Option<Option<(u32, u32, Vec<u8>)>>; 2] = [None, None];
        for p in pending {
            let Some(data) = p.frame.data::<FrameData>() else { continue };
            let slot = data.session.paint_cursors as usize;
            if shots[slot].is_none() {
                shots[slot] = Some(self.capture_screen(data.session.paint_cursors));
            }
            *data.session.busy.lock().unwrap() = false;
            let buffer = data.buffer.lock().unwrap().clone();
            let (Some(Some((sw, sh, pixels))), Some(buffer)) = (&shots[slot], buffer) else {
                p.frame.failed(FailureReason::Unknown);
                continue;
            };
            let Some(shm) = buffer.data::<ShmBuffer>() else { continue };
            if !write_pixels(shm, (0, 0, *sw, *sh), pixels, *sw) {
                p.frame.failed(FailureReason::Unknown);
                continue;
            }
            p.frame.transform(wayland_server::protocol::wl_output::Transform::Normal);
            p.frame.damage(0, 0, *sw as i32, *sh as i32);
            let mut ts = libc::timespec { tv_sec: 0, tv_nsec: 0 };
            unsafe { libc::clock_gettime(libc::CLOCK_MONOTONIC, &mut ts) };
            let secs = ts.tv_sec as u64;
            p.frame.presentation_time((secs >> 32) as u32, secs as u32, ts.tv_nsec as u32);
            p.frame.ready();
        }
    }
}
