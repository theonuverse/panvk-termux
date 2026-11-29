//! zwp_relative_pointer_manager_v1 and zwp_pointer_constraints_v1 (lock / confine).
//! Relative motion is derived from the deltas of the absolute pointer position (the app has no Android pointer capture
//! yet), so a lock keeps working until the Android cursor reaches the edge of the screen.
//! A constraint is active while its surface has pointer focus; a oneshot constraint ends when it is deactivated.

use crate::compositor::{Ops, RegionData, SurfaceData};
use crate::state::State;
use wayland_protocols::wp::pointer_constraints::zv1::server::{
    zwp_confined_pointer_v1::{self, ZwpConfinedPointerV1},
    zwp_locked_pointer_v1::{self, ZwpLockedPointerV1},
    zwp_pointer_constraints_v1::{self, Lifetime, ZwpPointerConstraintsV1},
};
use wayland_protocols::wp::relative_pointer::zv1::server::{
    zwp_relative_pointer_manager_v1::{self, ZwpRelativePointerManagerV1},
    zwp_relative_pointer_v1::{self, ZwpRelativePointerV1},
};
use wayland_server::protocol::{wl_pointer::WlPointer, wl_region::WlRegion, wl_surface::WlSurface};
use wayland_server::{Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New, Resource, WEnum};

pub fn init(dh: &DisplayHandle) {
    dh.create_global::<State, ZwpRelativePointerManagerV1, ()>(1, ());
    dh.create_global::<State, ZwpPointerConstraintsV1, ()>(1, ());
}

pub enum Kind {
    Lock(ZwpLockedPointerV1),
    Confine(ZwpConfinedPointerV1),
}

pub struct Constraint {
    pub kind: Kind,
    pub surface: WlSurface,
    pub region: Option<Ops>,
    pub oneshot: bool,
    pub active: bool,
    /// where the pointer goes on unlock, surface-local
    pub hint: Option<(f64, f64)>,
}

impl Constraint {
    fn id(&self) -> wayland_server::backend::ObjectId {
        match &self.kind {
            Kind::Lock(l) => l.id(),
            Kind::Confine(c) => c.id(),
        }
    }
}

fn region_ops(r: &Option<WlRegion>) -> Option<Ops> {
    r.as_ref().map(|r| r.data::<RegionData>().unwrap().ops())
}

// ---- relative pointer ---------------------------------------------------------------------------

impl GlobalDispatch<ZwpRelativePointerManagerV1, ()> for State {
    fn bind(_: &mut Self, _: &DisplayHandle, _: &Client, res: New<ZwpRelativePointerManagerV1>, _: &(), init: &mut DataInit<'_, Self>) {
        init.init(res, ());
    }
}

impl Dispatch<ZwpRelativePointerManagerV1, ()> for State {
    fn request(state: &mut Self, _: &Client, _: &ZwpRelativePointerManagerV1, req: zwp_relative_pointer_manager_v1::Request, _: &(), _: &DisplayHandle, init: &mut DataInit<'_, Self>) {
        if let zwp_relative_pointer_manager_v1::Request::GetRelativePointer { id, pointer } = req {
            let rp = init.init(id, pointer);
            state.relative_pointers.push(rp);
        }
    }
}

