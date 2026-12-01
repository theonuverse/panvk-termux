//! xdg_popup: nesting, grab dismissal order, reposition, slide constraints at all edges, geometry offsets, lifetime.
mod common;
use common::PopupOpts;
use twl_core::Input;
use wayland_protocols::xdg::shell::client::xdg_positioner::{Anchor, Gravity};

const BTN_LEFT: u32 = 0x110;

fn popup_rects(c: &common::Client) -> Vec<String> {
    c.app.log.iter().filter(|l| l.starts_with("popup.configure")).map(|l| l.split(' ').skip(2).collect::<Vec<_>>().join(" ")).collect()
}

fn motion(server: &common::Server, x: f64, y: f64) {
    server.tx.send(Input::PointerMotion { time: 1, x, y }).unwrap();
}

#[test]
fn popup_of_a_popup_is_placed_relative_to_its_parent_popup() {
    let server = common::spawn_server("twl-pop-nested", (200, 100), false);
    let mut c = common::Client::connect(&server, false);
    let top = c.toplevel_filling(150, 80, 0xFF101010); // origin (25, 10)
    c.wait("mapped", |a| a.has("kb.enter"));
    let p1 = c.popup_with(&top.xdg, PopupOpts { size: (40, 30), ..Default::default() }, 0xFF202020); // (30,30) -> abs (55,40)
    let p2 = c.popup_with(&p1.xdg, PopupOpts { size: (20, 20), anchor_rect: (0, 0, 10, 10), ..Default::default() }, 0xFF303030);
    assert_eq!(popup_rects(&c), ["30 30 40 30", "10 10 20 20"], "second popup is relative to the first");
    // abs (65, 50) is the second popup's origin; (70, 55) is its local (5, 5)
    motion(&server, 70.0, 55.0);
    c.wait("pointer on the nested popup", |a| a.has("ptr.enter 5 5"));
    let _ = (p1, p2);
    server.alive();
}

#[test]
fn nested_grabs_are_dismissed_topmost_first_by_an_outside_click() {
    let server = common::spawn_server("twl-pop-grab", (200, 100), false);
    let mut c = common::Client::connect(&server, false);
    let top = c.toplevel_filling(150, 80, 0xFF101010);
    c.wait("mapped", |a| a.has("kb.enter"));
    let p1 = c.popup_with(&top.xdg, PopupOpts { size: (40, 30), ..Default::default() }, 0xFF202020);
    let p2 = c.popup_with(&p1.xdg, PopupOpts { size: (20, 20), anchor_rect: (0, 0, 10, 10), ..Default::default() }, 0xFF303030);
    let (id1, id2) = (wayland_client::Proxy::id(p1.popup.as_ref().unwrap()).protocol_id(), wayland_client::Proxy::id(p2.popup.as_ref().unwrap()).protocol_id());

    // a click inside the lower popup keeps both alive
    motion(&server, 60.0, 46.0);
    c.wait("on p1", |a| a.has("ptr.enter"));
    server.tx.send(Input::PointerButton { time: 2, button: BTN_LEFT, pressed: true }).unwrap();
    c.wait_absent("dismissal by a click inside the popup chain", 100, |a| a.has("popup.done"));

    // outside both: topmost first
    motion(&server, 170.0, 85.0); // on the toplevel, outside the popups
    server.tx.send(Input::PointerButton { time: 3, button: BTN_LEFT, pressed: true }).unwrap();
    c.wait("both dismissed", |a| a.count("popup.done") == 2);
    common::assert_order(&c.app.log, &[&format!("popup.done {id2}"), &format!("popup.done {id1}")]);
    server.alive();
}

#[test]
fn a_popup_without_grab_survives_an_outside_click() {
    let server = common::spawn_server("twl-pop-nograb", (200, 100), false);
    let mut c = common::Client::connect(&server, false);
    let top = c.toplevel_filling(150, 80, 0xFF101010);
    c.wait("mapped", |a| a.has("kb.enter"));
    let _p = c.popup_with(&top.xdg, PopupOpts { grab: false, ..Default::default() }, 0xFF202020);
    motion(&server, 170.0, 85.0);
    server.tx.send(Input::PointerButton { time: 2, button: BTN_LEFT, pressed: true }).unwrap();
    c.wait_absent("popup_done for a popup that never grabbed", 150, |a| a.has("popup.done"));
    server.alive();
}

#[test]
fn reposition_answers_with_repositioned_and_a_new_configure() {
    let server = common::spawn_server("twl-pop-repos", (200, 100), false);
    let mut c = common::Client::connect(&server, false);
    let top = c.toplevel_filling(150, 80, 0xFF101010);
    let p = c.popup_with(&top.xdg, PopupOpts::default(), 0xFF202020);
    let pos = c.positioner(PopupOpts { anchor_rect: (50, 20, 10, 10), ..Default::default() });
    p.popup.as_ref().unwrap().reposition(&pos, 7);
    c.wait("repositioned", |a| a.has("popup.repositioned 7"));
    assert!(popup_rects(&c).contains(&"60 30 30 30".to_string()), "new rect from the new anchor: {:?}", popup_rects(&c));
    common::assert_order(&c.app.log, &["popup.repositioned 7", "popup.configure"]);
    server.alive();
}

