//! xdg-shell: xdg_wm_base, xdg_positioner, xdg_surface, xdg_toplevel, xdg_popup, plus the scene they form.
//! Phone policy: the newest mapped toplevel fills the output (maximized + activated) and gets keyboard focus;
//! popups are drawn on top of it.

use crate::compositor::{Surf, SurfaceData};
use crate::state::State;
use std::sync::Mutex;
use wayland_protocols::xdg::shell::server::{
    xdg_popup::{self, XdgPopup},
    xdg_positioner::{self, Anchor, Gravity, XdgPositioner},
    xdg_surface::{self, XdgSurface},
    xdg_toplevel::{self, XdgToplevel},
    xdg_wm_base::{self, XdgWmBase},
};
use wayland_server::protocol::wl_surface::WlSurface;
use wayland_server::{Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New, Resource, WEnum};

pub fn init(dh: &DisplayHandle) {
    dh.create_global::<State, XdgWmBase, ()>(5, ());
}

pub type Rect = (i32, i32, i32, i32); // x, y, w, h

#[derive(Default)]
pub enum Role {
    #[default]
    None,
    Toplevel(XdgToplevel),
    Popup(Popup),
}

pub struct Popup {
    pub res: XdgPopup,
    pub parent: WlSurface,
    /// popup window geometry relative to the parent's window geometry origin
    pub rect: Rect,
    pub grab: bool,
}

#[derive(Default)]
pub struct XdgState {
    pub xdg: Option<XdgSurface>,
    pub role: Role,
    pub geometry: Option<Rect>,
    pub pending_geometry: Option<Rect>,
    pub initial_sent: bool,
    pub acked: bool,
    /// configure serials sent and not acked yet (oldest first)
    pub sent_serials: Vec<u32>,
    pub mapped: bool,
    pub fullscreen: bool,
    pub title: String,
    pub app_id: String,
    /// xdg_dialog_v1: an object exists / the toplevel is modal; xdg_toplevel_icon_v1: the icon name
    pub has_dialog: bool,
    pub modal: bool,
    pub icon_name: String,
}

// ---- positioner ---------------------------------------------------------------------------------

#[derive(Clone)]
pub struct Positioner {
    size: (i32, i32),
    anchor_rect: Rect,
    anchor: Anchor,
    gravity: Gravity,
    offset: (i32, i32),
    adjust: u32,
}

impl Default for Positioner {
    fn default() -> Self {
        Positioner { size: (0, 0), anchor_rect: (0, 0, 0, 0), anchor: Anchor::None, gravity: Gravity::None, offset: (0, 0), adjust: 0 }
    }
}

/// Where the popup goes, relative to the parent's geometry origin. `bounds` is the visible area in the same
/// coordinates; only the slide adjustments are applied (flip and resize are not).
pub fn place(p: &Positioner, bounds: Rect) -> Rect {
    let (rx, ry, rw, rh) = p.anchor_rect;
    let (w, h) = p.size;
    let ax = match p.anchor {
        Anchor::Left | Anchor::TopLeft | Anchor::BottomLeft => rx,
        Anchor::Right | Anchor::TopRight | Anchor::BottomRight => rx + rw,
        _ => rx + rw / 2,
    };
    let ay = match p.anchor {
        Anchor::Top | Anchor::TopLeft | Anchor::TopRight => ry,
        Anchor::Bottom | Anchor::BottomLeft | Anchor::BottomRight => ry + rh,
        _ => ry + rh / 2,
    };
    let x = match p.gravity {
        Gravity::Left | Gravity::TopLeft | Gravity::BottomLeft => ax - w,
        Gravity::Right | Gravity::TopRight | Gravity::BottomRight => ax,
        _ => ax - w / 2,
    };
    let y = match p.gravity {
        Gravity::Top | Gravity::TopLeft | Gravity::TopRight => ay - h,
        Gravity::Bottom | Gravity::BottomLeft | Gravity::BottomRight => ay,
        _ => ay - h / 2,
    };
    let (mut x, mut y) = (x + p.offset.0, y + p.offset.1);
    let (bx, by, bw, bh) = bounds;
    if p.adjust & 1 != 0 {
        x = x.min(bx + bw - w).max(bx);
    }
    if p.adjust & 2 != 0 {
        y = y.min(by + bh - h).max(by);
    }
    (x, y, w, h)
}

