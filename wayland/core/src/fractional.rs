//! wp_fractional_scale_manager_v1 / wp_fractional_scale_v1: tells clients the exact output scale (in 120ths) so they render at
//! the real pixel density (buffer = logical size x scale, shown through wp_viewport) instead of an integer multiple.

use crate::state::State;
use wayland_protocols::wp::fractional_scale::v1::server::{
    wp_fractional_scale_manager_v1::{self, WpFractionalScaleManagerV1},
    wp_fractional_scale_v1::{self, WpFractionalScaleV1},
};
use wayland_server::protocol::wl_surface::WlSurface;
use wayland_server::{Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New, Resource};

pub fn init(dh: &DisplayHandle) {
    dh.create_global::<State, WpFractionalScaleManagerV1, ()>(1, ());
}

impl GlobalDispatch<WpFractionalScaleManagerV1, ()> for State {
    fn bind(_: &mut Self, _: &DisplayHandle, _: &Client, res: New<WpFractionalScaleManagerV1>, _: &(), init: &mut DataInit<'_, Self>) {
        init.init(res, ());
    }
}

impl Dispatch<WpFractionalScaleManagerV1, ()> for State {
    fn request(state: &mut Self, _: &Client, mgr: &WpFractionalScaleManagerV1, req: wp_fractional_scale_manager_v1::Request, _: &(), _: &DisplayHandle, init: &mut DataInit<'_, Self>) {
        if let wp_fractional_scale_manager_v1::Request::GetFractionalScale { id, surface } = req {
            state.fractional.retain(|(_, s)| s.is_alive());
            if state.fractional.iter().any(|(_, s)| *s == surface) {
                return mgr.post_error(wp_fractional_scale_manager_v1::Error::FractionalScaleExists, "surface already has a fractional scale object");
            }
            let fs = init.init(id, surface.clone());
            fs.preferred_scale(state.output_scale120 as u32);
            state.fractional.push((fs, surface));
        }
    }
}

impl Dispatch<WpFractionalScaleV1, WlSurface> for State {
    fn request(_: &mut Self, _: &Client, _: &WpFractionalScaleV1, _: wp_fractional_scale_v1::Request, _: &WlSurface, _: &DisplayHandle, _: &mut DataInit<'_, Self>) {}

    fn destroyed(state: &mut Self, _: wayland_server::backend::ClientId, fs: &WpFractionalScaleV1, _: &WlSurface) {
        state.fractional.retain(|(f, _)| f.id() != fs.id());
    }
}

impl State {
    /// The output scale changed: every surface with a fractional scale object hears it.
    pub fn send_preferred_scale(&mut self) {
        self.fractional.retain(|(f, _)| f.is_alive());
        for (f, _) in &self.fractional {
            f.preferred_scale(self.output_scale120 as u32);
        }
    }
}
