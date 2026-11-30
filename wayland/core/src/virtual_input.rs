//! zwlr_virtual_pointer_v1 and zwp_virtual_keyboard_v1: tools such as wtype, ydotool-style remote input and VNC servers inject
//! input through them. Pointer input behaves like a mouse (it moves the one pointer, buttons and scrolling reach the focused
//! client). A virtual keyboard brings its own keymap: while it types, the focused client holds that keymap (`State::vk_key`),
//! afterwards (or on the next real key / focus change) the seat's keymap is restored.

use crate::state::State;
use std::os::fd::{AsFd, OwnedFd};
use std::sync::Mutex;
use wayland_protocols_misc::zwp_virtual_keyboard_v1::server::{
    zwp_virtual_keyboard_manager_v1::{self, ZwpVirtualKeyboardManagerV1},
    zwp_virtual_keyboard_v1::{self, ZwpVirtualKeyboardV1},
};
use wayland_protocols_wlr::virtual_pointer::v1::server::{
    zwlr_virtual_pointer_manager_v1::{self, ZwlrVirtualPointerManagerV1},
    zwlr_virtual_pointer_v1::{self, ZwlrVirtualPointerV1},
};
use wayland_server::protocol::wl_pointer::{Axis, ButtonState};
use wayland_server::{Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New, Resource, WEnum};

pub fn init(dh: &DisplayHandle) {
    dh.create_global::<State, ZwlrVirtualPointerManagerV1, ()>(2, ());
    dh.create_global::<State, ZwpVirtualKeyboardManagerV1, ()>(1, ());
}

// ---- virtual pointer -----------------------------------------------------------------------------------------------------------

/// Scroll collected until the frame request.
#[derive(Default)]
pub struct PointerData {
    axis: Mutex<(f64, f64, bool)>,
}

impl GlobalDispatch<ZwlrVirtualPointerManagerV1, ()> for State {
    fn bind(_: &mut Self, _: &DisplayHandle, _: &Client, res: New<ZwlrVirtualPointerManagerV1>, _: &(), init: &mut DataInit<'_, Self>) {
        init.init(res, ());
    }
}

impl Dispatch<ZwlrVirtualPointerManagerV1, ()> for State {
    fn request(_: &mut Self, _: &Client, _: &ZwlrVirtualPointerManagerV1, req: zwlr_virtual_pointer_manager_v1::Request, _: &(), _: &DisplayHandle, init: &mut DataInit<'_, Self>) {
        match req {
            zwlr_virtual_pointer_manager_v1::Request::CreateVirtualPointer { id, .. } | zwlr_virtual_pointer_manager_v1::Request::CreateVirtualPointerWithOutput { id, .. } => {
                init.init(id, PointerData::default());
            }
            _ => {}
        }
    }
}

impl Dispatch<ZwlrVirtualPointerV1, PointerData> for State {
    fn request(state: &mut Self, _: &Client, vp: &ZwlrVirtualPointerV1, req: zwlr_virtual_pointer_v1::Request, data: &PointerData, _: &DisplayHandle, _: &mut DataInit<'_, Self>) {
        use zwlr_virtual_pointer_v1::Request as R;
        match req {
            R::Motion { time, dx, dy } => {
                let (w, h) = state.logical_output();
                let (x, y) = state.seat.pos;
                state.pointer_motion(time, (x + dx).clamp(0.0, (w - 1).max(0) as f64), (y + dy).clamp(0.0, (h - 1).max(0) as f64));
            }
            R::MotionAbsolute { time, x, y, x_extent, y_extent } => {
                if x_extent == 0 || y_extent == 0 {
                    return;
                }
                let (w, h) = state.logical_output();
                state.pointer_motion(time, x.min(x_extent) as f64 / x_extent as f64 * (w - 1).max(0) as f64, y.min(y_extent) as f64 / y_extent as f64 * (h - 1).max(0) as f64);
            }
            R::Button { time, button, state: st } => state.pointer_button(time, button, matches!(st, WEnum::Value(ButtonState::Pressed))),
            R::Axis { axis, value, .. } => {
                let mut a = data.axis.lock().unwrap();
                match axis {
                    WEnum::Value(Axis::HorizontalScroll) => a.0 += value,
                    WEnum::Value(Axis::VerticalScroll) => a.1 += value,
                    _ => return vp.post_error(zwlr_virtual_pointer_v1::Error::InvalidAxis, "invalid axis"),
                }
                a.2 = true;
            }
            R::AxisDiscrete { axis, value, .. } => {
                let mut a = data.axis.lock().unwrap();
                match axis {
                    WEnum::Value(Axis::HorizontalScroll) => a.0 += value,
                    WEnum::Value(Axis::VerticalScroll) => a.1 += value,
                    _ => return vp.post_error(zwlr_virtual_pointer_v1::Error::InvalidAxis, "invalid axis"),
                }
                a.2 = true;
            }
            R::Frame => {
                let (dx, dy, any) = std::mem::take(&mut *data.axis.lock().unwrap());
                if any {
                    let t = state.start.elapsed().as_millis() as u32;
                    state.pointer_axis(t, dx, dy);
                }
            }
            _ => {} // axis_source, axis_stop, destroy: nothing to keep
        }
    }
}

