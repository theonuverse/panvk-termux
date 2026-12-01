//! X11 windows in the compositor (rootless Xwayland). The window manager thread (`xconn.rs`, logic in `xwm.rs`) reports X windows as `ToComp`
//! messages (`Input::Xwm`); a window is shown once both halves are there: the X window (MapRequest) with its serial, and the wl_surface that
//! Xwayland gave the same serial (`xwayland_shell`) with its first buffer. Then the surface is a toplevel like any other (title bar, layout,
//! focus, taskbar), only that "configure" is an X `ConfigureWindow` and "close" is `WM_DELETE_WINDOW` (`FromComp`). Override-redirect windows
//! (menus, tooltips) are drawn where X says and are not managed. See docs/XWM.md.

use crate::compositor::{Surf, SurfaceData};
use crate::state::State;
use crate::windows::Mode;
use crate::xwm::{FromComp, Rect as XRect, ToComp, WinInfo, XId};
use std::collections::HashMap;
use std::sync::Arc;
use wayland_server::protocol::wl_surface::WlSurface;
use wayland_server::Resource;

fn surf(s: &WlSurface) -> std::sync::MutexGuard<'_, Surf> {
    s.data::<SurfaceData>().unwrap().0.lock().unwrap()
}

pub struct XWin {
    pub managed: bool,
    pub info: WinInfo,
    pub serial: Option<u64>,
    pub surface: Option<WlSurface>,
    /// the last geometry sent to X, so an unchanged layout sends nothing
    pub last_conf: Option<XRect>,
}

#[derive(Default)]
pub struct XwmState {
    pub wins: HashMap<XId, XWin>,
    /// the way to the X11 window manager thread (None: no Xwayland connected)
    pub out: Option<Arc<dyn Fn(FromComp) + Send + Sync>>,
    /// mapped override-redirect surfaces, drawn at their X rectangle above the windows
    pub unmanaged: Vec<WlSurface>,
}

/// Called after every commit of a surface: shows an X11 surface when it has a window and a buffer, hides it when the buffer goes.
pub fn on_commit(state: &mut State, surface: &WlSurface, s: &mut Surf) {
    let Some(x) = s.xwl.as_ref() else { return };
    let (x11, mapped) = (x.x11, x.mapped);
    let Some(w) = x11 else { return };
    let has_buffer = s.size.0 > 0;
    if has_buffer && !mapped {
        map(state, surface, s, w);
    } else if !has_buffer && mapped {
        unmap(state, surface, s);
    }
}

fn map(state: &mut State, surface: &WlSurface, s: &mut Surf, w: XId) {
    log::info!("xwm: showing X window {w} ({}x{})", s.size.0, s.size.1);
    let Some(win) = state.xwm.wins.get(&w) else { return };
    let (managed, info) = (win.managed, win.info.clone());
    s.xwl.as_mut().unwrap().mapped = true;
    s.xdg.title = info.title.clone();
    s.xdg.app_id = info.class.clone();
    if managed {
        s.xdg.mapped = true;
        s.xdg.win.deco_server = true;
        state.toplevels.push(surface.clone());
        crate::windows::init_window(state, s);
        if !state.has_exclusive_layer() {
            crate::seat::set_keyboard_focus(state, Some(surface.clone()));
        }
    } else {
        state.xwm.unmanaged.push(surface.clone());
    }
    state.relayout = true;
    state.dirty = true;
}

fn unmap(state: &mut State, surface: &WlSurface, s: &mut Surf) {
    if let Some(x) = s.xwl.as_mut() {
        x.mapped = false;
    }
    s.xdg.mapped = false;
    state.xwm.unmanaged.retain(|u| u != surface);
    state.remove_from_lists(surface);
}

impl State {
    fn xwm_send(&self, cmd: FromComp) {
        if let Some(out) = &self.xwm.out {
            out(cmd);
        }
    }

    /// The X window of a surface that Xwayland made for one.
    /// Looked up in the window table, not through the surface: callers may hold the surface's lock (a commit).
    pub fn x11_window_of(&self, surface: &WlSurface) -> Option<XId> {
        self.xwm.wins.iter().find(|(_, w)| w.surface.as_ref() == Some(surface)).map(|(id, _)| *id)
    }

    /// Pairs every X window that has a serial with the surface carrying the same serial (called when either half arrives).
    pub fn xwm_pair_all(&mut self) {
        let todo: Vec<(XId, u64)> = self.xwm.wins.iter().filter(|(_, w)| w.surface.is_none()).filter_map(|(id, w)| w.serial.map(|s| (*id, s))).collect();
        for (w, serial) in todo {
            let Some(surface) = self.xwayland_surface_for_serial(serial) else { continue };
            {
                let mut s = surf(&surface);
                match s.xwl.as_mut() {
                    Some(x) if x.x11.is_none() => x.x11 = Some(w),
                    _ => continue,
                }
            }
            log::info!("xwm: X window {w} paired with a surface (serial {serial})");
            // the table knows the pair before anything is shown (showing a window moves the focus, which looks the window up)
            if let Some(win) = self.xwm.wins.get_mut(&w) {
                win.surface = Some(surface.clone());
            }
            let mut s = surf(&surface);
            // a surface that already has its first buffer is shown now
            if s.size.0 > 0 {
                map(self, &surface, &mut s, w);
            }
        }
    }

