//! zwp_pointer_gestures_v1 (v3): swipe, pinch and hold gestures. They come from the app (trackpad mode: two-finger pinch,
//! three-finger swipe) as `Input::Gesture` and go to the client under the pointer when the gesture begins; later events of the
//! same gesture follow that surface even if the pointer leaves it.

use crate::state::State;
use wayland_protocols::wp::pointer_gestures::zv1::server::{
    zwp_pointer_gesture_hold_v1::{self, ZwpPointerGestureHoldV1},
    zwp_pointer_gesture_pinch_v1::{self, ZwpPointerGesturePinchV1},
    zwp_pointer_gesture_swipe_v1::{self, ZwpPointerGestureSwipeV1},
    zwp_pointer_gestures_v1::{self, ZwpPointerGesturesV1},
};
use wayland_server::protocol::wl_surface::WlSurface;
use wayland_server::{Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New, Resource};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GestureKind {
    Swipe,
    Pinch,
    Hold,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum GesturePhase {
    Begin { fingers: u32 },
    /// dx/dy in output pixels; scale is relative to the start (1.0 = unchanged), rotation in degrees since the last update
    Update { dx: f64, dy: f64, scale: f64, rotation: f64 },
    End { cancelled: bool },
}

pub enum GestureObj {
    Swipe(ZwpPointerGestureSwipeV1),
    Pinch(ZwpPointerGesturePinchV1),
    Hold(ZwpPointerGestureHoldV1),
}

impl GestureObj {
    fn alive(&self) -> bool {
        match self {
            GestureObj::Swipe(o) => o.is_alive(),
            GestureObj::Pinch(o) => o.is_alive(),
            GestureObj::Hold(o) => o.is_alive(),
        }
    }
    fn id(&self) -> wayland_server::backend::ObjectId {
        match self {
            GestureObj::Swipe(o) => o.id(),
            GestureObj::Pinch(o) => o.id(),
            GestureObj::Hold(o) => o.id(),
        }
    }
    fn client_matches(&self, s: &WlSurface) -> bool {
        match self {
            GestureObj::Swipe(o) => crate::seat::same_client(o, s),
            GestureObj::Pinch(o) => crate::seat::same_client(o, s),
            GestureObj::Hold(o) => crate::seat::same_client(o, s),
        }
    }
}

pub fn init(dh: &DisplayHandle) {
    dh.create_global::<State, ZwpPointerGesturesV1, ()>(3, ());
}

impl GlobalDispatch<ZwpPointerGesturesV1, ()> for State {
    fn bind(_: &mut Self, _: &DisplayHandle, _: &Client, res: New<ZwpPointerGesturesV1>, _: &(), init: &mut DataInit<'_, Self>) {
        init.init(res, ());
    }
}

impl Dispatch<ZwpPointerGesturesV1, ()> for State {
    fn request(state: &mut Self, _: &Client, _: &ZwpPointerGesturesV1, req: zwp_pointer_gestures_v1::Request, _: &(), _: &DisplayHandle, init: &mut DataInit<'_, Self>) {
        match req {
            zwp_pointer_gestures_v1::Request::GetSwipeGesture { id, .. } => state.gestures.push(GestureObj::Swipe(init.init(id, ()))),
            zwp_pointer_gestures_v1::Request::GetPinchGesture { id, .. } => state.gestures.push(GestureObj::Pinch(init.init(id, ()))),
            zwp_pointer_gestures_v1::Request::GetHoldGesture { id, .. } => state.gestures.push(GestureObj::Hold(init.init(id, ()))),
            _ => {}
        }
    }
}

macro_rules! gesture_object {
    ($ty:ty, $req:ty) => {
        impl Dispatch<$ty, ()> for State {
            fn request(_: &mut Self, _: &Client, _: &$ty, _: $req, _: &(), _: &DisplayHandle, _: &mut DataInit<'_, Self>) {}
            fn destroyed(state: &mut Self, _: wayland_server::backend::ClientId, o: &$ty, _: &()) {
                state.gestures.retain(|g| g.id() != o.id());
            }
        }
    };
}
gesture_object!(ZwpPointerGestureSwipeV1, zwp_pointer_gesture_swipe_v1::Request);
gesture_object!(ZwpPointerGesturePinchV1, zwp_pointer_gesture_pinch_v1::Request);
gesture_object!(ZwpPointerGestureHoldV1, zwp_pointer_gesture_hold_v1::Request);

impl State {
    pub(crate) fn gesture(&mut self, time: u32, kind: GestureKind, phase: GesturePhase) {
        self.gestures.retain(|g| g.alive());
        let target = match phase {
            GesturePhase::Begin { .. } => {
                let t = self.focus_pointer_client();
                self.gesture_surface = t.clone();
                t
            }
            GesturePhase::Update { .. } => self.gesture_surface.clone(),
            GesturePhase::End { .. } => self.gesture_surface.take(),
        };
        let Some(s) = target.filter(|s| s.is_alive()) else { return };
        let k = 1.0 / self.scale_f();
        let serial = self.next_serial();
        for g in self.gestures.iter().filter(|g| g.client_matches(&s)) {
            match (g, kind, phase) {
                (GestureObj::Swipe(o), GestureKind::Swipe, GesturePhase::Begin { fingers }) => o.begin(serial, time, &s, fingers),
                (GestureObj::Swipe(o), GestureKind::Swipe, GesturePhase::Update { dx, dy, .. }) => o.update(time, dx * k, dy * k),
                (GestureObj::Swipe(o), GestureKind::Swipe, GesturePhase::End { cancelled }) => o.end(serial, time, cancelled as i32),
                (GestureObj::Pinch(o), GestureKind::Pinch, GesturePhase::Begin { fingers }) => o.begin(serial, time, &s, fingers),
                (GestureObj::Pinch(o), GestureKind::Pinch, GesturePhase::Update { dx, dy, scale, rotation }) => o.update(time, dx * k, dy * k, scale, rotation),
                (GestureObj::Pinch(o), GestureKind::Pinch, GesturePhase::End { cancelled }) => o.end(serial, time, cancelled as i32),
                (GestureObj::Hold(o), GestureKind::Hold, GesturePhase::Begin { fingers }) if o.version() >= 3 => o.begin(serial, time, &s, fingers),
                (GestureObj::Hold(o), GestureKind::Hold, GesturePhase::End { cancelled }) if o.version() >= 3 => o.end(serial, time, cancelled as i32),
                _ => {}
            }
        }
    }
}
