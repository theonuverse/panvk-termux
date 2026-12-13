//! zwlr_layer_shell_v1: panels, bars, launchers, wallpapers and lock screens as layers around the windows.
//!
//! A layer surface has an anchor (edges of the output it sticks to), a size, margins, an exclusive zone (space nobody else may use:
//! a panel takes it away from the windows) and a keyboard interactivity (none / exclusive / on demand). `arrange_layers` turns
//! those into rectangles and into the usable area the window manager lays windows out in. Drawing order: background, bottom,
//! windows, top, overlay.

use crate::compositor::{Surf, SurfaceData};
use crate::state::State;
use crate::xdg::{self, Rect, Role};
use wayland_protocols_wlr::layer_shell::v1::server::{
    zwlr_layer_shell_v1::{self, ZwlrLayerShellV1},
    zwlr_layer_surface_v1::{self, ZwlrLayerSurfaceV1},
};
use wayland_server::protocol::wl_surface::WlSurface;
use wayland_server::{Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New, Resource, WEnum};

pub const TOP: u32 = 1;
pub const BOTTOM: u32 = 2;
pub const LEFT: u32 = 4;
pub const RIGHT: u32 = 8;

pub const BACKGROUND_LAYER: u32 = 0;
pub const BOTTOM_LAYER: u32 = 1;
pub const TOP_LAYER: u32 = 2;
pub const OVERLAY_LAYER: u32 = 3;

pub const KB_NONE: u32 = 0;
pub const KB_EXCLUSIVE: u32 = 1;
pub const KB_ON_DEMAND: u32 = 2;

pub fn init(dh: &DisplayHandle) {
    dh.create_global::<State, ZwlrLayerShellV1, ()>(5, ());
}

/// The properties a client sets (double buffered: applied at commit).
#[derive(Clone, Default)]
pub struct Props {
    pub layer: u32,
    pub anchor: u32,
    pub size: (u32, u32),
    pub exclusive: i32,
    /// top, right, bottom, left
    pub margin: [i32; 4],
    pub kb: u32,
    pub edge: u32,
}

pub struct LayerState {
    pub res: ZwlrLayerSurfaceV1,
    pub cur: Props,
    pub pending: Props,
    pub namespace: String,
    /// where the compositor put it (logical output coordinates)
    pub rect: Rect,
    /// the size of the last configure
    pub configured: Option<(i32, i32)>,
    pub initial_sent: bool,
    pub acked: bool,
    pub mapped: bool,
    pub sent_serials: Vec<u32>,
}

pub struct LayerData(pub WlSurface);

fn surf(s: &WlSurface) -> std::sync::MutexGuard<'_, Surf> {
    s.data::<SurfaceData>().expect("wl_surface data").0.lock().unwrap()
}

impl GlobalDispatch<ZwlrLayerShellV1, ()> for State {
    fn bind(_: &mut Self, _: &DisplayHandle, _: &Client, res: New<ZwlrLayerShellV1>, _: &(), init: &mut DataInit<'_, Self>) {
        init.init(res, ());
    }
}

impl Dispatch<ZwlrLayerShellV1, ()> for State {
    fn request(state: &mut Self, _: &Client, shell: &ZwlrLayerShellV1, req: zwlr_layer_shell_v1::Request, _: &(), _: &DisplayHandle, init: &mut DataInit<'_, Self>) {
        if let zwlr_layer_shell_v1::Request::GetLayerSurface { id, surface, layer, namespace, .. } = req {
            let WEnum::Value(layer) = layer else {
                return shell.post_error(zwlr_layer_shell_v1::Error::InvalidLayer, "unknown layer");
            };
            let mut s = surf(&surface);
            if s.xdg.xdg.is_some() || s.sub.is_some() || s.layer.is_some() {
                return shell.post_error(zwlr_layer_shell_v1::Error::Role, "the surface already has a role");
            }
            if s.size.0 > 0 {
                return shell.post_error(zwlr_layer_shell_v1::Error::AlreadyConstructed, "the surface already has a buffer attached");
            }
            let res = init.init(id, LayerData(surface.clone()));
            let props = Props { layer: layer as u32, ..Default::default() };
            s.layer = Some(LayerState { res, cur: props.clone(), pending: props, namespace, rect: (0, 0, 0, 0), configured: None, initial_sent: false, acked: false, mapped: false, sent_serials: vec![] });
            drop(s);
            state.layers.push(surface);
        }
    }
}

