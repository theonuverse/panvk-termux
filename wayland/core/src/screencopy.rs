//! zwlr_screencopy_manager_v1 (v3): screenshots and screen recording (`grim`, `wf-recorder`, OBS). A frame is created for the output
//! or a region of it, the client attaches an shm buffer (`copy`), the compositor renders the scene once into a separate image
//! (`State::capture_screen`, so it works while the window is in the background too) and writes the pixels into the buffer.
//! Only shm buffers are offered (no `linux_dmabuf` event); the pixels are `XRGB8888` (opaque).

use crate::shm::ShmBuffer;
use crate::state::State;
use wayland_protocols_wlr::screencopy::v1::server::{
    zwlr_screencopy_frame_v1::{self, ZwlrScreencopyFrameV1},
    zwlr_screencopy_manager_v1::{self, ZwlrScreencopyManagerV1},
};
use wayland_server::protocol::{wl_buffer::WlBuffer, wl_shm::Format};
use wayland_server::{Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New, Resource};

pub fn init(dh: &DisplayHandle) {
    dh.create_global::<State, ZwlrScreencopyManagerV1, ()>(3, ());
}

/// What a frame was created for (output pixels).
pub struct FrameData {
    /// x, y, width, height in output pixels
    rect: (u32, u32, u32, u32),
    overlay_cursor: bool,
    used: std::sync::atomic::AtomicBool,
}

pub struct Pending {
    frame: ZwlrScreencopyFrameV1,
    buffer: WlBuffer,
}

impl GlobalDispatch<ZwlrScreencopyManagerV1, ()> for State {
    fn bind(_: &mut Self, _: &DisplayHandle, _: &Client, res: New<ZwlrScreencopyManagerV1>, _: &(), init: &mut DataInit<'_, Self>) {
        init.init(res, ());
    }
}

impl Dispatch<ZwlrScreencopyManagerV1, ()> for State {
    fn request(state: &mut Self, _: &Client, _: &ZwlrScreencopyManagerV1, req: zwlr_screencopy_manager_v1::Request, _: &(), _: &DisplayHandle, init: &mut DataInit<'_, Self>) {
        let (frame, overlay, region) = match req {
            zwlr_screencopy_manager_v1::Request::CaptureOutput { frame, overlay_cursor, .. } => (frame, overlay_cursor, None),
            zwlr_screencopy_manager_v1::Request::CaptureOutputRegion { frame, overlay_cursor, x, y, width, height, .. } => (frame, overlay_cursor, Some((x, y, width, height))),
            _ => return,
        };
        let (ow, oh) = (state.output_size.0.max(1) as u32, state.output_size.1.max(1) as u32);
        let k = state.scale_f();
        // regions are in logical output coordinates; the buffer is in output pixels
        let rect = match region {
            None => Some((0, 0, ow, oh)),
            Some((x, y, w, h)) if w > 0 && h > 0 => {
                let px = ((x.max(0) as f64 * k).round() as u32).min(ow);
                let py = ((y.max(0) as f64 * k).round() as u32).min(oh);
                let pw = ((w as f64 * k).round() as u32).min(ow - px);
                let ph = ((h as f64 * k).round() as u32).min(oh - py);
                (pw > 0 && ph > 0).then_some((px, py, pw, ph))
            }
            _ => None,
        };
        let f = init.init(frame, FrameData { rect: rect.unwrap_or((0, 0, 0, 0)), overlay_cursor: overlay != 0, used: Default::default() });
        match rect {
            Some((_, _, w, h)) => {
                f.buffer(Format::Xrgb8888, w, h, w * 4);
                if f.version() >= 3 {
                    f.buffer_done();
                }
            }
            None => f.failed(),
        }
    }
}

impl Dispatch<ZwlrScreencopyFrameV1, FrameData> for State {
    fn request(state: &mut Self, _: &Client, frame: &ZwlrScreencopyFrameV1, req: zwlr_screencopy_frame_v1::Request, data: &FrameData, _: &DisplayHandle, _: &mut DataInit<'_, Self>) {
        let (buffer, _damage) = match req {
            zwlr_screencopy_frame_v1::Request::Copy { buffer } => (buffer, false),
            zwlr_screencopy_frame_v1::Request::CopyWithDamage { buffer } => (buffer, true),
            _ => return,
        };
        if data.used.swap(true, std::sync::atomic::Ordering::SeqCst) {
            return frame.post_error(zwlr_screencopy_frame_v1::Error::AlreadyUsed, "the frame was already copied");
        }
        let (_, _, w, h) = data.rect;
        let ok = data.rect.2 > 0
            && buffer.data::<ShmBuffer>().is_some_and(|b| b.width as u32 == w && b.height as u32 == h && b.stride as u32 == w * 4 && matches!(b.format, Format::Xrgb8888 | Format::Argb8888));
        if !ok {
            return frame.post_error(zwlr_screencopy_frame_v1::Error::InvalidBuffer, "the buffer does not match the advertised shm buffer");
        }
        state.screencopies.push(Pending { frame: frame.clone(), buffer });
    }
}

impl State {
    /// Called after every event loop pass: renders the scene for the requested copies (one render per cursor setting) and answers them.
    pub fn process_screencopies(&mut self) {
        self.process_image_copies();
        self.screencopies.retain(|p| p.frame.is_alive() && p.buffer.is_alive());
        if self.screencopies.is_empty() {
            return;
        }
        let pending = std::mem::take(&mut self.screencopies);
        let mut shots: [Option<Option<(u32, u32, Vec<u8>)>>; 2] = [None, None];
        for p in pending {
            let Some(data) = p.frame.data::<FrameData>() else { continue };
            let slot = data.overlay_cursor as usize;
            if shots[slot].is_none() {
                shots[slot] = Some(self.capture_screen(data.overlay_cursor));
            }
            let Some(Some((sw, _sh, pixels))) = &shots[slot] else {
                p.frame.failed();
                continue;
            };
            let Some(shm) = p.buffer.data::<ShmBuffer>() else { continue };
            let (_, _, w, h) = data.rect;
            if !write_pixels(shm, data.rect, pixels, *sw) {
                p.frame.failed();
                continue;
            }
            p.frame.flags(zwlr_screencopy_frame_v1::Flags::empty());
            if p.frame.version() >= 2 {
                p.frame.damage(0, 0, w, h);
            }
            let mut ts = libc::timespec { tv_sec: 0, tv_nsec: 0 };
            unsafe { libc::clock_gettime(libc::CLOCK_MONOTONIC, &mut ts) };
            let secs = ts.tv_sec as u64;
            p.frame.ready((secs >> 32) as u32, secs as u32, ts.tv_nsec as u32);
        }
    }
}

/// Copies the `rect` (x, y, w, h in pixels) of a BGRA screenshot `sw` pixels wide into an shm buffer (its stride may be larger than
/// the row); XRGB buffers get an opaque alpha. False when the pool was shrunk below the buffer.
pub(crate) fn write_pixels(shm: &ShmBuffer, rect: (u32, u32, u32, u32), pixels: &[u8], sw: u32) -> bool {
    let (x, y, w, h) = rect;
    shm.with_data_mut(|dst| {
        for row in 0..h as usize {
            let s = ((y as usize + row) * sw as usize + x as usize) * 4;
            let d = row * shm.stride as usize;
            dst[d..d + w as usize * 4].copy_from_slice(&pixels[s..s + w as usize * 4]);
            if shm.format == Format::Xrgb8888 {
                for px in dst[d..d + w as usize * 4].chunks_exact_mut(4) {
                    px[3] = 0xFF;
                }
            }
        }
    })
    .is_some()
}
