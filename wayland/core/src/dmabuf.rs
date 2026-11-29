//! zwp_linux_dmabuf_v1 (version 4): single-plane LINEAR ARGB/XRGB/ABGR/XBGR8888 buffers, with feedback (format table, main device).
//! The import into Vulkan happens at commit (see compositor.rs); here only the protocol is validated.

use crate::render::{DRM_FORMAT_ABGR8888, DRM_FORMAT_ARGB8888, DRM_FORMAT_MOD_INVALID, DRM_FORMAT_MOD_LINEAR, DRM_FORMAT_XBGR8888, DRM_FORMAT_XRGB8888};
use crate::state::State;
use std::os::fd::{AsRawFd, OwnedFd};
use std::sync::Mutex;
use std::os::fd::AsFd;
use wayland_protocols::wp::linux_dmabuf::zv1::server::{
    zwp_linux_dmabuf_feedback_v1::{self, ZwpLinuxDmabufFeedbackV1},
    zwp_linux_buffer_params_v1::{self, Error as ParamsError, ZwpLinuxBufferParamsV1},
    zwp_linux_dmabuf_v1::{self, ZwpLinuxDmabufV1},
};
use wayland_server::protocol::wl_buffer::{self, WlBuffer};
use wayland_server::{Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New, Resource, WEnum};

pub const FORMATS: [u32; 4] = [DRM_FORMAT_ARGB8888, DRM_FORMAT_XRGB8888, DRM_FORMAT_ABGR8888, DRM_FORMAT_XBGR8888];
const MODIFIERS: [u64; 2] = [DRM_FORMAT_MOD_LINEAR, DRM_FORMAT_MOD_INVALID];

/// The render device clients are told to use: `/dev/dri/renderD128` (226:128). The phone has no DRM node; the shim in `shim/`
/// provides one for programs that insist on opening it (Chromium, Electron, Xwayland's glamor).
pub const RENDER_DEV: u64 = (226 << 8) | 128;

/// The format table of the feedback: one 16-byte entry (format, padding, modifier) per format and modifier.
fn format_table() -> Vec<u8> {
    let mut t = Vec::with_capacity(FORMATS.len() * MODIFIERS.len() * 16);
    for f in FORMATS {
        for m in MODIFIERS {
            t.extend_from_slice(&f.to_le_bytes());
            t.extend_from_slice(&0u32.to_le_bytes());
            t.extend_from_slice(&m.to_le_bytes());
        }
    }
    t
}

/// Sends the whole feedback: the table, the main device and one tranche with every entry.
fn send_feedback(fb: &ZwpLinuxDmabufFeedbackV1) {
    let table = format_table();
    if let Ok(fd) = crate::memfd::sealed(c"twl-dmabuf-formats", &table) {
        fb.format_table(fd.as_fd(), table.len() as u32);
    }
    let dev = RENDER_DEV.to_ne_bytes().to_vec();
    fb.main_device(dev.clone());
    fb.tranche_target_device(dev);
    fb.tranche_flags(zwp_linux_dmabuf_feedback_v1::TrancheFlags::empty());
    let indices: Vec<u8> = (0..(FORMATS.len() * MODIFIERS.len()) as u16).flat_map(|i| i.to_ne_bytes()).collect();
    fb.tranche_formats(indices);
    fb.tranche_done();
    fb.done();
}

/// Advertised only when the renderer can import dma-bufs (or in protocol tests).
pub fn init(dh: &DisplayHandle) {
    dh.create_global::<State, ZwpLinuxDmabufV1, ()>(4, ());
}

pub struct DmabufBuffer {
    pub fd: OwnedFd,
    pub width: i32,
    pub height: i32,
    pub format: u32,
    pub offset: u32,
    pub stride: u32,
    pub modifier: u64,
}

struct Plane {
    fd: OwnedFd,
    offset: u32,
    stride: u32,
    modifier: u64,
}

#[derive(Default)]
pub struct Params {
    plane: Option<Plane>,
    used: bool,
}
pub struct ParamsData(Mutex<Params>);

impl GlobalDispatch<ZwpLinuxDmabufV1, ()> for State {
    fn bind(_: &mut Self, _: &DisplayHandle, _: &Client, res: New<ZwpLinuxDmabufV1>, _: &(), init: &mut DataInit<'_, Self>) {
        let d = init.init(res, ());
        // version 4 clients use the feedback object instead of these events
        if d.version() < 4 {
            for f in FORMATS {
                if d.version() >= 3 {
                    for m in MODIFIERS {
                        d.modifier(f, (m >> 32) as u32, m as u32);
                    }
                } else {
                    d.format(f);
                }
            }
        }
    }
}

