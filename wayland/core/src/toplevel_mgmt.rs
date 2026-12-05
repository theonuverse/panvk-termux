//! Window lists for panels and taskbars: `zwlr_foreign_toplevel_manager_v1` (v3: title, app id, state, activate / close / minimize /
//! maximize / fullscreen) and `ext_foreign_toplevel_list_v1` (title, app id, identifier; read only).
//!
//! `State::sync_toplevels` runs after every event loop pass: it creates handles for new windows, sends what changed (title, app id,
//! maximized / minimized / activated / fullscreen) and closes the handles of windows that went away. It does nothing while no client
//! has bound either protocol.

use crate::state::State;
use wayland_protocols::ext::foreign_toplevel_list::v1::server::{
    ext_foreign_toplevel_handle_v1::{self, ExtForeignToplevelHandleV1},
    ext_foreign_toplevel_list_v1::{self, ExtForeignToplevelListV1},
};
use wayland_protocols_wlr::foreign_toplevel::v1::server::{
    zwlr_foreign_toplevel_handle_v1::{self, ZwlrForeignToplevelHandleV1},
    zwlr_foreign_toplevel_manager_v1::{self, ZwlrForeignToplevelManagerV1},
};
use wayland_server::protocol::wl_surface::WlSurface;
use wayland_server::{Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New, Resource};

pub fn init(dh: &DisplayHandle) {
    dh.create_global::<State, ZwlrForeignToplevelManagerV1, ()>(3, ());
    dh.create_global::<State, ExtForeignToplevelListV1, ()>(1, ());
}

/// What a taskbar shows of a window.
#[derive(Clone, PartialEq, Eq, Default)]
pub struct Snap {
    title: String,
    app_id: String,
    maximized: bool,
    minimized: bool,
    activated: bool,
    fullscreen: bool,
}

pub struct Record {
    surface: WlSurface,
    ident: String,
    /// what the handles were last told (None before the first send)
    last: Option<Snap>,
    wlr: Vec<ZwlrForeignToplevelHandleV1>,
    ext: Vec<ExtForeignToplevelHandleV1>,
}

#[derive(Default)]
pub struct ToplevelMgmt {
    records: Vec<Record>,
    wlr: Vec<ZwlrForeignToplevelManagerV1>,
    ext: Vec<ExtForeignToplevelListV1>,
    next: u64,
}

impl ToplevelMgmt {
    fn listening(&self) -> bool {
        !self.wlr.is_empty() || !self.ext.is_empty()
    }
}

fn wlr_states(s: &Snap) -> Vec<u8> {
    let mut out = Vec::new();
    for (on, v) in [(s.maximized, 0u32), (s.minimized, 1), (s.activated, 2), (s.fullscreen, 3)] {
        if on {
            out.extend_from_slice(&v.to_ne_bytes());
        }
    }
    out
}

// ---- wlr --------------------------------------------------------------------------------------------------------------------------

impl GlobalDispatch<ZwlrForeignToplevelManagerV1, ()> for State {
    fn bind(state: &mut Self, dh: &DisplayHandle, client: &Client, res: New<ZwlrForeignToplevelManagerV1>, _: &(), init: &mut DataInit<'_, Self>) {
        let mgr = init.init(res, ());
        // every existing window, with its current state
        for i in 0..state.tl.records.len() {
            let surface = state.tl.records[i].surface.clone();
            let snap = state.snap_of(&surface);
            let Ok(h) = client.create_resource::<ZwlrForeignToplevelHandleV1, WlSurface, State>(dh, mgr.version(), surface.clone()) else { continue };
            mgr.toplevel(&h);
            state.send_wlr(&h, &snap, None, true);
            state.tl.records[i].wlr.push(h);
        }
        state.tl.wlr.push(mgr);
    }
}

impl Dispatch<ZwlrForeignToplevelManagerV1, ()> for State {
    fn request(state: &mut Self, _: &Client, mgr: &ZwlrForeignToplevelManagerV1, req: zwlr_foreign_toplevel_manager_v1::Request, _: &(), _: &DisplayHandle, _: &mut DataInit<'_, Self>) {
        if let zwlr_foreign_toplevel_manager_v1::Request::Stop = req {
            state.tl.wlr.retain(|m| m.id() != mgr.id());
            mgr.finished();
        }
    }
    fn destroyed(state: &mut State, _: wayland_server::backend::ClientId, mgr: &ZwlrForeignToplevelManagerV1, _: &()) {
        state.tl.wlr.retain(|m| m.id() != mgr.id());
    }
}