pub struct PositionerData(Mutex<Positioner>);

impl Dispatch<XdgPositioner, PositionerData> for State {
    fn request(_: &mut Self, _: &Client, _: &XdgPositioner, req: xdg_positioner::Request, data: &PositionerData, _: &DisplayHandle, _: &mut DataInit<'_, Self>) {
        use xdg_positioner::Request as R;
        let mut p = data.0.lock().unwrap();
        match req {
            R::SetSize { width, height } => p.size = (width, height),
            R::SetAnchorRect { x, y, width, height } => p.anchor_rect = (x, y, width, height),
            R::SetAnchor { anchor: WEnum::Value(a) } => p.anchor = a,
            R::SetGravity { gravity: WEnum::Value(g) } => p.gravity = g,
            R::SetConstraintAdjustment { constraint_adjustment } => p.adjust = match constraint_adjustment { WEnum::Value(v) => v.bits(), WEnum::Unknown(u) => u },
            R::SetOffset { x, y } => p.offset = (x, y),
            _ => {}
        }
    }
}

// ---- xdg_wm_base / xdg_surface ------------------------------------------------------------------

pub struct XdgSurfaceData(pub WlSurface);

fn surf(s: &WlSurface) -> std::sync::MutexGuard<'_, Surf> {
    s.data::<SurfaceData>().expect("wl_surface data").0.lock().unwrap()
}

impl GlobalDispatch<XdgWmBase, ()> for State {
    fn bind(_: &mut Self, _: &DisplayHandle, _: &Client, res: New<XdgWmBase>, _: &(), init: &mut DataInit<'_, Self>) {
        init.init(res, ());
    }
}

impl Dispatch<XdgWmBase, ()> for State {
    fn request(_: &mut Self, _: &Client, base: &XdgWmBase, req: xdg_wm_base::Request, _: &(), _: &DisplayHandle, init: &mut DataInit<'_, Self>) {
        match req {
            xdg_wm_base::Request::CreatePositioner { id } => {
                init.init(id, PositionerData(Mutex::new(Positioner::default())));
            }
            xdg_wm_base::Request::GetXdgSurface { id, surface } => {
                let mut s = surf(&surface);
                if s.xdg.xdg.is_some() {
                    return base.post_error(xdg_wm_base::Error::Role, "surface already has an xdg_surface");
                }
                s.xdg.xdg = Some(init.init(id, XdgSurfaceData(surface.clone())));
            }
            _ => {}
        }
    }
}

impl Dispatch<XdgSurface, XdgSurfaceData> for State {
    fn request(state: &mut Self, _: &Client, xs: &XdgSurface, req: xdg_surface::Request, data: &XdgSurfaceData, _: &DisplayHandle, init: &mut DataInit<'_, Self>) {
        let surface = &data.0;
        match req {
            xdg_surface::Request::GetToplevel { id } => {
                let tl = init.init(id, ToplevelData(surface.clone()));
                surf(surface).xdg.role = Role::Toplevel(tl);
            }
            xdg_surface::Request::GetPopup { id, parent, positioner } => {
                let Some(parent) = parent.and_then(|p| p.data::<XdgSurfaceData>().map(|d| d.0.clone())) else {
                    return xs.post_error(xdg_surface::Error::NotConstructed, "popup needs an xdg parent");
                };
                let p = positioner.data::<PositionerData>().unwrap().0.lock().unwrap().clone();
                let rect = place(&p, popup_bounds(state, &parent));
                let res = init.init(id, PopupData { surface: surface.clone() });
                surf(surface).xdg.role = Role::Popup(Popup { res, parent, rect, grab: false });
            }
            xdg_surface::Request::SetWindowGeometry { x, y, width, height } => {
                if width > 0 && height > 0 {
                    surf(surface).xdg.pending_geometry = Some((x, y, width, height));
                }
            }
            xdg_surface::Request::AckConfigure { serial } => {
                let mut s = surf(surface);
                // acking a serial also acks every older configure; a serial never sent is a protocol error
                match s.xdg.sent_serials.iter().position(|v| *v == serial) {
                    Some(i) => {
                        s.xdg.sent_serials.drain(..=i);
                        s.xdg.acked = true;
                    }
                    None => xs.post_error(xdg_surface::Error::InvalidSerial, "ack_configure of a serial that was not sent"),
                }
            }
            _ => {}
        }
    }

