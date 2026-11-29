//! Several clients at once: the clipboard follows keyboard focus, input goes only to the focused client, and
//! everything recovers when a client disappears.
mod common;
use std::io::Read;
use std::os::fd::{AsFd, FromRawFd, OwnedFd};
use twl_core::Input;

const GREY: u32 = 0xFF303030;

fn mapped(server: &common::Server, color: u32) -> (common::Client, common::Window) {
    let mut c = common::Client::connect(server, false);
    let w = c.toplevel(100, 50, color);
    c.wait("mapped and focused", |a| a.has("kb.enter"));
    (c, w)
}

fn close(c: &mut common::Client, w: &common::Window) {
    w.toplevel.as_ref().unwrap().destroy();
    w.xdg.destroy();
    w.surface.destroy();
    c.pump();
}

fn read_offer(c: &mut common::Client, offer: &wayland_client::protocol::wl_data_offer::WlDataOffer) -> String {
    let mut fds = [0i32; 2];
    assert_eq!(unsafe { libc::pipe(fds.as_mut_ptr()) }, 0);
    let (r, w) = unsafe { (OwnedFd::from_raw_fd(fds[0]), OwnedFd::from_raw_fd(fds[1])) };
    offer.receive("text/plain".into(), w.as_fd());
    drop(w);
    c.pump();
    let mut out = String::new();
    std::fs::File::from(r).read_to_string(&mut out).unwrap();
    out
}

#[test]
fn the_selection_survives_a_focus_round_trip() {
    let server = common::spawn_server("twl-mc-roundtrip", (200, 100), false);
    let (mut a, _wa) = mapped(&server, GREY);
    a.set_clipboard("from a");
    let (mut b, wb) = mapped(&server, 0xFF404040);
    b.wait("b is offered the selection", |x| x.has("data.selection true"));
    assert_eq!(b.read_clipboard(&mut a), "from a");

    close(&mut b, &wb);
    a.wait("a is focused again", |x| x.count("kb.enter") == 2);
    a.wait("and offered its own selection again", |x| x.count("data.selection true") >= 1);
    assert!(!a.app.has("data.cancelled"), "a's source must never be cancelled by a focus change");
    server.alive();
}

#[test]
fn when_the_owner_disconnects_the_selection_is_cleared_and_reads_hit_eof() {
    let server = common::spawn_server("twl-mc-owner-dies", (200, 100), false);
    let (mut a, _wa) = mapped(&server, GREY);
    a.set_clipboard("from a");
    let (mut b, _wb) = mapped(&server, 0xFF404040);
    b.wait("selection", |x| x.has("data.selection true"));
    let stale_offer = b.app.selection.clone().expect("an offer");

    a.disconnect();
    b.wait("the selection is cleared", |x| x.has("data.selection false"));
    assert_eq!(read_offer(&mut b, &stale_offer), "", "a read from a dead source ends at once with no data");
    server.alive();
}

#[test]
fn set_selection_none_clears_and_cancels_the_old_source() {
    let server = common::spawn_server("twl-mc-clear", (200, 100), false);
    let (mut a, _wa) = mapped(&server, GREY);
    a.set_clipboard("from a");
    let (mut b, _wb) = mapped(&server, 0xFF404040);
    b.wait("offer", |x| x.has("data.selection true"));
    b.set_clipboard("from b");
    a.wait("a's source is cancelled", |x| x.has("data.cancelled"));
    b.clear_clipboard();
    b.wait("cleared", |x| x.has("data.selection false"));
    server.alive();
}

#[test]
fn setting_the_same_source_twice_does_not_cancel_it() {
    let server = common::spawn_server("twl-mc-same", (200, 100), false);
    let (mut a, _wa) = mapped(&server, GREY);
    a.set_clipboard_twice("same");
    a.wait_absent("cancel of a source that is still the selection", 150, |x| x.has("data.cancelled"));
    server.alive();
}

#[test]
fn focus_handoff_orders_leave_before_enter_with_increasing_serials_and_carries_modifiers() {
    let server = common::spawn_server("twl-mc-handoff", (200, 100), false);
    let (mut a, _wa) = mapped(&server, GREY);
    server.tx.send(Input::Key { time: 1, key: 42, pressed: true }).unwrap(); // left shift held
    a.wait("shift reaches a", |x| x.has("kb.mods 1 0"));

    let (mut b, _wb) = mapped(&server, 0xFF404040);
    a.wait("a lost the focus", |x| x.has("kb.leave"));
    // b learns the modifiers it was not around for, right after its enter
    common::assert_order(&b.app.log, &["kb.enter", "kb.mods 1 0"]);
    let leave = a.app.serials.iter().find(|(k, _)| *k == "leave").unwrap().1;
    let enter = b.app.serials.iter().find(|(k, _)| *k == "enter").unwrap().1;
    assert!(enter > leave, "serials must grow: leave {leave}, enter {enter}");
    server.alive();
}

