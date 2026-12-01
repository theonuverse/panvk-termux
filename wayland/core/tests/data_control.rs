//! zwlr_data_control_v1 and ext_data_control_v1: a clipboard manager sees the selection without focus and can set it.
mod common;
use std::io::Read;
use std::os::fd::{AsFd, FromRawFd, OwnedFd};

fn pipe() -> (OwnedFd, OwnedFd) {
    let mut fds = [0i32; 2];
    assert_eq!(unsafe { libc::pipe(fds.as_mut_ptr()) }, 0);
    unsafe { (OwnedFd::from_raw_fd(fds[0]), OwnedFd::from_raw_fd(fds[1])) }
}

#[test]
fn wlr_manager_sees_a_clients_selection_and_reads_it() {
    let server = common::spawn_server("twl-dc-wlr", (200, 100), false);
    let mut mgr = common::Client::connect(&server, false); // never gets focus
    let _dev = mgr.wlr_dc.clone().expect("wlr data control").get_data_device(&mgr.seat, &mgr.qh(), ());
    mgr.wait("empty selection at bind", |a| a.has("wlr.selection false"));

    let mut a = common::Client::connect(&server, false);
    a.toplevel_filling(100, 50, 0xFF101010);
    a.wait("focus", |x| x.has("kb.enter"));
    a.set_clipboard_mimes("from a", &["text/plain;charset=utf-8", "text/html"]);
    mgr.wait("selection seen without focus", |x| x.has("wlr.selection true"));
    assert_eq!(mgr.app.control_mimes, ["text/plain;charset=utf-8", "text/html"]);

    // reading goes through the source
    let offer = mgr.app.control_offer.take().unwrap().downcast::<wayland_protocols_wlr::data_control::v1::client::zwlr_data_control_offer_v1::ZwlrDataControlOfferV1>().unwrap();
    let (r, w) = pipe();
    offer.receive("text/plain;charset=utf-8".into(), w.as_fd());
    drop(w);
    mgr.pump();
    a.pump();
    let mut out = String::new();
    std::fs::File::from(r).read_to_string(&mut out).unwrap();
    assert_eq!(out, "from a");
    server.alive();
}

#[test]
fn wlr_manager_sets_the_selection_for_the_focused_client() {
    let server = common::spawn_server("twl-dc-set", (200, 100), false);
    let mut a = common::Client::connect(&server, false);
    a.toplevel_filling(100, 50, 0xFF101010);
    a.wait("focus", |x| x.has("kb.enter"));
    let mut mgr = common::Client::connect(&server, false);
    let dev = mgr.wlr_dc.clone().unwrap().get_data_device(&mgr.seat, &mgr.qh(), ());
    mgr.pump();
    mgr.app.clip_payload = "managed".into();
    let src = mgr.wlr_dc.clone().unwrap().create_data_source(&mgr.qh(), ());
    src.offer("text/plain".into());
    dev.set_selection(Some(&src));
    mgr.pump();
    a.wait("selection arrives", |x| x.has("data.selection true"));
    assert_eq!(a.read_clipboard(&mut mgr), "managed");
    // a normal client takes over: the manager's source is cancelled and the manager is told
    a.set_clipboard("again");
    mgr.wait("source cancelled", |x| x.has("wlr.cancelled"));
    mgr.wait("manager sees the new selection", |x| x.count("wlr.selection true") >= 2);
    server.alive();
}

#[test]
fn ext_manager_works_the_same() {
    let server = common::spawn_server("twl-dc-ext", (200, 100), false);
    let mut mgr = common::Client::connect(&server, false);
    let _dev = mgr.ext_dc.clone().expect("ext data control").get_data_device(&mgr.seat, &mgr.qh(), ());
    let mut a = common::Client::connect(&server, false);
    a.toplevel_filling(100, 50, 0xFF101010);
    a.wait("focus", |x| x.has("kb.enter"));
    a.set_clipboard("ext text");
    mgr.wait("selection", |x| x.has("ext.selection true"));
    assert_eq!(mgr.app.control_mimes, ["text/plain"]);
    server.alive();
}
