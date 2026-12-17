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
    /// created without a parent (layer-shell `get_popup` assigns it later): the positioner waits here
    pub orphan: Option<Positioner>,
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
    /// window management state (rectangle, workspace, ...)
    pub win: crate::windows::WinState,
}

// ---- positioner ---------------------------------------------------------------------------------

#[derive(Clone)]
pub struct Positioner {
    pub(crate) size: (i32, i32),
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
                let p = positioner.data::<PositionerData>().unwrap().0.lock().unwrap().clone();
                let (parent, orphan) = match parent {
                    Some(px) => {
                        let Some(parent) = px.data::<XdgSurfaceData>().map(|d| d.0.clone()) else {
                            return xs.post_error(xdg_surface::Error::NotConstructed, "popup needs an xdg parent");
                        };
                        (parent, None)
                    }
                    // no parent: layer-shell may assign one (zwlr_layer_surface_v1.get_popup); until then it is its own parent
                    None => (surface.clone(), Some(p.clone())),
                };
                let rect = if orphan.is_some() { (0, 0, p.size.0, p.size.1) } else { place(&p, popup_bounds(state, &parent)) };
                let res = init.init(id, PopupData { surface: surface.clone() });
                surf(surface).xdg.role = Role::Popup(Popup { res, parent, rect, grab: false, orphan });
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
pub(crate) fn popup_bounds(state: &State, parent: &WlSurface) -> Rect {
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
                state.dirty = true; // the title bar shows it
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
            // maximized is the window manager's business in floating mode; always so in the full layout, but a waiting client needs a configure
            R::SetMaximized => {
                surf(surface).xdg.win.maximized = true;
                true
            }
            R::UnsetMaximized => {
                surf(surface).xdg.win.maximized = false;
                true
            }
            R::SetMinimized => {
                state.minimize_window(surface);
                false
            }
            R::Move { .. } => {
                state.begin_client_grab(surface, 0);
                false
            }
            R::Resize { edges, .. } => {
                use xdg_toplevel::ResizeEdge as E;
                use crate::windows::{EDGE_B, EDGE_L, EDGE_R, EDGE_T};
                let e = match edges {
                    WEnum::Value(E::Top) => EDGE_T,
                    WEnum::Value(E::Bottom) => EDGE_B,
                    WEnum::Value(E::Left) => EDGE_L,
                    WEnum::Value(E::Right) => EDGE_R,
                    WEnum::Value(E::TopLeft) => EDGE_T | EDGE_L,
                    WEnum::Value(E::TopRight) => EDGE_T | EDGE_R,
                    WEnum::Value(E::BottomLeft) => EDGE_B | EDGE_L,
                    WEnum::Value(E::BottomRight) => EDGE_B | EDGE_R,
                    _ => 0,
                };
                state.begin_client_grab(surface, e);
                false
            }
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
fn record_configure(s: &mut Surf, serial: u32) {
    let Some(xs) = s.xdg.xdg.clone() else { return };
    s.xdg.sent_serials.push(serial);
    if s.xdg.sent_serials.len() > 64 {
        s.xdg.sent_serials.remove(0);
    }
    xs.configure(serial);
}

/// A toplevel's configure: size and states, then xdg_surface.configure.
pub fn emit_toplevel_configure(s: &mut Surf, size: (i32, i32), states: Vec<u32>, serial: u32) {
    if let Role::Toplevel(tl) = &s.xdg.role {
        tl.configure(size.0, size.1, states.iter().flat_map(|v| v.to_ne_bytes()).collect());
    } else {
        return;
    }
    record_configure(s, serial);
}

/// A popup's configure.
fn emit_popup_configure(s: &mut Surf, serial: u32) {
    if let Role::Popup(p) = &s.xdg.role {
        p.res.configure(p.rect.0, p.rect.1, p.rect.2, p.rect.3);
    } else {
        return;
    }
    record_configure(s, serial);
}

/// xdg_toplevel.configure (+ decoration is handled by its own module) followed by xdg_surface.configure.
pub fn send_configure(state: &mut State, surface: &WlSurface) {
    if matches!(surf(surface).xdg.role, Role::Toplevel(_)) {
        return state.configure_window(surface, true);
    }
    let serial = state.next_serial();
    let mut s = surf(surface);
    s.xdg.initial_sent = true;
    emit_popup_configure(&mut s, serial);
}

// ---- xdg_popup ----------------------------------------------------------------------------------

pub struct PopupData {
    pub(crate) surface: WlSurface,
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
    if matches!(s.xdg.role, Role::None) {
        return;
    }
    let has_buffer = s.size.0 > 0;
    if let (Some(xs), Role::Popup(Popup { orphan: Some(_), .. })) = (&s.xdg.xdg, &s.xdg.role) {
        // a popup needs its parent (xdg_surface.get_popup or layer-shell) before the first commit
        return xs.post_error(xdg_surface::Error::NotConstructed, "popup committed without a parent");
    }
    if !s.xdg.initial_sent {
        // the first commit of an xdg surface (no buffer yet) asks for its configure
        if matches!(s.xdg.role, Role::Toplevel(_)) {
            crate::windows::initial_configure(state, surface, s);
        } else {
            let serial = state.next_serial();
            s.xdg.initial_sent = true;
            emit_popup_configure(s, serial);
        }
        return;
    }
    if s.xdg.acked && has_buffer && !s.xdg.mapped {
        s.xdg.mapped = true;
        match &s.xdg.role {
            Role::Toplevel(_) => {
                // the session may have been named between this window's first configure and now (it is not in `toplevels` yet)
                if !s.xdg.fullscreen && state.is_session_window(surface, &s.xdg.app_id) {
                    s.xdg.fullscreen = true;
                }
                state.toplevels.push(surface.clone());
                crate::windows::init_window(state, s);
                state.relayout = true;
                // an exclusive layer surface (lock screen, launcher) keeps the keyboard
                if !state.has_exclusive_layer() {
                    crate::seat::set_keyboard_focus(state, Some(surface.clone()));
                }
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

    /// Layer surfaces of the given layers, back to front, appended to `out`.
    pub(crate) fn push_layers(&self, layers: &[u32], out: &mut Vec<Placed>) {
        for l in layers {
            for s in self.mapped_layers(*l) {
                let rect = surf(&s).layer.as_ref().map(|l| l.rect).unwrap_or_default();
                crate::subsurface::expand(&s, (rect.0, rect.1), (rect.0, rect.1), out);
            }
        }
    }

    pub(crate) fn remove_from_lists(&mut self, surface: &WlSurface) {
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
        if self.layers.contains(surface) {
            // a layer surface that goes away: its popups go with it, the layout and focus are redone
            self.relayout = true;
        }
        self.relayout = true;
        let top = self.visible_windows().last().cloned();
        if self.seat.keyboard_focus().is_some_and(|f| *f == *surface) {
            crate::seat::set_keyboard_focus(self, top.clone());
        }
        // the toplevel that shows again may have missed an output resize while it was hidden
        if let Some(top) = top.filter(|_| was_toplevel) {
            send_configure(self, &top);
        }
        self.dirty = true;
    }

    /// Focus candidate when nothing else claims it: the top shown window.
    pub fn focus_candidate(&self) -> Option<WlSurface> {
        self.visible_windows().last().cloned()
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
