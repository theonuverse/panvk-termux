//! wp_viewporter / wp_viewport: crop (source rectangle) and scale (destination size) of a surface.
//! Both are double-buffered with wl_surface.commit; `Surf::logical_size` and the draw UVs read them.

use crate::compositor::SurfaceData;
use crate::state::State;
use wayland_protocols::wp::viewporter::server::{
    wp_viewport::{self, WpViewport},
    wp_viewporter::{self, WpViewporter},
};
use wayland_server::protocol::wl_surface::WlSurface;
use wayland_server::{Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New, Resource};

pub fn init(dh: &DisplayHandle) {
    dh.create_global::<State, WpViewporter, ()>(1, ());
}

impl GlobalDispatch<WpViewporter, ()> for State {
    fn bind(_: &mut Self, _: &DisplayHandle, _: &Client, res: New<WpViewporter>, _: &(), init: &mut DataInit<'_, Self>) {
        init.init(res, ());
    }
}

impl Dispatch<WpViewporter, ()> for State {
    fn request(_: &mut Self, _: &Client, vp: &WpViewporter, req: wp_viewporter::Request, _: &(), _: &DisplayHandle, init: &mut DataInit<'_, Self>) {
        if let wp_viewporter::Request::GetViewport { id, surface } = req {
            let mut s = surface.data::<SurfaceData>().unwrap().0.lock().unwrap();
            if s.viewport.is_some() {
                return vp.post_error(wp_viewporter::Error::ViewportExists, "surface already has a viewport");
            }
            s.viewport = Some(init.init(id, surface.clone()));
        }
    }
}

impl Dispatch<WpViewport, WlSurface> for State {
    fn request(_: &mut Self, _: &Client, vp: &WpViewport, req: wp_viewport::Request, surface: &WlSurface, _: &DisplayHandle, _: &mut DataInit<'_, Self>) {
        let mut s = surface.data::<SurfaceData>().unwrap().0.lock().unwrap();
        match req {
            wp_viewport::Request::SetSource { x, y, width, height } => {
                if x == -1.0 && y == -1.0 && width == -1.0 && height == -1.0 {
                    s.pending.vp_src = Some(None);
                } else if x < 0.0 || y < 0.0 || width <= 0.0 || height <= 0.0 {
                    return vp.post_error(wp_viewport::Error::BadValue, "invalid source rectangle");
                } else {
                    s.pending.vp_src = Some(Some([x, y, width, height]));
                }
            }
            wp_viewport::Request::SetDestination { width, height } => {
                if width == -1 && height == -1 {
                    s.pending.vp_dst = Some(None);
                } else if width <= 0 || height <= 0 {
                    return vp.post_error(wp_viewport::Error::BadValue, "invalid destination size");
                } else {
                    s.pending.vp_dst = Some(Some((width, height)));
                }
            }
            // destroying the viewport removes its effect at the next commit
            wp_viewport::Request::Destroy => {
                s.pending.vp_src = Some(None);
                s.pending.vp_dst = Some(None);
                s.viewport = None;
            }
            _ => {}
        }
    }
}
