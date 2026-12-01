//! xwayland_shell_v1: how Xwayland tells the compositor which X11 window a wl_surface belongs to. Xwayland creates a surface for every
//! X window, gives it a 64-bit serial here (`set_serial`) and sends the same serial to the X11 window manager (a `WL_SURFACE_SERIAL`
//! client message, in the compositor's X connection). The two halves are matched by `State::xwayland_surface_for_serial`.
//!
//! The protocol is meant for Xwayland's own connection; this compositor does not tell clients apart, so any client may bind it (a
//! stray client could at most claim a serial that no X window uses).

use crate::compositor::SurfaceData;
use crate::state::State;
use wayland_protocols::xwayland::shell::v1::server::{
    xwayland_shell_v1::{self, XwaylandShellV1},
    xwayland_surface_v1::{self, XwaylandSurfaceV1},
};
use wayland_server::protocol::wl_surface::WlSurface;
use wayland_server::{Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New, Resource};

pub fn init(dh: &DisplayHandle) {
    dh.create_global::<State, XwaylandShellV1, ()>(1, ());
}

/// The role data of a surface that Xwayland made for an X window.
#[derive(Default, Clone)]
pub struct XwlSurf {
    /// the serial given by `set_serial`; final once set
    pub serial: Option<u64>,
    /// the X window paired with this surface (by serial), once the window manager has reported both halves
    pub x11: Option<crate::xwm::XId>,
    /// shown (as a window or an override-redirect surface)
    pub mapped: bool,
}

pub struct XwlData(WlSurface);

impl GlobalDispatch<XwaylandShellV1, ()> for State {
    fn bind(_: &mut Self, _: &DisplayHandle, _: &Client, res: New<XwaylandShellV1>, _: &(), init: &mut DataInit<'_, Self>) {
        init.init(res, ());
    }
}

impl Dispatch<XwaylandShellV1, ()> for State {
    fn request(_: &mut Self, _: &Client, shell: &XwaylandShellV1, req: xwayland_shell_v1::Request, _: &(), _: &DisplayHandle, init: &mut DataInit<'_, Self>) {
        if let xwayland_shell_v1::Request::GetXwaylandSurface { id, surface } = req {
            let mut s = surface.data::<SurfaceData>().unwrap().0.lock().unwrap();
            if s.xwl.is_some() {
                return shell.post_error(xwayland_shell_v1::Error::Role, "the surface already has an xwayland_surface_v1");
            }
            // a surface that is already an xdg toplevel / popup / layer surface cannot take the role
            if !matches!(s.xdg.role, crate::xdg::Role::None) || s.layer.is_some() || s.lock.is_some() {
                return shell.post_error(xwayland_shell_v1::Error::Role, "the surface already has a role");
            }
            s.xwl = Some(XwlSurf::default());
            drop(s);
            init.init(id, XwlData(surface));
        }
    }
}

impl Dispatch<XwaylandSurfaceV1, XwlData> for State {
    fn request(state: &mut Self, _: &Client, res: &XwaylandSurfaceV1, req: xwayland_surface_v1::Request, data: &XwlData, _: &DisplayHandle, _: &mut DataInit<'_, Self>) {
        match req {
            xwayland_surface_v1::Request::SetSerial { serial_lo, serial_hi } => {
                let serial = ((serial_hi as u64) << 32) | serial_lo as u64;
                if state.xwayland_surface_for_serial(serial).is_some() {
                    return res.post_error(xwayland_surface_v1::Error::InvalidSerial, "that serial is already used by another surface");
                }
                let mut s = data.0.data::<SurfaceData>().unwrap().0.lock().unwrap();
                let Some(x) = s.xwl.as_mut() else { return };
                if x.serial.is_some() {
                    return res.post_error(xwayland_surface_v1::Error::AlreadyAssociated, "the surface already has a serial");
                }
                x.serial = Some(serial);
                log::info!("xwayland_shell: surface serial {serial}");
                drop(s);
                state.xwayland_serials.push((serial, data.0.clone()));
                state.xwm_pair_all();
            }
            xwayland_surface_v1::Request::Destroy => {}
            _ => {}
        }
    }
}

impl State {
    /// The surface Xwayland associated with this serial (what the window manager learns from the X window's `WL_SURFACE_SERIAL` message).
    pub fn xwayland_surface_for_serial(&self, serial: u64) -> Option<WlSurface> {
        self.xwayland_serials.iter().find(|(s, w)| *s == serial && w.is_alive()).map(|(_, w)| w.clone())
    }
}
