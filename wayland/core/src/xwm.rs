//! The logic of the built-in X11 window manager (rootless Xwayland), independent of any X library: it sees `XEvent`s, asks the X server for
//! things through the `XConn` trait and reports to the compositor with `ToComp`; the compositor answers with `FromComp`. The real connection
//! (x11rb) implements `XConn` and turns protocol events into `XEvent`s; the tests use a recording mock. See wayland/README.md.

use std::collections::HashMap;

pub type XId = u32;

/// What the window manager needs from the X server.
pub trait XConn {
    /// Title (`_NET_WM_NAME`, else `WM_NAME`), `WM_CLASS` class, `WM_TRANSIENT_FOR`, supported `WM_PROTOCOLS` of a window.
    fn window_info(&mut self, w: XId) -> WinInfo;
    fn map_window(&mut self, w: XId);
    /// Moves and resizes the window; also answers a ConfigureRequest (the window gets a synthetic ConfigureNotify with this geometry).
    fn configure(&mut self, w: XId, rect: Rect);
    fn set_input_focus(&mut self, w: XId);
    /// `WM_DELETE_WINDOW` client message.
    fn send_delete(&mut self, w: XId);
    fn kill_client(&mut self, w: XId);
    /// `_NET_ACTIVE_WINDOW` on the root window (0 = none).
    fn set_active_window(&mut self, w: XId);
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: u32,
    pub h: u32,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WinInfo {
    pub title: String,
    pub class: String,
    pub transient_for: Option<XId>,
    pub rect: Rect,
    /// the window lists `WM_DELETE_WINDOW` in `WM_PROTOCOLS`
    pub delete: bool,
}

/// X events the window manager reacts to (already decoded).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum XEvent {
    /// a client wants to map a window (not override-redirect)
    MapRequest { w: XId },
    /// a client asks for a geometry (mask bits as in the protocol: x 1, y 2, width 4, height 8)
    ConfigureRequest { w: XId, rect: Rect, mask: u16 },
    /// an override-redirect window (menu, tooltip) was mapped: it is placed by its client, not by the window manager
    OverrideMapped { w: XId, rect: Rect },
    Unmapped { w: XId },
    Destroyed { w: XId },
    /// `WL_SURFACE_SERIAL` client message: the wl_surface of `w` has this serial (see xwayland_shell)
    SerialMessage { w: XId, serial: u64 },
    /// `_NET_WM_STATE` request: add (1), remove (0) or toggle (2) a state
    WantsState { w: XId, state: WmState, action: u32 },
    TitleChanged { w: XId },
    /// `_NET_ACTIVE_WINDOW` request from the window itself or a pager
    ActivateRequest { w: XId },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WmState {
    Fullscreen,
    MaximizedBoth,
}

/// Window manager -> compositor.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ToComp {
    /// a window to show; `managed` windows get title bars and layout, the others (menus, tooltips) stay where their rectangle says
    Added { w: XId, managed: bool, info: WinInfo },
    Removed { w: XId },
    Title { w: XId, title: String },
    /// the window's X11 serial: the compositor pairs it with the wl_surface that has the same one
    Serial { w: XId, serial: u64 },
    /// the client asks for a size (managed windows: the compositor decides); an override-redirect window moved
    WantsRect { w: XId, rect: Rect },
    WantsFullscreen { w: XId, on: bool },
    WantsMaximized { w: XId, on: bool },
    WantsActive { w: XId },
}

/// Compositor -> window manager.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FromComp {
    Configure { w: XId, rect: Rect },
    Focus { w: Option<XId> },
    Close { w: XId },
}

struct Win {
    managed: bool,
    info: WinInfo,
    mapped: bool,
}

pub struct Wm<C: XConn> {
    pub conn: C,
    wins: HashMap<XId, Win>,
    pub out: Vec<ToComp>,
    focus: Option<XId>,
}

impl<C: XConn> Wm<C> {
    pub fn new(conn: C) -> Self {
        Wm { conn, wins: HashMap::new(), out: Vec::new(), focus: None }
    }

    pub fn knows(&self, w: XId) -> bool {
        self.wins.contains_key(&w)
    }

