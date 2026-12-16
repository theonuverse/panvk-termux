//! wl_subcompositor / wl_subsurface. Every parent keeps a z-ordered `stack` (itself and its subsurfaces, back to front);
//! the scene expands it recursively. Order and position are the parent's state: they change with its commit. A
//! synchronised subsurface (the default, and inherited by its own subsurfaces) caches its commits until then too;
//! see `compositor::Commit`.

use crate::compositor::{Surf, SurfaceData};
use crate::state::State;
use crate::xdg::Placed;
use wayland_server::protocol::{
    wl_subcompositor::{self, WlSubcompositor},
    wl_subsurface::{self, WlSubsurface},
    wl_surface::WlSurface,
};
use wayland_server::{Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New, Resource};

pub fn init(dh: &DisplayHandle) {
    dh.create_global::<State, WlSubcompositor, ()>(1, ());
}

pub struct SubInfo {
    pub parent: WlSurface,
    /// position relative to the parent's origin, logical units
    pub pos: (i32, i32),
    /// `set_position` since the parent's last commit
    pub(crate) pending_pos: Option<(i32, i32)>,
    /// `set_sync` (the initial mode) or `set_desync`
    pub(crate) sync: bool,
}

pub(crate) fn surf(s: &WlSurface) -> std::sync::MutexGuard<'_, Surf> {
    s.data::<SurfaceData>().expect("wl_surface data").0.lock().unwrap()
}

pub struct SubData {
    surface: WlSurface,
}

impl GlobalDispatch<WlSubcompositor, ()> for State {
    fn bind(_: &mut Self, _: &DisplayHandle, _: &Client, res: New<WlSubcompositor>, _: &(), init: &mut DataInit<'_, Self>) {
        init.init(res, ());
    }
}

/// Does the surface cache its commits for its parent? So it does if it or any subsurface above it is synchronised.
pub(crate) fn is_sync(surface: &WlSurface) -> bool {
    let mut cur = surface.clone();
    for _ in 0..64 {
        let Some((sync, parent)) = surf(&cur).sub.as_ref().map(|i| (i.sync, i.parent.clone())) else { return false };
        if !parent.is_alive() {
            return false; // the subsurface is inert
        }
        if sync {
            return true;
        }
        cur = parent;
    }
    false
}

/// Applies the cached state of `surface` and of the subsurfaces under it, where they are no longer synchronised.
fn flush(state: &mut State, surface: &WlSurface) {
    if !is_sync(surface) {
        let cached = std::mem::take(&mut surf(surface).cached);
        if !cached.is_empty() {
            crate::compositor::submit(state, cached);
        }
    }
    let children: Vec<WlSurface> = surf(surface).order.iter().filter(|c| *c != surface).cloned().collect();
    for c in children {
        flush(state, &c);
    }
}

/// Is `maybe_ancestor` the surface itself or one of its parents?
fn is_ancestor_or_self(surface: &WlSurface, maybe_ancestor: &WlSurface) -> bool {
    let mut cur = surface.clone();
    for _ in 0..64 {
        if cur == *maybe_ancestor {
            return true;
        }
        let Some(p) = surf(&cur).sub.as_ref().map(|i| i.parent.clone()) else { return false };
        cur = p;
    }
    true // absurdly deep: refuse
}

impl Dispatch<WlSubcompositor, ()> for State {
    fn request(_: &mut Self, _: &Client, comp: &WlSubcompositor, req: wl_subcompositor::Request, _: &(), _: &DisplayHandle, init: &mut DataInit<'_, Self>) {
        if let wl_subcompositor::Request::GetSubsurface { id, surface, parent } = req {
            if is_ancestor_or_self(&parent, &surface) {
                return comp.post_error(wl_subcompositor::Error::BadSurface, "a surface cannot be its own ancestor");
            }
            {
                let s = surf(&surface);
                if s.sub.is_some() || !matches!(s.xdg.role, crate::xdg::Role::None) {
                    return comp.post_error(wl_subcompositor::Error::BadSurface, "surface already has a role");
                }
            }
            init.init(id, SubData { surface: surface.clone() });
            surf(&surface).sub = Some(SubInfo { parent: parent.clone(), pos: (0, 0), pending_pos: None, sync: true });
            let mut p = surf(&parent);
            if p.order.is_empty() {
                p.order.push(parent.clone());
            }
            p.order.push(surface);
            p.order_changed = true;
        }
    }
}