impl Dispatch<ZwpLinuxDmabufV1, ()> for State {
    fn request(_: &mut Self, _: &Client, _: &ZwpLinuxDmabufV1, req: zwp_linux_dmabuf_v1::Request, _: &(), _: &DisplayHandle, init: &mut DataInit<'_, Self>) {
        match req {
            zwp_linux_dmabuf_v1::Request::CreateParams { params_id } => {
                init.init(params_id, ParamsData(Mutex::new(Params::default())));
            }
            // there is no scanout path, so every surface gets the default feedback
            zwp_linux_dmabuf_v1::Request::GetDefaultFeedback { id } | zwp_linux_dmabuf_v1::Request::GetSurfaceFeedback { id, .. } => {
                send_feedback(&init.init(id, ()));
            }
            _ => {}
        }
    }
}

/// Checks a finished params object. `Err(None)` = the buffer cannot be created (failed event), `Err(Some(..))` = protocol error.
fn validate(p: &mut Params, w: i32, h: i32, format: u32, flags: WEnum<zwp_linux_buffer_params_v1::Flags>) -> Result<DmabufBuffer, Option<(ParamsError, &'static str)>> {
    if p.used {
        return Err(Some((ParamsError::AlreadyUsed, "params already used")));
    }
    p.used = true;
    let Some(plane) = p.plane.take() else { return Err(Some((ParamsError::Incomplete, "no plane added"))) };
    if w <= 0 || h <= 0 {
        return Err(Some((ParamsError::InvalidDimensions, "width and height must be positive")));
    }
    if !FORMATS.contains(&format) {
        return Err(Some((ParamsError::InvalidFormat, "format not advertised")));
    }
    let no_flags = matches!(flags, WEnum::Value(f) if f.is_empty()) || matches!(flags, WEnum::Unknown(0));
    if !no_flags || !MODIFIERS.contains(&plane.modifier) || (plane.stride as i64) < w as i64 * 4 {
        return Err(None);
    }
    // dma-buf fds support lseek(SEEK_END) for their size
    let size = unsafe { libc::lseek(plane.fd.as_raw_fd(), 0, libc::SEEK_END) };
    if size >= 0 && (plane.offset as i64) + (plane.stride as i64) * (h as i64) > size {
        return Err(Some((ParamsError::OutOfBounds, "buffer exceeds the dma-buf size")));
    }
    Ok(DmabufBuffer { fd: plane.fd, width: w, height: h, format, offset: plane.offset, stride: plane.stride, modifier: plane.modifier })
}

impl Dispatch<ZwpLinuxDmabufFeedbackV1, ()> for State {
    fn request(_: &mut Self, _: &Client, _: &ZwpLinuxDmabufFeedbackV1, _: zwp_linux_dmabuf_feedback_v1::Request, _: &(), _: &DisplayHandle, _: &mut DataInit<'_, Self>) {}
}

impl Dispatch<ZwpLinuxBufferParamsV1, ParamsData> for State {
    fn request(_: &mut Self, client: &Client, params: &ZwpLinuxBufferParamsV1, req: zwp_linux_buffer_params_v1::Request, data: &ParamsData, dh: &DisplayHandle, init: &mut DataInit<'_, Self>) {
        use zwp_linux_buffer_params_v1::Request as R;
        let mut p = data.0.lock().unwrap();
        match req {
            R::Add { fd, plane_idx, offset, stride, modifier_hi, modifier_lo } => {
                if p.used {
                    return params.post_error(ParamsError::AlreadyUsed, "params already used");
                }
                if plane_idx != 0 {
                    // only single-plane formats are advertised
                    return params.post_error(ParamsError::PlaneIdx, "only plane 0 exists for the advertised formats");
                }
                if p.plane.is_some() {
                    return params.post_error(ParamsError::PlaneSet, "plane 0 already set");
                }
                p.plane = Some(Plane { fd, offset, stride, modifier: ((modifier_hi as u64) << 32) | modifier_lo as u64 });
            }
            R::Create { width, height, format, flags } => match validate(&mut p, width, height, format, flags) {
                Ok(buf) => match client.create_resource::<WlBuffer, DmabufBuffer, State>(dh, 1, buf) {
                    Ok(b) => params.created(&b),
                    Err(_) => params.failed(),
                },
                Err(None) => params.failed(),
                Err(Some((code, msg))) => params.post_error(code, msg),
            },
            R::CreateImmed { buffer_id, width, height, format, flags } => match validate(&mut p, width, height, format, flags) {
                Ok(buf) => {
                    init.init(buffer_id, buf);
                }
                Err(None) => params.post_error(ParamsError::InvalidWlBuffer, "cannot create this dma-buf buffer"),
                Err(Some((code, msg))) => params.post_error(code, msg),
            },
            _ => {}
        }
    }
}

impl Dispatch<WlBuffer, DmabufBuffer> for State {
    fn request(_: &mut Self, _: &Client, _: &WlBuffer, _: wl_buffer::Request, _: &DmabufBuffer, _: &DisplayHandle, _: &mut DataInit<'_, Self>) {}
}