impl Dispatch<ZwpRelativePointerV1, WlPointer> for State {
    fn request(_: &mut Self, _: &Client, _: &ZwpRelativePointerV1, _: zwp_relative_pointer_v1::Request, _: &WlPointer, _: &DisplayHandle, _: &mut DataInit<'_, Self>) {}
}

// ---- constraints --------------------------------------------------------------------------------

impl GlobalDispatch<ZwpPointerConstraintsV1, ()> for State {
    fn bind(_: &mut Self, _: &DisplayHandle, _: &Client, res: New<ZwpPointerConstraintsV1>, _: &(), init: &mut DataInit<'_, Self>) {
        init.init(res, ());
    }
}

impl Dispatch<ZwpPointerConstraintsV1, ()> for State {
    fn request(state: &mut Self, _: &Client, pc: &ZwpPointerConstraintsV1, req: zwp_pointer_constraints_v1::Request, _: &(), _: &DisplayHandle, init: &mut DataInit<'_, Self>) {
        use zwp_pointer_constraints_v1::Request as R;
        let (surface, region, lifetime, lock_id, confine_id) = match req {
            R::LockPointer { id, surface, region, lifetime, .. } => (surface, region, lifetime, Some(id), None),
            R::ConfinePointer { id, surface, region, lifetime, .. } => (surface, region, lifetime, None, Some(id)),
            _ => return,
        };
        if state.constraint.as_ref().is_some_and(|c| c.surface == surface) {
            return pc.post_error(zwp_pointer_constraints_v1::Error::AlreadyConstrained, "surface already has a constraint");
        }
        let oneshot = matches!(lifetime, WEnum::Value(Lifetime::Oneshot));
        let kind = match (lock_id, confine_id) {
            (Some(id), _) => Kind::Lock(init.init(id, surface.clone())),
            (_, Some(id)) => Kind::Confine(init.init(id, surface.clone())),
            _ => return,
        };
        state.constraint = Some(Constraint { kind, surface, region: region_ops(&region), oneshot, active: false, hint: None });
        state.update_constraint();
    }
}

impl Dispatch<ZwpLockedPointerV1, WlSurface> for State {
    fn request(state: &mut Self, _: &Client, l: &ZwpLockedPointerV1, req: zwp_locked_pointer_v1::Request, _: &WlSurface, _: &DisplayHandle, _: &mut DataInit<'_, Self>) {
        let Some(c) = state.constraint.as_mut().filter(|c| c.id() == l.id()) else { return };
        match req {
            zwp_locked_pointer_v1::Request::SetCursorPositionHint { surface_x, surface_y } => c.hint = Some((surface_x, surface_y)),
            zwp_locked_pointer_v1::Request::SetRegion { region } => c.region = region_ops(&region),
            _ => {}
        }
    }

    fn destroyed(state: &mut Self, _: wayland_server::backend::ClientId, l: &ZwpLockedPointerV1, _: &WlSurface) {
        state.end_constraint(l.id());
    }
}

impl Dispatch<ZwpConfinedPointerV1, WlSurface> for State {
    fn request(state: &mut Self, _: &Client, cp: &ZwpConfinedPointerV1, req: zwp_confined_pointer_v1::Request, _: &WlSurface, _: &DisplayHandle, _: &mut DataInit<'_, Self>) {
        if let (zwp_confined_pointer_v1::Request::SetRegion { region }, Some(c)) = (req, state.constraint.as_mut().filter(|c| c.id() == cp.id())) {
            c.region = region_ops(&region);
        }
    }

    fn destroyed(state: &mut Self, _: wayland_server::backend::ClientId, cp: &ZwpConfinedPointerV1, _: &WlSurface) {
        state.end_constraint(cp.id());
    }
}

impl State {
    /// The constraint with this object id is gone (destroyed by the client).
    fn end_constraint(&mut self, id: wayland_server::backend::ObjectId) {
        if self.constraint.as_ref().is_some_and(|c| c.id() == id) {
            self.deactivate_constraint(false);
            self.constraint = None;
            self.emit_capture();
        }
    }

    /// Activates the constraint when its surface has pointer focus, deactivates it otherwise.
    pub fn update_constraint(&mut self) {
        let focused = self.seat.pointer_focus().cloned();
        let Some(c) = self.constraint.as_mut() else { return };
        match (c.active, focused.as_ref() == Some(&c.surface)) {
            (false, true) => {
                c.active = true;
                match &c.kind {
                    Kind::Lock(l) => l.locked(),
                    Kind::Confine(cp) => cp.confined(),
                }
            }
            (true, false) => self.deactivate_constraint(true),
            _ => {}
        }
        self.emit_capture();
    }