impl Dispatch<WlSubsurface, SubData> for State {
    fn request(state: &mut Self, _: &Client, sub: &WlSubsurface, req: wl_subsurface::Request, data: &SubData, _: &DisplayHandle, _: &mut DataInit<'_, Self>) {
        use wl_subsurface::Request as R;
        let surface = &data.surface;
        match req {
            R::SetPosition { x, y } => {
                if let Some(i) = surf(surface).sub.as_mut() {
                    i.pending_pos = Some((x, y));
                }
            }
            R::PlaceAbove { sibling } => restack(sub, surface, &sibling, true),
            R::PlaceBelow { sibling } => restack(sub, surface, &sibling, false),
            R::SetSync => {
                if let Some(i) = surf(surface).sub.as_mut() {
                    i.sync = true;
                }
            }
            R::SetDesync => {
                if let Some(i) = surf(surface).sub.as_mut() {
                    i.sync = false;
                }
                flush(state, surface);
            }
            _ => {}
        }
    }

    fn destroyed(state: &mut Self, _: wayland_server::backend::ClientId, _: &WlSubsurface, data: &SubData) {
        detach(&data.surface);
        flush(state, &data.surface);
        state.dirty = true;
    }
}

/// Moves `surface` just above or below `sibling` in their parent's stack (the sibling may be the parent itself).
fn restack(sub: &WlSubsurface, surface: &WlSurface, sibling: &WlSurface, above: bool) {
    let Some(parent) = surf(surface).sub.as_ref().map(|i| i.parent.clone()) else { return };
    let mut p = surf(&parent);
    let Some(at) = p.order.iter().position(|s| s == sibling) else {
        return sub.post_error(wl_subsurface::Error::BadSurface, "sibling is not a sibling or the parent");
    };
    if sibling == surface {
        return sub.post_error(wl_subsurface::Error::BadSurface, "a subsurface cannot be placed relative to itself");
    }
    p.order.retain(|s| s != surface);
    let at = p.order.iter().position(|s| s == sibling).unwrap_or(at);
    p.order.insert(if above { at + 1 } else { at }, surface.clone());
    p.order_changed = true;
}

/// The subsurface role goes away: the surface stops being drawn with its parent.
pub(crate) fn detach(surface: &WlSurface) {
    let Some(info) = surf(surface).sub.take() else { return };
    if let Some(d) = info.parent.data::<SurfaceData>() {
        if let Ok(mut p) = d.0.try_lock() {
            // removal does not wait for a commit
            let p = &mut *p;
            for stack in [&mut p.stack, &mut p.order] {
                stack.retain(|s| s != surface);
                if stack.len() == 1 {
                    stack.clear();
                }
            }
        }
    }
}

/// Appends `root` and its (recursive) subsurfaces to `out`, back to front. `pos` is where `root` lands.
pub fn expand(root: &WlSurface, pos: (i32, i32), origin: (i32, i32), out: &mut Vec<Placed>) {
    let stack = surf(root).stack.clone();
    if stack.is_empty() {
        out.push(Placed { surface: root.clone(), pos, origin });
        return;
    }
    for e in stack {
        if e == *root {
            out.push(Placed { surface: root.clone(), pos, origin });
        } else {
            let sp = surf(&e).sub.as_ref().map(|i| i.pos).unwrap_or((0, 0));
            expand(&e, (pos.0 + sp.0, pos.1 + sp.1), origin, out);
        }
    }
}
