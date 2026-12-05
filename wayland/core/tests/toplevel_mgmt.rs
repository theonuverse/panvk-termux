//! zwlr_foreign_toplevel_manager_v1 and ext_foreign_toplevel_list_v1: what a taskbar sees and may do.
mod common;
use wayland_client::Proxy;

type Handle = wayland_protocols_wlr::foreign_toplevel::v1::client::zwlr_foreign_toplevel_handle_v1::ZwlrForeignToplevelHandleV1;

fn handle(panel: &common::Client) -> Handle {
    panel.app.tl_handles.iter().rev().find_map(|h| h.downcast_ref::<Handle>().cloned()).expect("a handle")
}

#[test]
fn a_taskbar_sees_windows_titles_and_state_changes() {
    let server = common::spawn_server("twl-ftl", (400, 300), false);
    let mut panel = common::Client::connect(&server, false);
    let _m = panel.wlr_tl.clone().expect("wlr foreign toplevel");
    let _l = panel.ext_tl.clone().expect("ext foreign toplevel list");
    panel.pump();

    let mut a = common::Client::connect(&server, false);
    let wa = a.toplevel_filling(100, 50, 0xFF101010);
    wa.toplevel.as_ref().unwrap().set_title("First".into());
    wa.toplevel.as_ref().unwrap().set_app_id("org.example.first".into());
    a.wait("focus", |x| x.has("kb.enter"));
    panel.wait("title", |x| x.has("wlr.title First") && x.has("wlr.app_id org.example.first") && x.has("wlr.done"));
    panel.wait("activated (state [2])", |x| x.has("wlr.state [2]"));
    panel.wait("output", |x| x.has("wlr.output_enter"));
    panel.wait("ext list", |x| x.has("ext.title First") && x.has("ext.app_id org.example.first") && x.has("ext.identifier twl-1"));

    // a title change is one update
    wa.toplevel.as_ref().unwrap().set_title("Renamed".into());
    a.pump();
    panel.wait("new title", |x| x.has("wlr.title Renamed") && x.has("ext.title Renamed"));

    // a second window takes the activated state
    let mut b = common::Client::connect(&server, false);
    let wb = b.toplevel_filling(100, 50, 0xFF202020);
    wb.toplevel.as_ref().unwrap().set_title("Second".into());
    b.wait("b focus", |x| x.has("kb.enter"));
    panel.wait("second window", |x| x.has("wlr.title Second") && x.has("ext.identifier twl-2"));

    // the taskbar activates the first one, minimizes it, and closes it
    let first = panel.app.tl_handles.iter().find_map(|h| h.downcast_ref::<Handle>().cloned()).unwrap();
    first.set_minimized();
    panel.pump();
    panel.wait("minimized state", |x| x.has("wlr.state [1]"));
    first.activate(&panel.seat);
    panel.pump();
    panel.wait("activated again", |x| x.has("wlr.state [2]"));
    first.set_maximized();
    panel.pump();
    panel.wait("maximized", |x| x.has("wlr.state [0, 2]"));
    first.close();
    panel.pump();
    a.wait("the window was asked to close", |x| x.has("tl.close"));
    // when it goes away the taskbar is told
    a.disconnect();
    panel.wait("closed", |x| x.has("wlr.closed") && x.has("ext.closed"));
    let _ = handle(&panel);
    let _ = first.id();
    server.alive();
}

#[test]
fn a_taskbar_that_starts_late_gets_the_existing_windows() {
    let server = common::spawn_server("twl-ftl-late", (400, 300), false);
    let mut a = common::Client::connect(&server, false);
    let wa = a.toplevel_filling(100, 50, 0xFF101010);
    wa.toplevel.as_ref().unwrap().set_title("Early".into());
    a.wait("focus", |x| x.has("kb.enter"));
    let mut panel = common::Client::connect(&server, false);
    let _m = panel.wlr_tl.clone().unwrap();
    panel.wait("existing window announced", |x| x.has("wlr.title Early") && x.has("wlr.done"));
    server.alive();
}

/// A click on a panel button gives the panel the keyboard (on demand). The window stays the active one for the taskbar, as in
/// wlroots compositors: otherwise a click on its button "activates" it instead of minimizing it.
#[test]
fn a_window_stays_activated_while_a_panel_has_the_keyboard() {
    use common::small::{Anchor, KeyboardInteractivity, Layer};
    let server = common::spawn_server("twl-ftl-panel", (400, 300), false);
    let mut panel = common::Client::connect(&server, false);
    let _m = panel.wlr_tl.clone().unwrap();
    let mut o = common::LayerOpts::new(Layer::Top, Anchor::Top | Anchor::Left | Anchor::Right, (0, 30), 0xFF2040C0);
    o.exclusive = 30;
    o.kb = KeyboardInteractivity::OnDemand;
    let _bar = panel.layer_surface(o);
    let mut a = common::Client::connect(&server, false);
    let _wa = a.toplevel(100, 50, 0xFF101010);
    a.wait("focus", |x| x.has("kb.enter"));
    panel.wait("activated", |x| x.has("wlr.state [2]"));

    server.tx.send(twl_core::Input::PointerMotion { time: 1, x: 200.0, y: 10.0 }).unwrap();
    server.tx.send(twl_core::Input::PointerButton { time: 1, button: 0x110, pressed: true }).unwrap();
    server.tx.send(twl_core::Input::PointerButton { time: 2, button: 0x110, pressed: false }).unwrap();
    a.wait("the keyboard went to the panel", |x| x.has("kb.leave"));
    panel.pump();
    let states: Vec<_> = panel.app.log.iter().filter(|l| l.starts_with("wlr.state")).cloned().collect();
    assert_eq!(states.last().map(String::as_str), Some("wlr.state [2]"), "{states:?}");

    // minimized from the taskbar, it is no longer active
    handle(&panel).set_minimized();
    panel.pump();
    panel.wait("minimized and not activated", |x| x.has("wlr.state [1]"));
    server.alive();
}