    pub fn event(&mut self, ev: XEvent) {
        match ev {
            XEvent::MapRequest { w } => {
                let info = self.conn.window_info(w);
                // the window is mapped at once (Xwayland makes its wl_surface then); the compositor positions it when it has the surface
                self.conn.map_window(w);
                self.wins.insert(w, Win { managed: true, info: info.clone(), mapped: true });
                self.out.push(ToComp::Added { w, managed: true, info });
            }
            XEvent::OverrideMapped { w, rect } => {
                let mut info = self.conn.window_info(w);
                info.rect = rect;
                self.wins.insert(w, Win { managed: false, info: info.clone(), mapped: true });
                self.out.push(ToComp::Added { w, managed: false, info });
            }
            XEvent::ConfigureRequest { w, rect, mask } => {
                let Some(win) = self.wins.get_mut(&w) else {
                    // not mapped yet: nobody manages it, the request is granted as asked
                    self.conn.configure(w, rect);
                    return;
                };
                let mut r = win.info.rect;
                if mask & 1 != 0 { r.x = rect.x; }
                if mask & 2 != 0 { r.y = rect.y; }
                if mask & 4 != 0 { r.w = rect.w.max(1); }
                if mask & 8 != 0 { r.h = rect.h.max(1); }
                if win.managed {
                    // the compositor decides; the client is told the current geometry (ICCCM: a synthetic ConfigureNotify) until it does
                    let cur = win.info.rect;
                    self.out.push(ToComp::WantsRect { w, rect: r });
                    self.conn.configure(w, cur);
                } else {
                    win.info.rect = r;
                    self.conn.configure(w, r);
                    self.out.push(ToComp::WantsRect { w, rect: r });
                }
            }
            XEvent::Unmapped { w } => {
                if let Some(win) = self.wins.get_mut(&w) {
                    win.mapped = false;
                }
                if self.wins.contains_key(&w) {
                    self.out.push(ToComp::Removed { w });
                }
            }
            XEvent::Destroyed { w } => {
                let was_mapped = self.wins.remove(&w).map(|win| win.mapped).unwrap_or(false);
                if self.focus == Some(w) {
                    self.focus = None;
                }
                // an unmapped window was reported as removed already
                if was_mapped {
                    self.out.push(ToComp::Removed { w });
                }
            }
            XEvent::SerialMessage { w, serial } => self.out.push(ToComp::Serial { w, serial }),
            XEvent::WantsState { w, state, action } => {
                // action 0 remove, 1 add, 2 toggle (toggling is turned on: the compositor knows the real state and flips it itself)
                let on = action != 0;
                match state {
                    WmState::Fullscreen => self.out.push(ToComp::WantsFullscreen { w, on }),
                    WmState::MaximizedBoth => self.out.push(ToComp::WantsMaximized { w, on }),
                }
            }
            XEvent::TitleChanged { w } => {
                if self.wins.contains_key(&w) {
                    let info = self.conn.window_info(w);
                    let win = self.wins.get_mut(&w).unwrap();
                    if win.info.title != info.title {
                        win.info.title = info.title.clone();
                        self.out.push(ToComp::Title { w, title: info.title });
                    }
                }
            }
            XEvent::ActivateRequest { w } => self.out.push(ToComp::WantsActive { w }),
        }
    }

    pub fn command(&mut self, cmd: FromComp) {
        match cmd {
            FromComp::Configure { w, rect } => {
                if let Some(win) = self.wins.get_mut(&w) {
                    win.info.rect = rect;
                    self.conn.configure(w, rect);
                }
            }
            FromComp::Focus { w } => {
                if self.focus == w {
                    return;
                }
                self.focus = w;
                match w {
                    Some(w) if self.wins.contains_key(&w) => {
                        self.conn.set_input_focus(w);
                        self.conn.set_active_window(w);
                    }
                    _ => self.conn.set_active_window(0),
                }
            }
            FromComp::Close { w } => {
                if let Some(win) = self.wins.get(&w) {
                    if win.info.delete {
                        self.conn.send_delete(w);
                    } else {
                        self.conn.kill_client(w);
                    }
                }
            }
        }
    }