    fn destroyed(state: &mut Self, _: wayland_server::backend::ClientId, _: &XdgSurface, data: &XdgSurfaceData) {
        state.unmap(&data.0);
    }
}

/// Visible area in coordinates relative to the parent's geometry origin.
fn popup_bounds(state: &State, parent: &WlSurface) -> Rect {
    let origin = state.scene().iter().find(|p| &p.surface == parent).map(|p| p.origin).unwrap_or((0, 0));
    let (w, h) = state.logical_output();
    (-origin.0, -origin.1, w, h)
}

// ---- xdg_toplevel -------------------------------------------------------------------------------

pub struct ToplevelData(pub WlSurface);

impl Dispatch<XdgToplevel, ToplevelData> for State {
    fn request(state: &mut Self, _: &Client, _: &XdgToplevel, req: xdg_toplevel::Request, data: &ToplevelData, _: &DisplayHandle, _: &mut DataInit<'_, Self>) {
        use xdg_toplevel::Request as R;
        let surface = &data.0;
        let resend = match req {
            R::SetTitle { title } => {
                surf(surface).xdg.title = title;
                false
            }
            R::SetAppId { app_id } => {
                surf(surface).xdg.app_id = app_id;
                false
            }
            R::SetFullscreen { .. } => {
                surf(surface).xdg.fullscreen = true;
                true
            }
            R::UnsetFullscreen => {
                surf(surface).xdg.fullscreen = false;
                true
            }
            // always maximized here, but a client waiting for the answer needs a configure
            R::SetMaximized | R::UnsetMaximized => true,
            _ => false,
        };
        if resend {
            send_configure(state, surface);
        }
    }

    fn destroyed(state: &mut Self, _: wayland_server::backend::ClientId, _: &XdgToplevel, data: &ToplevelData) {
        state.unmap(&data.0);
        surf(&data.0).xdg.role = Role::None;
    }
}

/// Sends the configure events of `s`'s role; the toplevel is told the logical output size.
fn emit_configure(s: &mut Surf, size: (i32, i32), serial: u32) {
    let Some(xs) = s.xdg.xdg.clone() else { return };
    match &s.xdg.role {
        Role::Toplevel(tl) => {
            let mut states = vec![xdg_toplevel::State::Maximized as u32, xdg_toplevel::State::Activated as u32];
            if s.xdg.fullscreen {
                states.push(xdg_toplevel::State::Fullscreen as u32);
            }
            tl.configure(size.0, size.1, states.iter().flat_map(|v| v.to_ne_bytes()).collect());
        }
        Role::Popup(p) => p.res.configure(p.rect.0, p.rect.1, p.rect.2, p.rect.3),
        Role::None => return,
    }
    s.xdg.sent_serials.push(serial);
    if s.xdg.sent_serials.len() > 64 {
        s.xdg.sent_serials.remove(0);
    }
    xs.configure(serial);
}

/// xdg_toplevel.configure (+ decoration is handled by its own module) followed by xdg_surface.configure.
pub fn send_configure(state: &mut State, surface: &WlSurface) {
    let serial = state.next_serial();
    let size = state.logical_output();
    let mut s = surf(surface);
    s.xdg.initial_sent = true;
    emit_configure(&mut s, size, serial);
}

// ---- xdg_popup ----------------------------------------------------------------------------------

pub struct PopupData {
    surface: WlSurface,
}

