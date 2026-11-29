//! Small desktop-integration protocols that carry hints and need no rendering: content type, dialogs, system bell, toplevel icons.

use crate::compositor::SurfaceData;
use crate::state::State;
use wayland_protocols::wp::content_type::v1::server::{
    wp_content_type_manager_v1::{self, WpContentTypeManagerV1},
    wp_content_type_v1::{self, WpContentTypeV1},
};
use wayland_protocols::xdg::dialog::v1::server::{
    xdg_dialog_v1::{self, XdgDialogV1},
    xdg_wm_dialog_v1::{self, XdgWmDialogV1},
};
use wayland_protocols::xdg::system_bell::v1::server::xdg_system_bell_v1::{self, XdgSystemBellV1};
use wayland_protocols::xdg::toplevel_icon::v1::server::{
    xdg_toplevel_icon_manager_v1::{self, XdgToplevelIconManagerV1},
    xdg_toplevel_icon_v1::{self, XdgToplevelIconV1},
};
use wayland_server::protocol::wl_surface::WlSurface;
use wayland_server::{Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New, Resource, WEnum};

pub fn init(dh: &DisplayHandle) {
    dh.create_global::<State, WpContentTypeManagerV1, ()>(1, ());
    dh.create_global::<State, XdgWmDialogV1, ()>(1, ());
    dh.create_global::<State, XdgSystemBellV1, ()>(1, ());
    dh.create_global::<State, XdgToplevelIconManagerV1, ()>(1, ());
}

fn surf(s: &WlSurface) -> std::sync::MutexGuard<'_, crate::compositor::Surf> {
    s.data::<SurfaceData>().expect("wl_surface data").0.lock().unwrap()
}

macro_rules! simple_global {
    ($iface:ty) => {
        impl GlobalDispatch<$iface, ()> for State {
            fn bind(_: &mut Self, _: &DisplayHandle, _: &Client, res: New<$iface>, _: &(), init: &mut DataInit<'_, Self>) {
                init.init(res, ());
            }
        }
    };
}
simple_global!(WpContentTypeManagerV1);
simple_global!(XdgWmDialogV1);
simple_global!(XdgSystemBellV1);

// ---- wp_content_type_v1 -------------------------------------------------------------------------

/// What the client says it shows (none, photo, video, game); kept per surface for compositors that adapt (here: informational).
pub struct ContentTypeData(WlSurface);

impl Dispatch<WpContentTypeManagerV1, ()> for State {
    fn request(_: &mut Self, _: &Client, mgr: &WpContentTypeManagerV1, req: wp_content_type_manager_v1::Request, _: &(), _: &DisplayHandle, init: &mut DataInit<'_, Self>) {
        if let wp_content_type_manager_v1::Request::GetSurfaceContentType { id, surface } = req {
            if surf(&surface).has_content_type {
                return mgr.post_error(wp_content_type_manager_v1::Error::AlreadyConstructed, "surface already has a content type object");
            }
            surf(&surface).has_content_type = true;
            init.init(id, ContentTypeData(surface));
        }
    }
}

impl Dispatch<WpContentTypeV1, ContentTypeData> for State {
    fn request(_: &mut Self, _: &Client, _: &WpContentTypeV1, req: wp_content_type_v1::Request, data: &ContentTypeData, _: &DisplayHandle, _: &mut DataInit<'_, Self>) {
        if let wp_content_type_v1::Request::SetContentType { content_type } = req {
            surf(&data.0).content_type = match content_type {
                WEnum::Value(t) => t as u32,
                WEnum::Unknown(u) => u,
            };
        }
    }

    fn destroyed(_: &mut Self, _: wayland_server::backend::ClientId, _: &WpContentTypeV1, data: &ContentTypeData) {
        if let Some(d) = data.0.data::<SurfaceData>() {
            if let Ok(mut s) = d.0.lock() {
                s.has_content_type = false;
                s.content_type = 0;
            }
        }
    }
}

// ---- xdg_dialog_v1 ------------------------------------------------------------------------------

pub struct DialogData(WlSurface);