    /// Takes what is waiting for the compositor.
    pub fn drain(&mut self) -> Vec<ToComp> {
        std::mem::take(&mut self.out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct Mock {
        infos: HashMap<XId, WinInfo>,
        calls: Vec<String>,
    }
    impl XConn for Mock {
        fn window_info(&mut self, w: XId) -> WinInfo { self.infos.get(&w).cloned().unwrap_or_default() }
        fn map_window(&mut self, w: XId) { self.calls.push(format!("map {w}")); }
        fn configure(&mut self, w: XId, r: Rect) { self.calls.push(format!("configure {w} {} {} {} {}", r.x, r.y, r.w, r.h)); }
        fn set_input_focus(&mut self, w: XId) { self.calls.push(format!("focus {w}")); }
        fn send_delete(&mut self, w: XId) { self.calls.push(format!("delete {w}")); }
        fn kill_client(&mut self, w: XId) { self.calls.push(format!("kill {w}")); }
        fn set_active_window(&mut self, w: XId) { self.calls.push(format!("active {w}")); }
    }

    fn info(title: &str, delete: bool) -> WinInfo {
        WinInfo { title: title.into(), class: "XTerm".into(), transient_for: None, rect: Rect { x: 10, y: 20, w: 300, h: 200 }, delete }
    }
    fn wm_with(w: XId, i: WinInfo) -> Wm<Mock> {
        let mut m = Mock::default();
        m.infos.insert(w, i);
        Wm::new(m)
    }

    #[test]
    fn a_map_request_maps_the_window_and_reports_it() {
        let mut wm = wm_with(5, info("xterm", true));
        wm.event(XEvent::MapRequest { w: 5 });
        assert_eq!(wm.conn.calls, ["map 5"]);
        assert_eq!(wm.drain(), [ToComp::Added { w: 5, managed: true, info: info("xterm", true) }]);
        assert!(wm.knows(5));
    }

    #[test]
    fn override_redirect_windows_are_unmanaged_and_keep_their_rectangle() {
        let mut wm = wm_with(6, info("", false));
        let r = Rect { x: 100, y: 50, w: 80, h: 40 };
        wm.event(XEvent::OverrideMapped { w: 6, rect: r });
        let out = wm.drain();
        assert!(matches!(&out[..], [ToComp::Added { w: 6, managed: false, info }] if info.rect == r), "{out:?}");
        assert!(wm.conn.calls.is_empty(), "the window manager does not touch it");
    }

    #[test]
    fn a_managed_window_asking_for_a_size_is_told_the_current_one() {
        let mut wm = wm_with(5, info("a", true));
        wm.event(XEvent::MapRequest { w: 5 });
        wm.drain();
        wm.conn.calls.clear();
        wm.event(XEvent::ConfigureRequest { w: 5, rect: Rect { x: 0, y: 0, w: 640, h: 480 }, mask: 4 | 8 });
        assert_eq!(wm.drain(), [ToComp::WantsRect { w: 5, rect: Rect { x: 10, y: 20, w: 640, h: 480 } }]);
        assert_eq!(wm.conn.calls, ["configure 5 10 20 300 200"], "the client sees the unchanged geometry until the compositor decides");
        // the compositor decides
        wm.command(FromComp::Configure { w: 5, rect: Rect { x: 0, y: 30, w: 500, h: 400 } });
        assert_eq!(wm.conn.calls.last().unwrap(), "configure 5 0 30 500 400");
    }

    #[test]
    fn an_unmapped_window_gets_its_request_granted() {
        let mut wm = Wm::new(Mock::default());
        wm.event(XEvent::ConfigureRequest { w: 9, rect: Rect { x: 1, y: 2, w: 30, h: 40 }, mask: 15 });
        assert_eq!(wm.conn.calls, ["configure 9 1 2 30 40"]);
        assert!(wm.drain().is_empty());
    }

    #[test]
    fn unmap_then_destroy_reports_removal_once() {
        let mut wm = wm_with(5, info("a", true));
        wm.event(XEvent::MapRequest { w: 5 });
        wm.drain();
        wm.event(XEvent::Unmapped { w: 5 });
        wm.event(XEvent::Destroyed { w: 5 });
        assert_eq!(wm.drain(), [ToComp::Removed { w: 5 }]);
        assert!(!wm.knows(5));
    }

    #[test]
    fn a_destroyed_mapped_window_is_removed() {
        let mut wm = wm_with(5, info("a", true));
        wm.event(XEvent::MapRequest { w: 5 });
        wm.drain();
        wm.event(XEvent::Destroyed { w: 5 });
        assert_eq!(wm.drain(), [ToComp::Removed { w: 5 }]);
    }

    #[test]
    fn the_serial_message_goes_to_the_compositor() {
        let mut wm = wm_with(5, info("a", true));
        wm.event(XEvent::SerialMessage { w: 5, serial: 0x1_0000_0002 });
        assert_eq!(wm.drain(), [ToComp::Serial { w: 5, serial: 0x1_0000_0002 }]);
    }

    #[test]
    fn a_changed_title_is_reported_once() {
        let mut wm = wm_with(5, info("old", true));
        wm.event(XEvent::MapRequest { w: 5 });
        wm.drain();
        wm.conn.infos.insert(5, info("new", true));
        wm.event(XEvent::TitleChanged { w: 5 });
        wm.event(XEvent::TitleChanged { w: 5 });
        assert_eq!(wm.drain(), [ToComp::Title { w: 5, title: "new".into() }]);
    }

    #[test]
    fn close_asks_politely_when_the_window_supports_it_else_kills() {
        let mut wm = wm_with(5, info("polite", true));
        wm.conn.infos.insert(6, info("rude", false));
        wm.event(XEvent::MapRequest { w: 5 });
        wm.event(XEvent::MapRequest { w: 6 });
        wm.conn.calls.clear();
        wm.command(FromComp::Close { w: 5 });
        wm.command(FromComp::Close { w: 6 });
        assert_eq!(wm.conn.calls, ["delete 5", "kill 6"]);
    }

    #[test]
    fn focus_sets_the_input_focus_and_the_active_window_once() {
        let mut wm = wm_with(5, info("a", true));
        wm.event(XEvent::MapRequest { w: 5 });
        wm.conn.calls.clear();
        wm.command(FromComp::Focus { w: Some(5) });
        wm.command(FromComp::Focus { w: Some(5) });
        assert_eq!(wm.conn.calls, ["focus 5", "active 5"]);
        wm.command(FromComp::Focus { w: None });
        assert_eq!(wm.conn.calls.last().unwrap(), "active 0");
    }

    #[test]
    fn state_requests_become_compositor_wishes() {
        let mut wm = wm_with(5, info("a", true));
        wm.event(XEvent::WantsState { w: 5, state: WmState::Fullscreen, action: 1 });
        wm.event(XEvent::WantsState { w: 5, state: WmState::MaximizedBoth, action: 0 });
        assert_eq!(wm.drain(), [ToComp::WantsFullscreen { w: 5, on: true }, ToComp::WantsMaximized { w: 5, on: false }]);
    }
}