impl Dispatch<XdgPopup, PopupData> for State {
    fn request(state: &mut Self, _: &Client, _: &XdgPopup, req: xdg_popup::Request, data: &PopupData, _: &DisplayHandle, _: &mut DataInit<'_, Self>) {
        let surface = &data.surface;
        match req {
            xdg_popup::Request::Grab { .. } => {
                if let Role::Popup(p) = &mut surf(surface).xdg.role {
                    p.grab = true;
                }
            }
            xdg_popup::Request::Reposition { positioner, token } => {
                let pos = positioner.data::<PositionerData>().unwrap().0.lock().unwrap().clone();
                let parent = match &surf(surface).xdg.role {
                    Role::Popup(p) => p.parent.clone(),
                    _ => return,
                };
                let rect = place(&pos, popup_bounds(state, &parent));
                if let Role::Popup(p) = &mut surf(surface).xdg.role {
                    p.rect = rect;
                    p.res.repositioned(token);
                }
                send_configure(state, surface);
                state.dirty = true;
            }
            _ => {}
        }
    }

    fn destroyed(state: &mut Self, _: wayland_server::backend::ClientId, _: &XdgPopup, data: &PopupData) {
        state.unmap(&data.surface);
        surf(&data.surface).xdg.role = Role::None;
    }
}

// ---- commit hook, mapping, scene ----------------------------------------------------------------

/// Called from wl_surface.commit with the surface locked.
pub fn on_commit(state: &mut State, surface: &WlSurface, s: &mut Surf) {
    if let Some(g) = s.xdg.pending_geometry.take() {
        s.xdg.geometry = Some(g);
    }
    if matches!(s.xdg.role, Role::None) {
        return;
    }
    let has_buffer = s.size.0 > 0;
    if !s.xdg.initial_sent {
        // the first commit of an xdg surface (no buffer yet) asks for its configure
        let serial = state.next_serial();
        s.xdg.initial_sent = true;
        emit_configure(s, state.logical_output(), serial);
        return;
    }
    if s.xdg.acked && has_buffer && !s.xdg.mapped {
        s.xdg.mapped = true;
        match &s.xdg.role {
            Role::Toplevel(_) => {
                state.toplevels.push(surface.clone());
                crate::seat::set_keyboard_focus(state, Some(surface.clone()));
            }
            Role::Popup(_) => state.popups.push(surface.clone()),
            Role::None => {}
        }
    } else if s.xdg.mapped && !has_buffer {
        // a null attach unmaps; the surface is back in its initial state and needs a new configure cycle to map again
        s.xdg.mapped = false;
        s.xdg.initial_sent = false;
        s.xdg.acked = false;
        state.remove_from_lists(surface);
    }
}

pub struct Placed {
    pub surface: WlSurface,
    /// where the surface's top-left (buffer origin) lands in the output
    pub pos: (i32, i32),
    /// where its window geometry origin lands: popups are positioned from this
    pub origin: (i32, i32),
}

impl State {
    pub fn next_serial(&mut self) -> u32 {
        self.serial = self.serial.wrapping_add(1);
        self.serial
    }

    /// Visible surfaces, back to front: the top toplevel, then popups.
    pub fn scene(&self) -> Vec<Placed> {
        let mut out: Vec<Placed> = vec![];
        let Some(top) = self.toplevels.last() else { return out };
        let geo_of = |s: &WlSurface| surf(s).xdg.geometry.map(|g| (g.0, g.1)).unwrap_or((0, 0));
        let (g, size) = {
            let s = surf(top);
            let g = s.xdg.geometry.map(|g| (g.0, g.1)).unwrap_or((0, 0));
            (g, s.xdg.geometry.map(|g| (g.2, g.3)).unwrap_or_else(|| s.logical_size()))
        };
        // a window smaller than the output (clients that ignore the configure size) is centred
        let (lw, lh) = self.logical_output();
        let origin = (((lw - size.0) / 2).max(0), ((lh - size.1) / 2).max(0));
        crate::subsurface::expand(top, (origin.0 - g.0, origin.1 - g.1), origin, &mut out);
        for p in &self.popups {
            let (parent, rect) = match &surf(p).xdg.role {
                Role::Popup(pp) => (pp.parent.clone(), pp.rect),
                _ => continue,
            };
            let Some(po) = out.iter().find(|q| q.surface == parent).map(|q| q.origin) else { continue };
            let origin = (po.0 + rect.0, po.1 + rect.1);
            let g = geo_of(p);
            crate::subsurface::expand(p, (origin.0 - g.0, origin.1 - g.1), origin, &mut out);
        }
        out
    }