#[test]
fn slide_constraints_keep_a_popup_inside_at_all_four_edges() {
    let server = common::spawn_server("twl-pop-slide", (200, 100), false);
    let mut c = common::Client::connect(&server, false);
    let top = c.toplevel_filling(200, 100, 0xFF101010); // fills the output: origin (0, 0)
    c.wait("mapped", |a| a.has("kb.enter"));
    let slide = 1 | 2; // slide_x | slide_y
    for (anchor_rect, gravity, want) in [
        ((0, 40, 1, 1), Gravity::Left, "0 25 40 30"),     // would start at x = -40
        ((199, 40, 1, 1), Gravity::Right, "160 25 40 30"), // would end at x = 240
        ((80, 0, 1, 1), Gravity::Top, "60 0 40 30"),       // would start at y = -30
        ((80, 99, 1, 1), Gravity::Bottom, "60 70 40 30"),  // would end at y = 129
    ] {
        let before = popup_rects(&c).len();
        let _p = c.popup_with(&top.xdg, PopupOpts { size: (40, 30), anchor_rect, anchor: Anchor::None, gravity, adjust: slide, grab: false }, 0xFF202020);
        assert_eq!(popup_rects(&c)[before], want, "{gravity:?}");
    }
    server.alive();
}

#[test]
fn popups_follow_the_parents_window_geometry() {
    let server = common::spawn_server("twl-pop-geo", (200, 100), false);
    let mut c = common::Client::connect(&server, false);
    let top = c.toplevel_filling(100, 50, 0xFF101010);
    c.wait("mapped", |a| a.has("kb.enter"));
    top.xdg.set_window_geometry(10, 5, 80, 40); // an 80x40 window whose geometry origin is where the window was placed: (50, 25)
    top.surface.commit();
    c.pump();
    let _p = c.popup_with(&top.xdg, PopupOpts { size: (20, 20), anchor_rect: (0, 0, 10, 10), grab: false, ..Default::default() }, 0xFF202020);
    // popup geometry origin = geometry origin (50, 25) + rect (10, 10) = (60, 35); local (5, 5) is at (65, 40)
    motion(&server, 65.0, 40.0);
    c.wait("pointer in the popup", |a| a.has("ptr.enter 5 5"));
    server.alive();
}

#[test]
fn popups_end_with_their_toplevel_and_closing_one_does_not_reconfigure_it() {
    let server = common::spawn_server("twl-pop-life", (200, 100), false);
    let mut c = common::Client::connect(&server, false);
    let top = c.toplevel_filling(150, 80, 0xFF101010);
    c.wait("mapped", |a| a.has("kb.enter"));
    let configures = c.count("tl.configure");

    // destroying a popup is silent for the toplevel
    let p = c.popup_with(&top.xdg, PopupOpts { grab: false, ..Default::default() }, 0xFF202020);
    p.popup.as_ref().unwrap().destroy();
    p.xdg.destroy();
    p.surface.destroy();
    c.pump();
    assert_eq!(c.count("tl.configure"), configures, "a closed popup must not reconfigure the toplevel");

    // unmapping the toplevel while a popup exists: the popup is dismissed
    let _p2 = c.popup_with(&top.xdg, PopupOpts { grab: false, ..Default::default() }, 0xFF202020);
    top.surface.attach(None, 0, 0);
    top.surface.commit();
    c.wait("popup_done when the parent unmaps", |a| a.has("popup.done"));
    server.alive();
}

/// xdg-shell: a grabbed popup is dismissed by input outside it, and fingers are input too (a tap outside a menu closes it).
#[test]
fn a_touch_outside_a_grabbed_popup_dismisses_it_and_a_touch_inside_does_not() {
    let server = common::spawn_server("twl-pop-touch", (200, 100), false);
    let mut c = common::Client::connect(&server, true);
    let top = c.toplevel_filling(150, 80, 0xFF101010); // origin (25, 10)
    c.wait("mapped", |a| a.has("kb.enter"));
    let _p = c.popup_with(&top.xdg, PopupOpts { size: (40, 30), ..Default::default() }, 0xFF202020); // abs (55, 40) .. (95, 70)
    // inside the popup: it stays
    server.tx.send(Input::TouchDown { time: 1, id: 1, x: 60.0, y: 45.0 }).unwrap();
    server.tx.send(Input::TouchUp { time: 2, id: 1 }).unwrap();
    c.pump();
    assert!(!c.app.has("popup.done"), "a tap inside the menu keeps it open: {:?}", c.app.log);
    // outside: it is dismissed
    server.tx.send(Input::TouchDown { time: 3, id: 2, x: 120.0, y: 30.0 }).unwrap(); // on the toplevel, outside the popup
    server.tx.send(Input::TouchUp { time: 4, id: 2 }).unwrap();
    c.wait("popup_done", |a| a.has("popup.done"));
    server.alive();
}