impl Dispatch<ZwlrForeignToplevelHandleV1, WlSurface> for State {
    fn request(state: &mut Self, _: &Client, _: &ZwlrForeignToplevelHandleV1, req: zwlr_foreign_toplevel_handle_v1::Request, surface: &WlSurface, _: &DisplayHandle, _: &mut DataInit<'_, Self>) {
        use zwlr_foreign_toplevel_handle_v1::Request as R;
        if !surface.is_alive() || !state.toplevels.contains(surface) {
            return;
        }
        let snap = state.snap_of(surface);
        match req {
            R::SetMaximized if !snap.maximized => state.toggle_maximize(surface),
            R::UnsetMaximized if snap.maximized => state.toggle_maximize(surface),
            R::SetMinimized => state.minimize_window(surface),
            R::UnsetMinimized | R::Activate { .. } => state.focus_window(surface),
            R::Close => state.close_window(surface),
            R::SetFullscreen { .. } if !snap.fullscreen => state.toggle_fullscreen(surface),
            R::UnsetFullscreen if snap.fullscreen => state.toggle_fullscreen(surface),
            _ => {}
        }
    }
    fn destroyed(state: &mut State, _: wayland_server::backend::ClientId, h: &ZwlrForeignToplevelHandleV1, _: &WlSurface) {
        for r in &mut state.tl.records {
            r.wlr.retain(|x| x.id() != h.id());
        }
    }
}

// ---- ext ----------------------------------------------------------------------------------------------------------------------------

impl GlobalDispatch<ExtForeignToplevelListV1, ()> for State {
    fn bind(state: &mut Self, dh: &DisplayHandle, client: &Client, res: New<ExtForeignToplevelListV1>, _: &(), init: &mut DataInit<'_, Self>) {
        let list = init.init(res, ());
        for i in 0..state.tl.records.len() {
            let surface = state.tl.records[i].surface.clone();
            let snap = state.snap_of(&surface);
            let ident = state.tl.records[i].ident.clone();
            let Ok(h) = client.create_resource::<ExtForeignToplevelHandleV1, WlSurface, State>(dh, list.version(), surface.clone()) else { continue };
            list.toplevel(&h);
            h.identifier(ident);
            h.title(snap.title.clone());
            h.app_id(snap.app_id.clone());
            h.done();
            state.tl.records[i].ext.push(h);
        }
        state.tl.ext.push(list);
    }
}

impl Dispatch<ExtForeignToplevelListV1, ()> for State {
    fn request(state: &mut Self, _: &Client, list: &ExtForeignToplevelListV1, req: ext_foreign_toplevel_list_v1::Request, _: &(), _: &DisplayHandle, _: &mut DataInit<'_, Self>) {
        if let ext_foreign_toplevel_list_v1::Request::Stop = req {
            state.tl.ext.retain(|m| m.id() != list.id());
            list.finished();
        }
    }
    fn destroyed(state: &mut State, _: wayland_server::backend::ClientId, list: &ExtForeignToplevelListV1, _: &()) {
        state.tl.ext.retain(|m| m.id() != list.id());
    }
}

impl Dispatch<ExtForeignToplevelHandleV1, WlSurface> for State {
    fn request(_: &mut Self, _: &Client, _: &ExtForeignToplevelHandleV1, _: ext_foreign_toplevel_handle_v1::Request, _: &WlSurface, _: &DisplayHandle, _: &mut DataInit<'_, Self>) {}
    fn destroyed(state: &mut State, _: wayland_server::backend::ClientId, h: &ExtForeignToplevelHandleV1, _: &WlSurface) {
        for r in &mut state.tl.records {
            r.ext.retain(|x| x.id() != h.id());
        }
    }
}

// ---- keeping the handles up to date -------------------------------------------------------------------------------------------------

impl State {
    fn snap_of(&self, surface: &WlSurface) -> Snap {
        let Some(sd) = surface.data::<crate::compositor::SurfaceData>() else { return Snap::default() };
        let s = sd.0.lock().unwrap();
        Snap {
            title: s.xdg.title.clone(),
            app_id: s.xdg.app_id.clone(),
            maximized: s.xdg.win.maximized,
            minimized: s.xdg.win.minimized,
            // as in wlroots compositors, a panel taking the keyboard does not deactivate the window
            activated: !s.xdg.win.minimized && self.active_window.as_ref() == Some(surface),
            fullscreen: s.xdg.fullscreen,
        }
    }

