//! wp_alpha_modifier_v1: a client-set opacity for a surface (and nothing else of the tree), applied at commit.

use crate::compositor::SurfaceData;
use crate::state::State;
use wayland_protocols::wp::alpha_modifier::v1::server::{
    wp_alpha_modifier_surface_v1::{self, WpAlphaModifierSurfaceV1},
    wp_alpha_modifier_v1::{self, WpAlphaModifierV1},
};
use wayland_server::protocol::wl_surface::WlSurface;
use wayland_server::{Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New, Resource};

pub fn init(dh: &DisplayHandle) {
    dh.create_global::<State, WpAlphaModifierV1, ()>(1, ());
}

pub struct AlphaData(WlSurface);

impl GlobalDispatch<WpAlphaModifierV1, ()> for State {
    fn bind(_: &mut Self, _: &DisplayHandle, _: &Client, res: New<WpAlphaModifierV1>, _: &(), init: &mut DataInit<'_, Self>) {
        init.init(res, ());
    }
}

impl Dispatch<WpAlphaModifierV1, ()> for State {
    fn request(_: &mut Self, _: &Client, mgr: &WpAlphaModifierV1, req: wp_alpha_modifier_v1::Request, _: &(), _: &DisplayHandle, init: &mut DataInit<'_, Self>) {
        if let wp_alpha_modifier_v1::Request::GetSurface { id, surface } = req {
            let mut s = surface.data::<SurfaceData>().unwrap().0.lock().unwrap();
            if s.has_alpha_modifier {
                return mgr.post_error(wp_alpha_modifier_v1::Error::AlreadyConstructed, "the surface already has an alpha modifier");
            }
            s.has_alpha_modifier = true;
            drop(s);
            init.init(id, AlphaData(surface));
        }
    }
}

impl Dispatch<WpAlphaModifierSurfaceV1, AlphaData> for State {
    fn request(_: &mut Self, _: &Client, _: &WpAlphaModifierSurfaceV1, req: wp_alpha_modifier_surface_v1::Request, data: &AlphaData, _: &DisplayHandle, _: &mut DataInit<'_, Self>) {
        if let wp_alpha_modifier_surface_v1::Request::SetMultiplier { factor } = req {
            data.0.data::<SurfaceData>().unwrap().0.lock().unwrap().pending.alpha = Some(factor as f32 / u32::MAX as f32);
        }
    }

    // destroying the object restores full opacity at the next commit
    fn destroyed(_: &mut Self, _: wayland_server::backend::ClientId, _: &WpAlphaModifierSurfaceV1, data: &AlphaData) {
        if let Some(d) = data.0.data::<SurfaceData>() {
            if let Ok(mut s) = d.0.lock() {
                s.has_alpha_modifier = false;
                s.pending.alpha = Some(1.0);
            }
        }
    }
}