// ---- virtual keyboard ----------------------------------------------------------------------------------------------------------

#[derive(Default)]
pub struct KeyboardData {
    keymap: Mutex<Option<(std::sync::Arc<OwnedFd>, u32)>>,
}

impl GlobalDispatch<ZwpVirtualKeyboardManagerV1, ()> for State {
    fn bind(_: &mut Self, _: &DisplayHandle, _: &Client, res: New<ZwpVirtualKeyboardManagerV1>, _: &(), init: &mut DataInit<'_, Self>) {
        init.init(res, ());
    }
}

impl Dispatch<ZwpVirtualKeyboardManagerV1, ()> for State {
    fn request(_: &mut Self, _: &Client, _: &ZwpVirtualKeyboardManagerV1, req: zwp_virtual_keyboard_manager_v1::Request, _: &(), _: &DisplayHandle, init: &mut DataInit<'_, Self>) {
        if let zwp_virtual_keyboard_manager_v1::Request::CreateVirtualKeyboard { id, .. } = req {
            init.init(id, KeyboardData::default());
        }
    }
}

impl Dispatch<ZwpVirtualKeyboardV1, KeyboardData> for State {
    fn request(state: &mut Self, _: &Client, vk: &ZwpVirtualKeyboardV1, req: zwp_virtual_keyboard_v1::Request, data: &KeyboardData, _: &DisplayHandle, _: &mut DataInit<'_, Self>) {
        use zwp_virtual_keyboard_v1::Request as R;
        match req {
            R::Keymap { fd, size, .. } => {
                if size == 0 || size > 4 << 20 {
                    return vk.post_error(zwp_virtual_keyboard_v1::Error::NoKeymap, "invalid keymap size");
                }
                *data.keymap.lock().unwrap() = Some((std::sync::Arc::new(fd), size));
                // a keymap change while this keyboard is typing: the client must get the new one with the next key
                state.seat.vk_active = false;
            }
            R::Key { time, key, state: st } => {
                let Some((fd, size)) = data.keymap.lock().unwrap().clone() else {
                    return vk.post_error(zwp_virtual_keyboard_v1::Error::NoKeymap, "key before keymap");
                };
                state.vk_key(fd.as_fd(), size, time, key, st == 1);
            }
            R::Modifiers { mods_depressed, mods_latched, mods_locked, group } => {
                if data.keymap.lock().unwrap().is_none() {
                    return vk.post_error(zwp_virtual_keyboard_v1::Error::NoKeymap, "modifiers before keymap");
                }
                state.vk_modifiers(mods_depressed, mods_latched, mods_locked, group);
            }
            _ => {}
        }
    }

    fn destroyed(state: &mut State, _: wayland_server::backend::ClientId, _: &ZwpVirtualKeyboardV1, _: &KeyboardData) {
        state.vk_restore();
    }
}