    /// Sends a window's data to one wlr handle: everything on the first send (`full`), else the fields that differ from `old`.
    fn send_wlr(&self, h: &ZwlrForeignToplevelHandleV1, new: &Snap, old: Option<&Snap>, full: bool) {
        if full || old.is_none_or(|o| o.title != new.title) {
            h.title(new.title.clone());
        }
        if full || old.is_none_or(|o| o.app_id != new.app_id) {
            h.app_id(new.app_id.clone());
        }
        if full {
            for o in self.outputs.iter().filter(|o| o.is_alive() && crate::seat::same_client(*o, h)) {
                h.output_enter(o);
            }
        }
        if full || old.is_none_or(|o| (o.maximized, o.minimized, o.activated, o.fullscreen) != (new.maximized, new.minimized, new.activated, new.fullscreen)) {
            h.state(wlr_states(new));
        }
        h.done();
    }

    /// Called after every event loop pass.
    pub fn sync_toplevels(&mut self) {
        self.tl.wlr.retain(|m| m.is_alive());
        self.tl.ext.retain(|m| m.is_alive());
        if !self.tl.listening() {
            return;
        }
        // windows that are gone
        let gone: Vec<usize> = (0..self.tl.records.len()).filter(|&i| !self.tl.records[i].surface.is_alive() || !self.toplevels.contains(&self.tl.records[i].surface)).collect();
        for i in gone.into_iter().rev() {
            let r = self.tl.records.remove(i);
            for h in r.wlr.iter().filter(|h| h.is_alive()) {
                h.closed();
            }
            for h in r.ext.iter().filter(|h| h.is_alive()) {
                h.closed();
            }
        }
        // new windows
        for s in self.toplevels.clone() {
            if self.tl.records.iter().any(|r| r.surface == s) {
                continue;
            }
            self.tl.next += 1;
            let ident = format!("twl-{}", self.tl.next);
            let mut rec = Record { surface: s.clone(), ident, last: None, wlr: vec![], ext: vec![] };
            for mgr in self.tl.wlr.clone() {
                if let Some(client) = mgr.client() {
                    if let Ok(h) = client.create_resource::<ZwlrForeignToplevelHandleV1, WlSurface, State>(&self.dh, mgr.version(), s.clone()) {
                        mgr.toplevel(&h);
                        rec.wlr.push(h);
                    }
                }
            }
            for list in self.tl.ext.clone() {
                if let Some(client) = list.client() {
                    if let Ok(h) = client.create_resource::<ExtForeignToplevelHandleV1, WlSurface, State>(&self.dh, list.version(), s.clone()) {
                        list.toplevel(&h);
                        h.identifier(rec.ident.clone());
                        rec.ext.push(h);
                    }
                }
            }
            self.tl.records.push(rec);
        }
        // changes
        for i in 0..self.tl.records.len() {
            let surface = self.tl.records[i].surface.clone();
            let new = self.snap_of(&surface);
            let old = self.tl.records[i].last.clone();
            if old.as_ref() == Some(&new) {
                continue;
            }
            let first = old.is_none();
            for h in self.tl.records[i].wlr.iter().filter(|h| h.is_alive()) {
                self.send_wlr(h, &new, old.as_ref(), first);
            }
            for h in self.tl.records[i].ext.iter().filter(|h| h.is_alive()) {
                if first || old.as_ref().is_some_and(|o| o.title != new.title) {
                    h.title(new.title.clone());
                }
                if first || old.as_ref().is_some_and(|o| o.app_id != new.app_id) {
                    h.app_id(new.app_id.clone());
                }
                h.done();
            }
            self.tl.records[i].last = Some(new);
        }
    }
}
