//! xdg-decoration: always server-side. Fullscreen/maximized windows get no frame yet; the mode is what clients
//! need to stop drawing their own title bar.

use crate::state::State;
use crate::xdg::{send_configure, ToplevelData};
use wayland_protocols::xdg::decoration::zv1::server::{
    zxdg_decoration_manager_v1::{self, ZxdgDecorationManagerV1},
    zxdg_toplevel_decoration_v1::{self, Mode, ZxdgToplevelDecorationV1},
};
use wayland_server::protocol::wl_surface::WlSurface;
use wayland_server::{Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New, Resource};

pub fn init(dh: &DisplayHandle) {
    dh.create_global::<State, ZxdgDecorationManagerV1, ()>(1, ());
}

pub struct DecoData(WlSurface);

impl GlobalDispatch<ZxdgDecorationManagerV1, ()> for State {
    fn bind(_: &mut Self, _: &DisplayHandle, _: &Client, res: New<ZxdgDecorationManagerV1>, _: &(), init: &mut DataInit<'_, Self>) {
        init.init(res, ());
    }
}

impl Dispatch<ZxdgDecorationManagerV1, ()> for State {
    fn request(state: &mut Self, _: &Client, _: &ZxdgDecorationManagerV1, req: zxdg_decoration_manager_v1::Request, _: &(), _: &DisplayHandle, init: &mut DataInit<'_, Self>) {
        if let zxdg_decoration_manager_v1::Request::GetToplevelDecoration { id, toplevel } = req {
            let surface = toplevel.data::<ToplevelData>().unwrap().0.clone();
            let d = init.init(id, DecoData(surface.clone()));
            d.configure(Mode::ServerSide);
            {
                let mut s = surface.data::<crate::compositor::SurfaceData>().unwrap().0.lock().unwrap();
                s.xdg.win.deco_server = true;
                s.xdg.win.deco_asked = true;
            }
            // the decoration configure is only applied together with an xdg_surface.configure
            if surface.data::<crate::compositor::SurfaceData>().unwrap().0.lock().unwrap().xdg.initial_sent {
                send_configure(state, &surface);
            }
        }
    }
}

impl Dispatch<ZxdgToplevelDecorationV1, DecoData> for State {
    fn request(state: &mut Self, _: &Client, d: &ZxdgToplevelDecorationV1, req: zxdg_toplevel_decoration_v1::Request, data: &DecoData, _: &DisplayHandle, _: &mut DataInit<'_, Self>) {
        use zxdg_toplevel_decoration_v1::Request as R;
        // the client's preference is honoured (a client that draws its own title bar says client side); no preference = server side
        let mode = match req {
            R::SetMode { mode: wayland_server::WEnum::Value(Mode::ClientSide) } => Mode::ClientSide,
            R::SetMode { .. } | R::UnsetMode => Mode::ServerSide,
            _ => return,
        };
        d.configure(mode);
        data.0.data::<crate::compositor::SurfaceData>().unwrap().0.lock().unwrap().xdg.win.deco_server = mode == Mode::ServerSide;
        send_configure(state, &data.0);
        state.dirty = true;
    }
}