    /// The X connection ended (Xwayland exited): its windows are gone.
    pub fn xwm_disconnected(&mut self) {
        self.xwm.out = None;
        let ids: Vec<XId> = self.xwm.wins.keys().copied().collect();
        for w in ids {
            self.xwm_event(ToComp::Removed { w });
        }
    }

    /// A message from the X11 window manager.
    pub fn xwm_event(&mut self, ev: ToComp) {
        log::info!("xwm: {ev:?}");
        match ev {
            ToComp::Added { w, managed, info } => {
                self.xwm.wins.insert(w, XWin { managed, info, serial: None, surface: None, last_conf: None });
            }
            ToComp::Serial { w, serial } => {
                if let Some(win) = self.xwm.wins.get_mut(&w) {
                    win.serial = Some(serial);
                }
                self.xwm_pair_all();
            }
            ToComp::Removed { w } => {
                if let Some(win) = self.xwm.wins.remove(&w) {
                    if let Some(surface) = win.surface.filter(|s| s.is_alive()) {
                        let mut s = surf(&surface);
                        unmap(self, &surface, &mut s);
                        if let Some(x) = s.xwl.as_mut() {
                            x.x11 = None;
                        }
                    }
                }
            }
            ToComp::Title { w, title } => {
                if let Some(win) = self.xwm.wins.get_mut(&w) {
                    win.info.title = title.clone();
                    if let Some(surface) = win.surface.clone().filter(|s| s.is_alive()) {
                        surf(&surface).xdg.title = title;
                        self.dirty = true;
                    }
                }
            }
            ToComp::WantsRect { w, rect } => {
                let Some(win) = self.xwm.wins.get_mut(&w) else { return };
                win.info.rect = rect;
                let surface = win.surface.clone().filter(|s| s.is_alive());
                if win.managed {
                    // a free floating window may choose its size
                    if let Some(surface) = surface {
                        let free = {
                            let mut s = surf(&surface);
                            let free = !s.xdg.win.maximized && !s.xdg.fullscreen;
                            if free && self.wm.mode == Mode::Floating {
                                let r = s.xdg.win.rect;
                                s.xdg.win.rect = (r.0, r.1, rect.w as i32, rect.h as i32);
                            }
                            free
                        };
                        if free && self.wm.mode == Mode::Floating {
                            self.configure_window(&surface, false);
                            self.relayout = true;
                        }
                    }
                } else {
                    self.dirty = true;
                }
            }
            ToComp::WantsFullscreen { w, on } => {
                if let Some(surface) = self.xwm.wins.get(&w).and_then(|x| x.surface.clone()).filter(|s| s.is_alive()) {
                    if surf(&surface).xdg.fullscreen != on {
                        self.toggle_fullscreen(&surface);
                    }
                }
            }
            ToComp::WantsMaximized { w, on } => {
                if let Some(surface) = self.xwm.wins.get(&w).and_then(|x| x.surface.clone()).filter(|s| s.is_alive()) {
                    if surf(&surface).xdg.win.maximized != on {
                        self.toggle_maximize(&surface);
                    }
                }
            }
            ToComp::WantsActive { w } => {
                if let Some(surface) = self.xwm.wins.get(&w).and_then(|x| x.surface.clone()).filter(|s| s.is_alive()) {
                    if self.toplevels.contains(&surface) {
                        self.focus_window(&surface);
                    }
                }
            }
        }
    }

    /// `configure_window` of an X11 toplevel: the window's rectangle goes to X (logical coordinates are X coordinates).
    pub fn xwayland_configure(&mut self, surface: &WlSurface, force: bool) {
        let Some(w) = self.x11_window_of(surface) else { return };
        let free = self.wm.mode == Mode::Floating && !surf(surface).xdg.win.placed;
        let Some((rect, _)) = self.content_rect_of(surface) else { return };
        if free {
            return;
        }
        let r = XRect { x: rect.0, y: rect.1, w: rect.2.max(1) as u32, h: rect.3.max(1) as u32 };
        let Some(win) = self.xwm.wins.get_mut(&w) else { return };
        if !force && win.last_conf == Some(r) {
            return;
        }
        win.last_conf = Some(r);
        self.xwm_send(FromComp::Configure { w, rect: r });
    }

    /// Close request of the window manager (title bar button, Super+Q) for an X11 window.
    pub fn xwayland_close(&self, surface: &WlSurface) -> bool {
        let Some(w) = self.x11_window_of(surface) else { return false };
        self.xwm_send(FromComp::Close { w });
        true
    }

    /// The keyboard focus moved: tell X which window is active.
    pub fn xwayland_focus(&mut self, new: Option<&WlSurface>) {
        if self.xwm.out.is_none() {
            return;
        }
        let w = new.and_then(|s| self.x11_window_of(s));
        self.xwm_send(FromComp::Focus { w });
    }

    /// Override-redirect surfaces with their rectangle, back to front.
    pub fn unmanaged_x11(&self) -> Vec<(WlSurface, XRect)> {
        self.xwm.unmanaged.iter().filter(|s| s.is_alive()).filter_map(|s| {
            let w = surf(s).xwl.as_ref().and_then(|x| x.x11)?;
            Some((s.clone(), self.xwm.wins.get(&w)?.info.rect))
        }).collect()
    }
}
