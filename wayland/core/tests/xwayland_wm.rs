//! X11 windows in the compositor: the window manager thread's messages (`Input::Xwm`, here sent by hand: there is no X server on the host) and the
//! surfaces Xwayland made for them (xwayland_shell, here a plain client) become windows; commands go back to X (`FromComp`).
mod common;
use std::sync::{Arc, Mutex};
use twl_core::xwm::{FromComp, Rect, ToComp, WinInfo};
use twl_core::Input;
use wayland_server::Resource;

fn info(title: &str, x: i32, y: i32, w: u32, h: u32) -> WinInfo {
    WinInfo { title: title.into(), class: "XTerm".into(), transient_for: None, rect: Rect { x, y, w, h }, delete: true }
}

/// A server in floating mode that records what the compositor tells X.
fn server(name: &'static str) -> (common::Server, Arc<Mutex<Vec<FromComp>>>) {
    let server = common::spawn_server(name, (400, 300), false);
    server.tx.send(Input::Wm("mode:floating".into())).unwrap();
    let log: Arc<Mutex<Vec<FromComp>>> = Default::default();
    let l = log.clone();
    server.inspect(move |s| s.xwm.out = Some(Arc::new(move |c| l.lock().unwrap().push(c))));
    (server, log)
}

fn x11_surface(c: &mut common::Client, serial: u32) -> wayland_client::protocol::wl_surface::WlSurface {
    let surface = c.plain_surface();
    let xs = c.xwl_shell.clone().expect("xwayland shell").get_xwayland_surface(&surface, &c.qh(), ());
    xs.set_serial(serial, 0);
    c.pump();
    std::mem::forget(xs);
    surface
}

#[test]
fn a_managed_x11_window_becomes_a_toplevel_with_a_title_and_focus() {
    let (server, log) = server("twl-xwm-1");
    let mut c = common::Client::connect(&server, false);
    let surface = x11_surface(&mut c, 42);
    server.tx.send(Input::Xwm(ToComp::Added { w: 100, managed: true, info: info("xterm", 0, 0, 100, 80) })).unwrap();
    server.tx.send(Input::Xwm(ToComp::Serial { w: 100, serial: 42 })).unwrap();
    c.commit_buffer(&surface, 100, 80, 0xFF00FF00);
    let (tops, title, class, bar) = server.inspect(|s| {
        let t = s.toplevels.clone();
        let st = t.first().map(|f| { let g = f.data::<twl_core::compositor::SurfaceData>().unwrap().0.lock().unwrap(); (g.xdg.title.clone(), g.xdg.app_id.clone(), g.xdg.win.deco_server) });
        (t.len(), st.clone().map(|x| x.0), st.clone().map(|x| x.1), st.map(|x| x.2))
    });
    assert_eq!(tops, 1, "one window");
    assert_eq!((title.as_deref(), class.as_deref(), bar), (Some("xterm"), Some("XTerm"), Some(true)));
    let log = log.lock().unwrap().clone();
    assert!(log.contains(&FromComp::Focus { w: Some(100) }), "X is told which window has the focus: {log:?}");
    assert!(log.iter().any(|c| matches!(c, FromComp::Configure { w: 100, rect } if rect.w == 100 && rect.h == 80)), "X gets the window's rectangle: {log:?}");
    server.alive();
}

#[test]
fn the_order_of_the_halves_does_not_matter() {
    let (server, _log) = server("twl-xwm-order");
    let mut c = common::Client::connect(&server, false);
    // the surface has its buffer before the window manager has told about the window
    let surface = x11_surface(&mut c, 7);
    c.commit_buffer(&surface, 50, 50, 0xFF0000FF);
    assert_eq!(server.inspect(|s| s.toplevels.len()), 0, "nothing is shown without an X window");
    server.tx.send(Input::Xwm(ToComp::Added { w: 9, managed: true, info: info("late", 0, 0, 50, 50) })).unwrap();
    server.tx.send(Input::Xwm(ToComp::Serial { w: 9, serial: 7 })).unwrap();
    c.pump();
    assert_eq!(server.inspect(|s| s.toplevels.len()), 1, "shown once both halves are known");
    server.alive();
}