#[test]
fn input_goes_only_to_the_focused_client() {
    let server = common::spawn_server("twl-mc-isolation", (200, 100), false);
    let (mut a, _wa) = mapped(&server, GREY);
    let (mut b, _wb) = mapped(&server, 0xFF404040); // b is on top and focused
    a.wait("a lost focus", |x| x.has("kb.leave"));
    server.tx.send(Input::Key { time: 1, key: 30, pressed: true }).unwrap();
    server.tx.send(Input::PointerMotion { time: 2, x: 70.0, y: 35.0 }).unwrap();
    b.wait("b gets the key and the pointer", |x| x.has("kb.key 30 down") && x.has("ptr.enter 20 10"));
    a.wait_absent("a key for the other client", 150, |x| x.has("kb.key 30"));
    a.wait_absent("pointer events for the other client", 50, |x| x.has("ptr.enter") || x.has("ptr.motion"));
    server.alive();
}

#[test]
fn when_the_focused_client_dies_the_next_toplevel_gets_the_focus() {
    let server = common::spawn_server("twl-mc-fallback", (200, 100), false);
    let (mut a, _wa) = mapped(&server, GREY);
    let (b, _wb) = mapped(&server, 0xFF404040);
    a.wait("a lost focus", |x| x.has("kb.leave"));
    b.disconnect();
    a.wait("a is focused again", |x| x.count("kb.enter") == 2);
    server.tx.send(Input::Key { time: 1, key: 30, pressed: true }).unwrap();
    a.wait("and receives keys", |x| x.has("kb.key 30 down"));
    server.alive();
}

#[test]
fn a_pointer_lock_does_not_outlive_its_client() {
    use wayland_protocols::wp::pointer_constraints::zv1::client::zwp_pointer_constraints_v1::Lifetime;
    let server = common::spawn_server("twl-mc-lock-dies", (200, 100), false);
    let (mut a, _wa) = mapped(&server, GREY);
    let (mut b, wb) = mapped(&server, 0xFF404040);
    server.tx.send(Input::PointerMotion { time: 1, x: 70.0, y: 35.0 }).unwrap();
    b.wait("pointer on b", |x| x.has("ptr.enter"));
    let pointer = b.app.pointer.clone().unwrap();
    let _lock = b.constraints.clone().unwrap().lock_pointer(&wb.surface, &pointer, None, Lifetime::Persistent, &b.qh(), ());
    b.wait("locked", |x| x.has("lock.locked"));
    b.disconnect();

    a.wait("a is on top and focused", |x| x.count("kb.enter") == 2);
    // a stale lock would swallow this motion
    server.tx.send(Input::PointerMotion { time: 2, x: 72.0, y: 36.0 }).unwrap();
    a.wait("a's pointer moves", |x| x.has("ptr.enter 22 11"));
    server.alive();
}

#[test]
fn touch_goes_to_wl_touch_of_the_top_client_or_is_emulated_for_one_without() {
    let server = common::spawn_server("twl-mc-touch", (200, 100), false);
    let mut a = common::Client::connect(&server, true); // has wl_touch
    a.toplevel(100, 50, GREY);
    a.wait("a mapped", |x| x.has("kb.enter"));
    let mut b = common::Client::connect(&server, false); // pointer only, on top
    b.toplevel(100, 50, 0xFF404040);
    b.wait("b mapped", |x| x.has("kb.enter"));

    server.tx.send(Input::TouchDown { time: 1, id: 1, x: 90.0, y: 55.0 }).unwrap();
    server.tx.send(Input::TouchUp { time: 2, id: 1 }).unwrap();
    b.wait("b: emulated pointer button", |x| x.has("ptr.button 272 down") && x.has("ptr.button 272 up"));
    a.wait_absent("touch events for the client below", 100, |x| x.has("touch."));

    b.disconnect();
    a.wait("a on top again", |x| x.count("kb.enter") == 2);
    server.tx.send(Input::TouchDown { time: 3, id: 2, x: 90.0, y: 55.0 }).unwrap();
    a.wait("a gets real touch events", |x| x.has("touch.down 2 40 30"));
    server.alive();
}
