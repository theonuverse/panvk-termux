//! wp_tearing_control_v1: the Vulkan Wayland WSI offers VK_PRESENT_MODE_IMMEDIATE only when the compositor has this
//! global. The hint is accepted and ignored: the compositor always presents the newest frame without waiting
//! (mailbox style), so an "async" client gets what it asked for and a "vsync" client is not tearing-affected.

use crate::compositor::SurfaceData;
use crate::state::State;
use wayland_protocols::wp::tearing_control::v1::server::{
    wp_tearing_control_manager_v1::{self, WpTearingControlManagerV1},
    wp_tearing_control_v1::{self, WpTearingControlV1},
};
use wayland_server::protocol::wl_surface::WlSurface;
use wayland_server::{Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New, Resource};

pub fn init(dh: &DisplayHandle) {
    dh.create_global::<State, WpTearingControlManagerV1, ()>(1, ());
}

impl GlobalDispatch<WpTearingControlManagerV1, ()> for State {
    fn bind(_: &mut Self, _: &DisplayHandle, _: &Client, res: New<WpTearingControlManagerV1>, _: &(), init: &mut DataInit<'_, Self>) {
        init.init(res, ());
    }
}

impl Dispatch<WpTearingControlManagerV1, ()> for State {
    fn request(_: &mut Self, _: &Client, mgr: &WpTearingControlManagerV1, req: wp_tearing_control_manager_v1::Request, _: &(), _: &DisplayHandle, init: &mut DataInit<'_, Self>) {
        if let wp_tearing_control_manager_v1::Request::GetTearingControl { id, surface } = req {
            let mut s = surface.data::<SurfaceData>().unwrap().0.lock().unwrap();
            if s.has_tearing_control {
                return mgr.post_error(wp_tearing_control_manager_v1::Error::TearingControlExists, "surface already has a tearing control");
            }
            s.has_tearing_control = true;
            init.init(id, surface.clone());
        }
    }
}

impl Dispatch<WpTearingControlV1, WlSurface> for State {
    fn request(_: &mut Self, _: &Client, _: &WpTearingControlV1, _: wp_tearing_control_v1::Request, _: &WlSurface, _: &DisplayHandle, _: &mut DataInit<'_, Self>) {}

    fn destroyed(_: &mut Self, _: wayland_server::backend::ClientId, _: &WpTearingControlV1, surface: &WlSurface) {
        if let Some(d) = surface.data::<SurfaceData>() {
            if let Ok(mut s) = d.0.try_lock() {
                s.has_tearing_control = false;
            }
        }
    }
}
