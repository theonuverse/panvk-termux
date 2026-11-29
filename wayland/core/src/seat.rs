//! wl_seat with pointer, keyboard and touch capabilities (events come in step 3).

use crate::state::State;
use wayland_server::protocol::wl_seat::{self, Capability, WlSeat};
use wayland_server::{Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New};

pub fn init(dh: &DisplayHandle) {
    dh.create_global::<State, WlSeat, ()>(7, ());
}

impl GlobalDispatch<WlSeat, ()> for State {
    fn bind(_: &mut Self, _: &DisplayHandle, _: &Client, res: New<WlSeat>, _: &(), init: &mut DataInit<'_, Self>) {
        let seat = init.init(res, ());
        seat.capabilities(Capability::Pointer | Capability::Keyboard | Capability::Touch);
        seat.name("seat0".into());
    }
}

impl Dispatch<WlSeat, ()> for State {
    fn request(_: &mut Self, _: &Client, _: &WlSeat, _: wl_seat::Request, _: &(), _: &DisplayHandle, _: &mut DataInit<'_, Self>) {}
}
