//! wp_single_pixel_buffer_manager_v1: a 1x1 buffer of one colour. Clients stretch it with wp_viewport to paint backgrounds and
//! dimming layers without allocating memory.

use crate::state::State;
use wayland_protocols::wp::single_pixel_buffer::v1::server::wp_single_pixel_buffer_manager_v1::{self, WpSinglePixelBufferManagerV1};
use wayland_server::protocol::wl_buffer::{self, WlBuffer};
use wayland_server::{Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New};

pub fn init(dh: &DisplayHandle) {
    dh.create_global::<State, WpSinglePixelBufferManagerV1, ()>(1, ());
}

/// The colour as premultiplied 8-bit B, G, R, A (the texture format of shm ARGB8888) and whether it is fully opaque.
pub struct SinglePixel {
    pub bgra: [u8; 4],
    pub opaque: bool,
}

impl GlobalDispatch<WpSinglePixelBufferManagerV1, ()> for State {
    fn bind(_: &mut Self, _: &DisplayHandle, _: &Client, res: New<WpSinglePixelBufferManagerV1>, _: &(), init: &mut DataInit<'_, Self>) {
        init.init(res, ());
    }
}

impl Dispatch<WpSinglePixelBufferManagerV1, ()> for State {
    fn request(_: &mut Self, _: &Client, _: &WpSinglePixelBufferManagerV1, req: wp_single_pixel_buffer_manager_v1::Request, _: &(), _: &DisplayHandle, init: &mut DataInit<'_, Self>) {
        if let wp_single_pixel_buffer_manager_v1::Request::CreateU32RgbaBuffer { id, r, g, b, a } = req {
            // 0xffffffff = 1.0; the values are already premultiplied by the alpha
            let to8 = |v: u32| (v >> 24) as u8;
            init.init(id, SinglePixel { bgra: [to8(b), to8(g), to8(r), to8(a)], opaque: a == u32::MAX });
        }
    }
}

impl Dispatch<WlBuffer, SinglePixel> for State {
    fn request(_: &mut Self, _: &Client, _: &WlBuffer, _: wl_buffer::Request, _: &SinglePixel, _: &DisplayHandle, _: &mut DataInit<'_, Self>) {}
}
