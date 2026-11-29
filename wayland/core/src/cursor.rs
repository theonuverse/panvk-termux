//! The pointer image a client asked for: `wl_pointer.set_cursor` (a surface, or none to hide it) and `wp_cursor_shape_v1` (a named shape).
//! It applies while the client has pointer focus and goes back to the default when the focus changes.

use crate::state::State;
use wayland_protocols::wp::cursor_shape::v1::server::{
    wp_cursor_shape_device_v1::{self, WpCursorShapeDeviceV1},
    wp_cursor_shape_manager_v1::{self, WpCursorShapeManagerV1},
};
use wayland_server::protocol::{wl_pointer::WlPointer, wl_surface::WlSurface};
use wayland_server::{Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New, Resource, WEnum};

pub fn init(dh: &DisplayHandle) {
    dh.create_global::<State, WpCursorShapeManagerV1, ()>(2, ());
}

#[derive(Clone, Default, PartialEq)]
pub enum Cursor {
    /// nothing was asked for: the compositor's arrow
    #[default]
    Default,
    Hidden,
    /// a `wp_cursor_shape_device_v1.shape` value
    Shape(u32),
    Surface { surface: WlSurface, hotspot: (i32, i32) },
}

impl State {
    /// `pointer` belongs to the client that has pointer focus: it may set the cursor.
    pub(crate) fn pointer_may_set_cursor(&self, pointer: &WlPointer) -> bool {
        self.seat.pointer_focus().is_some_and(|f| f.client().map(|c| c.id()) == pointer.client().map(|c| c.id()))
    }
}

impl GlobalDispatch<WpCursorShapeManagerV1, ()> for State {
    fn bind(_: &mut Self, _: &DisplayHandle, _: &Client, res: New<WpCursorShapeManagerV1>, _: &(), init: &mut DataInit<'_, Self>) {
        init.init(res, ());
    }
}

impl Dispatch<WpCursorShapeManagerV1, ()> for State {
    fn request(_: &mut Self, _: &Client, _: &WpCursorShapeManagerV1, req: wp_cursor_shape_manager_v1::Request, _: &(), _: &DisplayHandle, init: &mut DataInit<'_, Self>) {
        match req {
            wp_cursor_shape_manager_v1::Request::GetPointer { cursor_shape_device, pointer } => {
                init.init(cursor_shape_device, Some(pointer));
            }
            // a tablet tool's cursor: accepted, shapes of tools are not shown yet
            wp_cursor_shape_manager_v1::Request::GetTabletToolV2 { cursor_shape_device, .. } => {
                init.init(cursor_shape_device, None);
            }
            _ => {}
        }
    }
}

impl Dispatch<WpCursorShapeDeviceV1, Option<WlPointer>> for State {
    fn request(state: &mut Self, _: &Client, dev: &WpCursorShapeDeviceV1, req: wp_cursor_shape_device_v1::Request, pointer: &Option<WlPointer>, _: &DisplayHandle, _: &mut DataInit<'_, Self>) {
        if let wp_cursor_shape_device_v1::Request::SetShape { shape, .. } = req {
            let WEnum::Value(shape) = shape else {
                return dev.post_error(wp_cursor_shape_device_v1::Error::InvalidShape, "unknown cursor shape");
            };
            if let Some(p) = pointer.as_ref().filter(|p| state.pointer_may_set_cursor(p)) {
                let _ = p;
                state.seat.cursor = Cursor::Shape(shape as u32);
                state.dirty = true;
            }
        }
    }
}

/// `wl_pointer.set_cursor`.
pub fn set_cursor(state: &mut State, pointer: &WlPointer, surface: Option<WlSurface>, hx: i32, hy: i32) {
    if !state.pointer_may_set_cursor(pointer) {
        return;
    }
    state.seat.cursor = match surface {
        Some(surface) => Cursor::Surface { surface, hotspot: (hx, hy) },
        None => Cursor::Hidden,
    };
    state.dirty = true;
}
