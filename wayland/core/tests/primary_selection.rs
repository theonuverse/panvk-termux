//! zwp_primary_selection_device_manager_v1: the select-to-copy selection follows the keyboard focus like the clipboard.
mod common;

fn mapped(server: &common::Server, color: u32) -> (common::Client, common::Window) {
    let mut c = common::Client::connect(server, false);
    let w = c.toplevel_filling(100, 50, color);
    c.wait("focus", |x| x.has("kb.enter"));
    (c, w)
}

#[test]
fn a_selection_made_earlier_reaches_the_client_that_gets_the_focus_and_can_be_read() {
    let server = common::spawn_server("twl-prim", (200, 100), false);
    let (mut a, _wa) = mapped(&server, 0xFF202020);
    a.set_primary("selected in a");
    let (mut b, _wb) = mapped(&server, 0xFF303030); // b maps and takes the focus
    b.wait("the offer", |x| x.has("primary.selection true"));
    assert_eq!(b.app.primary_offered, ["text/plain"]);
    assert_eq!(b.read_primary(&mut a), "selected in a");
    server.alive();
}

#[test]
fn a_new_owner_cancels_the_old_source_and_unfocused_clients_hear_nothing() {
    let server = common::spawn_server("twl-prim-replace", (200, 100), false);
    let (mut a, _wa) = mapped(&server, 0xFF202020);
    a.set_primary("first");
    let (mut b, _wb) = mapped(&server, 0xFF303030);
    b.wait("offer", |x| x.has("primary.selection true"));
    let before = a.count("primary.selection");
    b.set_primary("second");
    a.wait("the old source is cancelled", |x| x.has("primary.cancelled"));
    a.wait_absent("a (no focus) hears about the new selection", 100, |x| x.count("primary.selection") > before);
    server.alive();
}

#[test]
fn the_selection_disappears_when_its_owner_disconnects() {
    let server = common::spawn_server("twl-prim-gone", (200, 100), false);
    let (mut a, _wa) = mapped(&server, 0xFF202020);
    a.set_primary("bye");
    let (mut b, _wb) = mapped(&server, 0xFF303030);
    b.wait("offer", |x| x.has("primary.selection true"));
    a.disconnect();
    b.wait("cleared", |x| x.has("primary.selection false"));
    server.alive();
}

#[test]
fn a_device_created_by_the_focused_client_learns_the_selection() {
    let server = common::spawn_server("twl-prim-late", (200, 100), false);
    let (mut a, _wa) = mapped(&server, 0xFF202020);
    a.set_primary("early");
    // a second device of the same (focused) client
    let dev2 = a.primary_mgr.clone().unwrap().get_device(&a.seat, &a.qh(), ());
    let n = a.count("primary.selection true");
    a.pump();
    a.wait("the new device is told", |x| x.count("primary.selection true") > n);
    dev2.destroy();
    server.alive();
}