#[test]
fn unmapping_the_x_window_removes_it() {
    let (server, _log) = server("twl-xwm-unmap");
    let mut c = common::Client::connect(&server, false);
    let surface = x11_surface(&mut c, 1);
    server.tx.send(Input::Xwm(ToComp::Added { w: 5, managed: true, info: info("a", 0, 0, 40, 40) })).unwrap();
    server.tx.send(Input::Xwm(ToComp::Serial { w: 5, serial: 1 })).unwrap();
    c.commit_buffer(&surface, 40, 40, 0xFF00FF00);
    assert_eq!(server.inspect(|s| s.toplevels.len()), 1);
    server.tx.send(Input::Xwm(ToComp::Removed { w: 5 })).unwrap();
    c.pump();
    assert_eq!(server.inspect(|s| s.toplevels.len()), 0);
    server.alive();
}

#[test]
fn closing_an_x11_window_goes_to_the_window_manager() {
    let (server, log) = server("twl-xwm-close");
    let mut c = common::Client::connect(&server, false);
    let surface = x11_surface(&mut c, 3);
    server.tx.send(Input::Xwm(ToComp::Added { w: 11, managed: true, info: info("a", 0, 0, 40, 40) })).unwrap();
    server.tx.send(Input::Xwm(ToComp::Serial { w: 11, serial: 3 })).unwrap();
    c.commit_buffer(&surface, 40, 40, 0xFF00FF00);
    server.tx.send(Input::Wm("window:close".into())).unwrap();
    c.pump();
    server.inspect(|_| ());
    assert!(log.lock().unwrap().contains(&FromComp::Close { w: 11 }), "{:?}", log.lock().unwrap());
    server.alive();
}

#[test]
fn a_title_change_reaches_the_title_bar_state() {
    let (server, _log) = server("twl-xwm-title");
    let mut c = common::Client::connect(&server, false);
    let surface = x11_surface(&mut c, 4);
    server.tx.send(Input::Xwm(ToComp::Added { w: 12, managed: true, info: info("old", 0, 0, 40, 40) })).unwrap();
    server.tx.send(Input::Xwm(ToComp::Serial { w: 12, serial: 4 })).unwrap();
    c.commit_buffer(&surface, 40, 40, 0xFF00FF00);
    server.tx.send(Input::Xwm(ToComp::Title { w: 12, title: "new".into() })).unwrap();
    let title = server.inspect(|s| s.toplevels.first().map(|f| f.data::<twl_core::compositor::SurfaceData>().unwrap().0.lock().unwrap().xdg.title.clone()));
    assert_eq!(title.as_deref(), Some("new"));
    server.alive();
}

#[test]
fn an_override_redirect_window_is_drawn_where_x_put_it_and_is_not_a_toplevel() {
    let (server, _log) = server("twl-xwm-or");
    let mut c = common::Client::connect(&server, false);
    let surface = x11_surface(&mut c, 8);
    server.tx.send(Input::Xwm(ToComp::Added { w: 20, managed: false, info: info("", 150, 120, 60, 40) })).unwrap();
    server.tx.send(Input::Xwm(ToComp::Serial { w: 20, serial: 8 })).unwrap();
    c.commit_buffer(&surface, 60, 40, 0xFFFF0000);
    let (tops, or_rect, hit) = server.inspect(|s| {
        let r = s.unmanaged_x11().first().map(|(_, r)| *r);
        let hit = matches!(s.hit_test(160.0, 130.0), Some(twl_core::windows::Hit::Surface(..)));
        (s.toplevels.len(), r, hit)
    });
    assert_eq!(tops, 0, "a menu is no window");
    assert_eq!(or_rect, Some(Rect { x: 150, y: 120, w: 60, h: 40 }));
    assert!(hit, "pointer input reaches it where it is drawn");
    server.alive();
}

#[test]
fn a_destroyed_surface_does_not_upset_the_window_manager() {
    let (server, _log) = server("twl-xwm-gone");
    let mut c = common::Client::connect(&server, false);
    let surface = x11_surface(&mut c, 5);
    server.tx.send(Input::Xwm(ToComp::Added { w: 30, managed: true, info: info("a", 0, 0, 40, 40) })).unwrap();
    server.tx.send(Input::Xwm(ToComp::Serial { w: 30, serial: 5 })).unwrap();
    c.commit_buffer(&surface, 40, 40, 0xFF00FF00);
    surface.destroy();
    c.pump();
    server.tx.send(Input::Xwm(ToComp::Title { w: 30, title: "x".into() })).unwrap();
    server.tx.send(Input::Xwm(ToComp::Removed { w: 30 })).unwrap();
    assert_eq!(server.inspect(|s| s.toplevels.len()), 0);
    server.alive();
}
