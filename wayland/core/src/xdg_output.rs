//! zxdg_output_manager_v1: logical position and size of the output, for toolkits that size windows by it.

use crate::state::State;
use wayland_protocols::xdg::xdg_output::zv1::server::{
    zxdg_output_manager_v1::{self, ZxdgOutputManagerV1},
    zxdg_output_v1::ZxdgOutputV1,
};
use wayland_server::protocol::wl_output::WlOutput;
use wayland_server::{Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New, Resource};

pub fn init(dh: &DisplayHandle) {
    dh.create_global::<State, ZxdgOutputManagerV1, ()>(3, ());
}

impl GlobalDispatch<ZxdgOutputManagerV1, ()> for State {
    fn bind(_: &mut Self, _: &DisplayHandle, _: &Client, res: New<ZxdgOutputManagerV1>, _: &(), init: &mut DataInit<'_, Self>) {
        init.init(res, ());
    }
}

impl Dispatch<ZxdgOutputManagerV1, ()> for State {
    fn request(state: &mut Self, _: &Client, _: &ZxdgOutputManagerV1, req: zxdg_output_manager_v1::Request, _: &(), _: &DisplayHandle, init: &mut DataInit<'_, Self>) {
        if let zxdg_output_manager_v1::Request::GetXdgOutput { id, output } = req {
            let xo = init.init(id, ());
            let (w, h) = state.logical_output();
            xo.logical_position(0, 0);
            xo.logical_size(w, h);
            // name and description are version 2 events; from version 3 on `wl_output.done` ends an update instead of `done`
            if xo.version() >= 2 {
                xo.name(crate::output::OUTPUT_NAME.into());
                xo.description("Termux Wayland output".into());
            }
            if xo.version() < 3 {
                xo.done();
            } else if output.version() >= 2 {
                output.done();
            }
            state.xdg_outputs.push((xo, output));
        }
    }
}

impl Dispatch<ZxdgOutputV1, ()> for State {
    fn request(_: &mut Self, _: &Client, _: &ZxdgOutputV1, _: wayland_protocols::xdg::xdg_output::zv1::server::zxdg_output_v1::Request, _: &(), _: &DisplayHandle, _: &mut DataInit<'_, Self>) {}
}

impl State {
    /// The output size or scale changed: the xdg_output of `output` follows (the caller sends `wl_output.done` afterwards).
    pub fn xdg_output_changed(&self, output: &WlOutput) {
        let (w, h) = self.logical_output();
        for (xo, o) in &self.xdg_outputs {
            if o == output {
                xo.logical_size(w, h);
                if xo.version() < 3 {
                    xo.done();
                }
            }
        }
    }
}