impl Dispatch<ZwlrLayerSurfaceV1, LayerData> for State {
    fn request(state: &mut Self, _: &Client, res: &ZwlrLayerSurfaceV1, req: zwlr_layer_surface_v1::Request, data: &LayerData, _: &DisplayHandle, _: &mut DataInit<'_, Self>) {
        use zwlr_layer_surface_v1::{Error, Request as R};
        let surface = &data.0;
        let mut s = surf(surface);
        let Some(l) = s.layer.as_mut() else { return };
        match req {
            R::SetSize { width, height } => l.pending.size = (width, height),
            R::SetAnchor { anchor } => {
                let bits = match anchor {
                    WEnum::Value(a) => a.bits(),
                    WEnum::Unknown(u) => u,
                };
                if bits & !(TOP | BOTTOM | LEFT | RIGHT) != 0 {
                    return res.post_error(Error::InvalidAnchor, "invalid anchor");
                }
                l.pending.anchor = bits;
            }
            R::SetExclusiveZone { zone } => l.pending.exclusive = zone,
            R::SetMargin { top, right, bottom, left } => l.pending.margin = [top, right, bottom, left],
            R::SetKeyboardInteractivity { keyboard_interactivity } => match keyboard_interactivity {
                WEnum::Value(k) if (k as u32) <= KB_ON_DEMAND => l.pending.kb = k as u32,
                _ => res.post_error(Error::InvalidKeyboardInteractivity, "invalid keyboard interactivity"),
            },
            R::SetLayer { layer } => match layer {
                WEnum::Value(v) => l.pending.layer = v as u32,
                WEnum::Unknown(_) => res.post_error(zwlr_layer_shell_v1::Error::InvalidLayer as u32, "unknown layer"),
            },
            R::SetExclusiveEdge { edge } => {
                let e = match edge {
                    WEnum::Value(a) => a.bits(),
                    WEnum::Unknown(u) => u,
                };
                if e != 0 && !matches!(e, TOP | BOTTOM | LEFT | RIGHT) {
                    return res.post_error(Error::InvalidExclusiveEdge, "the exclusive edge must be one edge");
                }
                l.pending.edge = e;
            }
            R::AckConfigure { serial } => match l.sent_serials.iter().position(|v| *v == serial) {
                Some(i) => {
                    l.sent_serials.drain(..=i);
                    l.acked = true;
                }
                None => res.post_error(Error::InvalidSurfaceState, "ack_configure of a serial that was not sent"),
            },
            R::GetPopup { popup } => {
                drop(s);
                let Some(pd) = popup.data::<xdg::PopupData>() else { return };
                let popup_surface = pd.surface.clone();
                let mut p = surf(&popup_surface);
                if let Role::Popup(pp) = &mut p.xdg.role {
                    if let Some(pos) = pp.orphan.take() {
                        drop(p);
                        let rect = xdg::place(&pos, xdg::popup_bounds(state, surface));
                        if let Role::Popup(pp) = &mut surf(&popup_surface).xdg.role {
                            pp.parent = surface.clone();
                            pp.rect = rect;
                        }
                    }
                }
            }
            _ => {}
        }
    }