    fn remove_from_lists(&mut self, surface: &WlSurface) {
        let was_toplevel = self.toplevels.contains(surface);
        self.toplevels.retain(|s| s != surface);
        if was_toplevel {
            // popups cannot outlive their toplevel: newest first
            for p in std::mem::take(&mut self.popups).into_iter().rev() {
                let mut s = surf(&p);
                if let Role::Popup(pp) = &s.xdg.role {
                    pp.res.popup_done();
                }
                s.xdg.mapped = false;
            }
        }
        self.popups.retain(|s| s != surface);
        let top = self.toplevels.last().cloned();
        if self.seat.keyboard_focus().is_some_and(|f| *f == *surface) {
            crate::seat::set_keyboard_focus(self, top.clone());
        }
        // the toplevel that shows again may have missed an output resize while it was hidden
        if let Some(top) = top.filter(|_| was_toplevel) {
            send_configure(self, &top);
        }
        self.dirty = true;
    }

    /// Brings a mapped toplevel to the front and gives it the keyboard focus (xdg_activation).
    pub fn raise_toplevel(&mut self, surface: &WlSurface) {
        if !self.toplevels.contains(surface) || self.toplevels.last() == Some(surface) {
            return;
        }
        self.toplevels.retain(|s| s != surface);
        self.toplevels.push(surface.clone());
        crate::seat::set_keyboard_focus(self, Some(surface.clone()));
        send_configure(self, surface);
        self.dirty = true;
    }

    /// The surface stops being shown (role destroyed or surface gone).
    pub fn unmap(&mut self, surface: &WlSurface) {
        if let Some(mut s) = surface.data::<SurfaceData>().and_then(|d| d.0.try_lock().ok()) {
            s.xdg.mapped = false;
            s.xdg.acked = false;
            s.xdg.initial_sent = false;
        }
        self.remove_from_lists(surface);
    }

    /// Click outside every grabbed popup: dismiss the grabbing ones.
    pub fn dismiss_popups_unless(&mut self, hit: Option<&WlSurface>) {
        if hit.is_some_and(|h| self.popups.contains(h)) {
            return;
        }
        let (grabbed, kept): (Vec<_>, Vec<_>) = std::mem::take(&mut self.popups).into_iter().partition(|p| matches!(&surf(p).xdg.role, Role::Popup(pp) if pp.grab));
        self.popups = kept;
        // topmost (newest) first, as the protocol recommends for nested grabs
        for p in grabbed.into_iter().rev() {
            let mut s = surf(&p);
            if let Role::Popup(pp) = &s.xdg.role {
                pp.res.popup_done();
            }
            s.xdg.mapped = false;
        }
        self.dirty = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pos(anchor: Anchor, gravity: Gravity, adjust: u32) -> Positioner {
        Positioner { size: (30, 20), anchor_rect: (10, 10, 20, 20), anchor, gravity, offset: (0, 0), adjust }
    }

    #[test]
    fn bottom_right_and_top_left_gravity() {
        let b = (0, 0, 200, 100);
        assert_eq!(place(&pos(Anchor::BottomRight, Gravity::BottomRight, 0), b), (30, 30, 30, 20));
        assert_eq!(place(&pos(Anchor::TopLeft, Gravity::TopLeft, 0), b), (-20, -10, 30, 20));
        assert_eq!(place(&pos(Anchor::None, Gravity::None, 0), b), (5, 10, 30, 20)); // centred on the rect
    }

    #[test]
    fn slide_keeps_the_popup_inside() {
        let p = pos(Anchor::BottomRight, Gravity::BottomRight, 1 | 2);
        assert_eq!(place(&p, (0, 0, 50, 40)), (20, 20, 30, 20));
    }
}