    /// Sends unlocked/unconfined (when `notify`), applies the position hint and drops a oneshot constraint.
    fn deactivate_constraint(&mut self, notify: bool) {
        let Some(c) = self.constraint.as_mut().filter(|c| c.active) else { return };
        c.active = false;
        if notify {
            match &c.kind {
                Kind::Lock(l) => l.unlocked(),
                Kind::Confine(cp) => cp.unconfined(),
            }
        }
        let (hint, surface, oneshot) = (c.hint.take(), c.surface.clone(), c.oneshot);
        if let Some((hx, hy)) = hint {
            if let Some(origin) = self.surface_origin(&surface) {
                self.seat.set_pos((origin.0 as f64 + hx, origin.1 as f64 + hy));
            }
        }
        if oneshot {
            self.constraint = None;
        }
        self.emit_capture();
    }

    /// Where the pointer may go, given the active constraint: `None` = nowhere (locked), else a check on the new
    /// position (logical output coordinates). Without an active constraint everything is allowed.
    pub fn constraint_allows(&self, x: f64, y: f64) -> Allowed {
        let Some(c) = self.constraint.as_ref().filter(|c| c.active) else { return Allowed::Yes };
        match c.kind {
            Kind::Lock(_) => Allowed::Locked,
            Kind::Confine(_) => {
                let Some(origin) = self.surface_origin(&c.surface) else { return Allowed::Yes };
                let (lx, ly) = (x - origin.0 as f64, y - origin.1 as f64);
                let inside_surface = SurfaceData::logical_contains(&c.surface, lx, ly);
                if inside_surface && crate::compositor::region_contains(&c.region, lx, ly) {
                    Allowed::Yes
                } else {
                    Allowed::No
                }
            }
        }
    }

    fn surface_origin(&self, surface: &WlSurface) -> Option<(i32, i32)> {
        self.scene().into_iter().find(|p| &p.surface == surface).map(|p| p.pos)
    }

    /// Unbounded motion of Android's captured pointer, in logical units. A lock only reports it; otherwise the pointer moves (kept on
    /// the output), so a confine still applies and nothing is lost at the edges of the screen.
    pub fn pointer_relative(&mut self, time: u32, dx: f64, dy: f64) {
        let (x, y) = self.seat.pos;
        if matches!(self.constraint_allows(x, y), Allowed::Locked) {
            return self.send_relative(time, dx, dy);
        }
        let (w, h) = self.logical_output();
        self.pointer_motion(time, (x + dx).clamp(0.0, (w - 1).max(0) as f64), (y + dy).clamp(0.0, (h - 1).max(0) as f64));
    }

    /// A lock is active: the pointer does not move and is not drawn.
    pub fn pointer_locked(&self) -> bool {
        self.constraint.as_ref().is_some_and(|c| c.active && matches!(c.kind, Kind::Lock(_)))
    }

    /// Tells Android whether the pointer should be captured (a lock or confine is active), when that changed.
    pub fn emit_capture(&mut self) {
        let on = self.constraint.as_ref().is_some_and(|c| c.active);
        if self.last_capture != on {
            self.last_capture = on;
            self.dirty = true; // a lock hides the pointer image
            if let Some(out) = &self.capture_out {
                out(on);
            }
        }
    }

    /// relative_motion to the client that has pointer focus.
    pub fn send_relative(&mut self, time: u32, dx: f64, dy: f64) {
        let Some(focus) = self.seat.pointer_focus().and_then(|f| f.client()).map(|c| c.id()) else { return };
        self.relative_pointers.retain(|r| r.is_alive());
        let us = time as u64 * 1000;
        for r in &self.relative_pointers {
            if r.client().map(|c| c.id()) == Some(focus.clone()) {
                r.relative_motion((us >> 32) as u32, us as u32, dx, dy, dx, dy);
            }
        }
    }
}

pub enum Allowed {
    Yes,
    No,
    Locked,
}