    fn destroyed(state: &mut Self, _: wayland_server::backend::ClientId, _: &ZwlrLayerSurfaceV1, data: &LayerData) {
        state.layers.retain(|s| s != &data.0);
        if let Some(d) = data.0.data::<SurfaceData>() {
            if let Ok(mut s) = d.0.lock() {
                s.layer = None;
            }
        }
        state.relayout = true;
        state.update_layer_focus();
        state.dirty = true;
    }
}

/// The edge an exclusive zone applies to: the explicit one, else the only edge the surface is anchored to
/// (an anchor to one edge plus both perpendicular edges counts as that edge).
fn exclusive_edge(p: &Props) -> u32 {
    if p.edge != 0 {
        return p.edge;
    }
    match p.anchor {
        a if a == TOP || a == TOP | LEFT | RIGHT => TOP,
        a if a == BOTTOM || a == BOTTOM | LEFT | RIGHT => BOTTOM,
        a if a == LEFT || a == LEFT | TOP | BOTTOM => LEFT,
        a if a == RIGHT || a == RIGHT | TOP | BOTTOM => RIGHT,
        _ => 0,
    }
}

/// Position and size of a layer surface inside `bounds`.
fn place(p: &Props, bounds: Rect) -> Rect {
    let (bx, by, bw, bh) = bounds;
    let m = p.margin;
    let w = if p.size.0 == 0 { (bw - m[3] - m[1]).max(1) } else { p.size.0 as i32 };
    let h = if p.size.1 == 0 { (bh - m[0] - m[2]).max(1) } else { p.size.1 as i32 };
    let x = match (p.anchor & LEFT != 0, p.anchor & RIGHT != 0) {
        (true, false) => bx + m[3],
        (false, true) => bx + bw - w - m[1],
        (true, true) => bx + m[3] + (bw - m[3] - m[1] - w) / 2,
        _ => bx + (bw - w) / 2,
    };
    let y = match (p.anchor & TOP != 0, p.anchor & BOTTOM != 0) {
        (true, false) => by + m[0],
        (false, true) => by + bh - h - m[2],
        (true, true) => by + m[0] + (bh - m[0] - m[2] - h) / 2,
        _ => by + (bh - h) / 2,
    };
    (x, y, w, h)
}

/// Called from wl_surface.commit with the surface locked: applies the double buffered properties, validates, and maps.
/// `committed`: the properties as the commit being applied left them.
pub fn on_commit(state: &mut State, s: &mut Surf, committed: Option<Props>) {
    let has_buffer = s.size.0 > 0;
    let Some(l) = s.layer.as_mut() else { return };
    if let Some(c) = committed {
        l.cur = c;
    }
    // a size of 0 asks the compositor to stretch: only possible when anchored to both edges of that axis
    let stretch_w = l.cur.anchor & (LEFT | RIGHT) == LEFT | RIGHT;
    let stretch_h = l.cur.anchor & (TOP | BOTTOM) == TOP | BOTTOM;
    if (l.cur.size.0 == 0 && !stretch_w) || (l.cur.size.1 == 0 && !stretch_h) {
        return l.res.post_error(zwlr_layer_surface_v1::Error::InvalidSize, "a size of 0 needs the anchors of both edges on that axis");
    }
    if !l.initial_sent {
        l.initial_sent = true; // the configure goes out with the next arrangement
    } else if l.acked && has_buffer && !l.mapped {
        l.mapped = true;
    } else if l.mapped && !has_buffer {
        // a null attach unmaps it; a new configure cycle is needed to map again
        l.mapped = false;
        l.initial_sent = false;
        l.acked = false;
        l.configured = None;
    }
    state.relayout = true;
    state.dirty = true;
}

impl State {
    /// The rectangle windows are laid out in: the output minus the exclusive zones of mapped layer surfaces.
    pub fn usable_area(&self) -> Rect {
        self.usable.unwrap_or_else(|| {
            let (w, h) = self.logical_output();
            (0, 0, w, h)
        })
    }

