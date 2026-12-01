//! wl_output: one fixed output.

use crate::state::State;
use wayland_server::protocol::wl_output::{self, Mode, Subpixel, Transform, WlOutput};
use wayland_server::{Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New, Resource};

pub fn init(dh: &DisplayHandle) {
    dh.create_global::<State, WlOutput, ()>(4, ());
}

impl GlobalDispatch<WlOutput, ()> for State {
    fn bind(state: &mut Self, _: &DisplayHandle, _: &Client, res: New<WlOutput>, _: &(), init: &mut DataInit<'_, Self>) {
        let o = init.init(res, ());
        let (w, h) = state.output_size;
        o.geometry(0, 0, 0, 0, Subpixel::Unknown, "panvk-termux".into(), "output".into(), Transform::Normal);
        o.mode(Mode::Current | Mode::Preferred, w, h, state.output_refresh_mhz);
        // only events the bound version has: a client with an older listener table aborts on unknown opcodes
        let v = o.version();
        if v >= 2 {
            o.scale((state.output_scale120 + 119) / 120);
        }
        if v >= 4 {
            o.name("TWL-1".into());
            o.description("Termux Wayland output".into());
        }
        if v >= 2 {
            o.done();
        }
        crate::workspaces::output_bound(state, &o);
        state.outputs.push(o);
    }
}

impl Dispatch<WlOutput, ()> for State {
    fn request(_: &mut Self, _: &Client, _: &WlOutput, _: wl_output::Request, _: &(), _: &DisplayHandle, _: &mut DataInit<'_, Self>) {}
}