impl Dispatch<XdgWmDialogV1, ()> for State {
    fn request(_: &mut Self, _: &Client, mgr: &XdgWmDialogV1, req: xdg_wm_dialog_v1::Request, _: &(), _: &DisplayHandle, init: &mut DataInit<'_, Self>) {
        if let xdg_wm_dialog_v1::Request::GetXdgDialog { id, toplevel } = req {
            let Some(top) = toplevel.data::<crate::xdg::ToplevelData>().map(|t| t.0.clone()) else { return };
            if surf(&top).xdg.has_dialog {
                return mgr.post_error(xdg_wm_dialog_v1::Error::AlreadyUsed, "the toplevel already has a dialog object");
            }
            surf(&top).xdg.has_dialog = true;
            init.init(id, DialogData(top));
        }
    }
}

impl Dispatch<XdgDialogV1, DialogData> for State {
    fn request(_: &mut Self, _: &Client, _: &XdgDialogV1, req: xdg_dialog_v1::Request, data: &DialogData, _: &DisplayHandle, _: &mut DataInit<'_, Self>) {
        match req {
            xdg_dialog_v1::Request::SetModal => surf(&data.0).xdg.modal = true,
            xdg_dialog_v1::Request::UnsetModal => surf(&data.0).xdg.modal = false,
            _ => {}
        }
    }

    fn destroyed(_: &mut Self, _: wayland_server::backend::ClientId, _: &XdgDialogV1, data: &DialogData) {
        if let Some(d) = data.0.data::<SurfaceData>() {
            if let Ok(mut s) = d.0.lock() {
                s.xdg.has_dialog = false;
                s.xdg.modal = false;
            }
        }
    }
}

// ---- xdg_system_bell_v1 -------------------------------------------------------------------------

impl Dispatch<XdgSystemBellV1, ()> for State {
    fn request(state: &mut Self, _: &Client, _: &XdgSystemBellV1, req: xdg_system_bell_v1::Request, _: &(), _: &DisplayHandle, _: &mut DataInit<'_, Self>) {
        if let xdg_system_bell_v1::Request::Ring { .. } = req {
            if let Some(out) = &state.bell_out {
                out();
            }
        }
    }
}

// ---- xdg_toplevel_icon_v1 -----------------------------------------------------------------------

impl GlobalDispatch<XdgToplevelIconManagerV1, ()> for State {
    fn bind(_: &mut Self, _: &DisplayHandle, _: &Client, res: New<XdgToplevelIconManagerV1>, _: &(), init: &mut DataInit<'_, Self>) {
        let m = init.init(res, ());
        m.icon_size(64);
        m.done();
    }
}

impl Dispatch<XdgToplevelIconManagerV1, ()> for State {
    fn request(_: &mut Self, _: &Client, _: &XdgToplevelIconManagerV1, req: xdg_toplevel_icon_manager_v1::Request, _: &(), _: &DisplayHandle, init: &mut DataInit<'_, Self>) {
        match req {
            xdg_toplevel_icon_manager_v1::Request::CreateIcon { id } => {
                init.init(id, std::sync::Mutex::new(String::new()));
            }
            // the icon is remembered by name only: no panel shows it yet
            xdg_toplevel_icon_manager_v1::Request::SetIcon { toplevel, icon } => {
                let Some(top) = toplevel.data::<crate::xdg::ToplevelData>().map(|t| t.0.clone()) else { return };
                surf(&top).xdg.icon_name = icon.and_then(|i| i.data::<std::sync::Mutex<String>>().map(|n| n.lock().unwrap().clone())).unwrap_or_default();
            }
            _ => {}
        }
    }
}

impl Dispatch<XdgToplevelIconV1, std::sync::Mutex<String>> for State {
    fn request(_: &mut Self, _: &Client, _: &XdgToplevelIconV1, req: xdg_toplevel_icon_v1::Request, name: &std::sync::Mutex<String>, _: &DisplayHandle, _: &mut DataInit<'_, Self>) {
        if let xdg_toplevel_icon_v1::Request::SetName { icon_name } = req {
            *name.lock().unwrap() = icon_name;
        }
    }
}