    /// Computes every layer surface's rectangle (overlay first, so the exclusive zones of upper layers win), sends the configures
    /// that are due and stores the usable area.
    pub fn arrange_layers(&mut self) {
        let (ow, oh) = self.logical_output();
        let full: Rect = (0, 0, ow, oh);
        let mut usable = full;
        self.layers.retain(|s| s.is_alive());
        for layer in (BACKGROUND_LAYER..=OVERLAY_LAYER).rev() {
            for surface in self.layers.clone() {
                let serial = self.next_serial();
                let mut s = surf(&surface);
                let Some(l) = s.layer.as_mut() else { continue };
                if l.cur.layer != layer || !l.initial_sent {
                    continue;
                }
                let bounds = if l.cur.exclusive == -1 { full } else { usable };
                let rect = place(&l.cur, bounds);
                l.rect = rect;
                if l.configured != Some((rect.2, rect.3)) {
                    l.configured = Some((rect.2, rect.3));
                    l.sent_serials.push(serial);
                    l.res.configure(serial, rect.2 as u32, rect.3 as u32);
                }
                if l.mapped && l.cur.exclusive > 0 {
                    let (z, m) = (l.cur.exclusive, l.cur.margin);
                    match exclusive_edge(&l.cur) {
                        TOP => {
                            usable.1 += z + m[0];
                            usable.3 -= z + m[0];
                        }
                        BOTTOM => usable.3 -= z + m[2],
                        LEFT => {
                            usable.0 += z + m[3];
                            usable.2 -= z + m[3];
                        }
                        RIGHT => usable.2 -= z + m[1],
                        _ => {}
                    }
                }
            }
        }
        usable.2 = usable.2.max(0);
        usable.3 = usable.3.max(0);
        let changed = self.usable != Some(usable);
        self.usable = Some(usable);
        if changed {
            self.windows_usable_changed();
        }
        self.dirty = true;
    }

    /// Mapped layer surfaces of one layer, back to front.
    pub fn mapped_layers(&self, layer: u32) -> Vec<WlSurface> {
        self.layers
            .iter()
            .filter(|s| s.data::<SurfaceData>().is_some_and(|d| d.0.lock().is_ok_and(|s| s.layer.as_ref().is_some_and(|l| l.mapped && l.cur.layer == layer))))
            .cloned()
            .collect()
    }

    pub fn has_exclusive_layer(&self) -> bool {
        self.exclusive_layer().is_some()
    }

    /// The topmost mapped top/overlay layer surface that wants the keyboard exclusively (lock screens, launchers).
    fn exclusive_layer(&self) -> Option<WlSurface> {
        [OVERLAY_LAYER, TOP_LAYER].iter().flat_map(|l| self.mapped_layers(*l).into_iter().rev()).find(|s| surf(s).layer.as_ref().is_some_and(|l| l.cur.kb == KB_EXCLUSIVE))
    }

    /// Keyboard focus rule for layers: an exclusive one takes the focus while it is mapped; when the last one goes the focus returns to the
    /// top window.
    pub fn update_layer_focus(&mut self) {
        if let Some(ex) = self.exclusive_layer() {
            self.exclusive_focus = Some(ex.clone());
            if self.seat.keyboard_focus() != Some(&ex) {
                crate::seat::set_keyboard_focus(self, Some(ex));
            }
            return;
        }
        // the exclusive layer is gone: if it still had the keyboard, the top window gets it back
        if let Some(gone) = self.exclusive_focus.take() {
            if self.seat.keyboard_focus() == Some(&gone) {
                let top = self.focus_candidate();
                crate::seat::set_keyboard_focus(self, top);
            }
        }
    }

    /// Is this surface a layer surface that takes keyboard focus on a click (on demand or exclusive)?
    pub fn layer_takes_click_focus(&self, surface: &WlSurface) -> bool {
        surf(surface).layer.as_ref().is_some_and(|l| l.mapped && l.cur.kb != KB_NONE)
    }
}
