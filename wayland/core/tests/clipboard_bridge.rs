//! The Android clipboard bridge: a client's selection is exported as text, Android text becomes the selection.
mod common;
use std::time::{Duration, Instant};
use twl_core::Input;

fn wait_for(out: &std::sync::Arc<std::sync::Mutex<Vec<String>>>, what: &str, pred: impl Fn(&[String]) -> bool) {
    let end = Instant::now() + Duration::from_secs(2);
    while Instant::now() < end {
        if pred(&out.lock().unwrap()) {
            return;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    panic!("timeout waiting for {what}: exported {:?}", out.lock().unwrap());
}

fn focused(server: &common::Server) -> common::Client {
    let mut c = common::Client::connect(server, false);
    c.toplevel_filling(100, 50, 0xFF202020);
    c.wait("focused", |a| a.has("kb.enter"));
    c
}

#[test]
fn a_wayland_selection_is_exported_to_android() {
    let (server, out) = common::spawn_bridge_server("twl-cb-export", (200, 100));
    let mut a = focused(&server);
    a.set_clipboard("hello from wayland");
    wait_for(&out, "the export", |o| o == ["hello from wayland"]);
    server.alive();
}

#[test]
fn text_mime_variants_are_exported_and_others_are_not() {
    let (server, out) = common::spawn_bridge_server("twl-cb-mimes", (200, 100));
    let mut a = focused(&server);
    a.set_clipboard_mimes("utf8 charset", &["text/plain;charset=utf-8"]);
    wait_for(&out, "text/plain;charset=utf-8", |o| o.contains(&"utf8 charset".to_string()));
    a.set_clipboard_mimes("x11 style", &["UTF8_STRING"]);
    wait_for(&out, "UTF8_STRING", |o| o.contains(&"x11 style".to_string()));
    let n = out.lock().unwrap().len();
    a.set_clipboard_mimes("not text", &["image/png"]);
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(out.lock().unwrap().len(), n, "a selection without a text type must not reach Android");
    server.alive();
}

#[test]
fn oversize_and_non_text_selections_are_not_exported() {
    let (server, out) = common::spawn_bridge_server("twl-cb-big", (200, 100));
    let mut a = focused(&server);
    a.set_clipboard(&"x".repeat(twl_core::data::MAX_BRIDGE + 1));
    std::thread::sleep(Duration::from_millis(500));
    assert!(out.lock().unwrap().is_empty(), "more than 1 MiB is not bridged");
    server.alive();
}

#[test]
fn android_text_becomes_the_selection_and_cancels_a_client_source() {
    let (server, _out) = common::spawn_bridge_server("twl-cb-import", (200, 100));
    let mut a = focused(&server);
    a.set_clipboard("owned by a");
    a.app.log.clear();

    server.tx.send(Input::Clipboard("from android".into())).unwrap();
    a.wait("a is offered the android text", |x| x.has("data.selection true"));
    a.wait("and a's own source is cancelled", |x| x.has("data.cancelled"));
    for mime in ["text/plain;charset=utf-8", "text/plain"] {
        assert!(a.app.offered.iter().any(|m| m == mime), "offered {:?}", a.app.offered);
    }
    let offer = a.app.selection.clone().unwrap();
    assert_eq!(common::read_offer(&mut a, &offer, "text/plain;charset=utf-8"), "from android");
    assert_eq!(common::read_offer(&mut a, &offer, "text/plain"), "from android", "an offer can be read again");
    server.alive();
}

#[test]
fn the_same_android_text_twice_changes_nothing() {
    let (server, _out) = common::spawn_bridge_server("twl-cb-same", (200, 100));
    let mut a = focused(&server);
    server.tx.send(Input::Clipboard("once".into())).unwrap();
    a.wait("first", |x| x.count("data.selection true") == 1);
    server.tx.send(Input::Clipboard("once".into())).unwrap();
    a.wait_absent("a second selection event for identical text", 200, |x| x.count("data.selection true") > 1);
    server.alive();
}

#[test]
fn oversize_android_text_is_ignored() {
    let (server, _out) = common::spawn_bridge_server("twl-cb-big-in", (200, 100));
    let mut a = focused(&server);
    server.tx.send(Input::Clipboard("y".repeat(twl_core::data::MAX_BRIDGE + 1))).unwrap();
    a.wait_absent("a selection for an oversize text", 200, |x| x.has("data.selection true"));
    server.alive();
}

#[test]
fn a_client_selection_replaces_android_text_and_is_exported_again() {
    let (server, out) = common::spawn_bridge_server("twl-cb-replace", (200, 100));
    let mut a = focused(&server);
    server.tx.send(Input::Clipboard("from android".into())).unwrap();
    a.wait("android text offered", |x| x.has("data.selection true"));
    a.set_clipboard("then wayland");
    wait_for(&out, "the new export", |o| o == ["then wayland"]);
    assert!(!a.app.has("data.cancelled"), "the android text is not a client source: nothing to cancel");
    server.alive();
}

#[test]
fn a_new_client_that_gets_focus_is_offered_the_android_text() {
    let (server, _out) = common::spawn_bridge_server("twl-cb-focus", (200, 100));
    let _a = focused(&server);
    server.tx.send(Input::Clipboard("shared".into())).unwrap();
    let mut b = focused(&server); // b maps later and takes the focus
    b.wait("b is offered the text", |x| x.has("data.selection true"));
    let offer = b.app.selection.clone().unwrap();
    assert_eq!(common::read_offer(&mut b, &offer, "text/plain"), "shared");
    server.alive();
}

#[test]
fn html_and_png_selections_are_exported_together_with_the_text() {
    let (server, out) = common::spawn_bridge_data_server("twl-cb-rich-out", (200, 100));
    let mut a = focused(&server);
    a.set_clipboard_mimes("payload", &["text/plain;charset=utf-8", "text/html", "image/png", "application/x-private"]);
    let end = Instant::now() + Duration::from_secs(2);
    while out.lock().unwrap().is_empty() && Instant::now() < end {
        std::thread::sleep(Duration::from_millis(10));
    }
    let got = out.lock().unwrap().clone();
    assert_eq!(got.len(), 1, "one export for one selection");
    let mimes: Vec<&str> = got[0].iter().map(|(m, _)| m.as_str()).collect();
    assert_eq!(mimes, ["text/plain", "text/html", "image/png"], "private types are not bridged");
    assert!(got[0].iter().all(|(_, b)| b == b"payload"));
    server.alive();
}

#[test]
fn android_html_and_image_become_the_selection() {
    let (server, _out) = common::spawn_bridge_server("twl-cb-rich-in", (200, 100));
    let mut a = focused(&server);
    let png = vec![0x89, b'P', b'N', b'G', 0, 1, 2, 3];
    server.tx.send(Input::ClipboardData(vec![
        ("text/plain".into(), b"plain".to_vec()),
        ("text/html".into(), b"<b>bold</b>".to_vec()),
        ("image/png".into(), png.clone()),
    ])).unwrap();
    a.wait("offered", |x| x.has("data.selection true"));
    for m in ["text/plain;charset=utf-8", "text/plain", "text/html", "image/png"] {
        assert!(a.app.offered.iter().any(|x| x == m), "offered {:?}", a.app.offered);
    }
    let offer = a.app.selection.clone().unwrap();
    assert_eq!(common::read_offer(&mut a, &offer, "text/html"), "<b>bold</b>");
    assert_eq!(common::read_offer_bytes(&mut a, &offer, "image/png"), png);
    // an image over the 32 MiB limit is ignored
    server.tx.send(Input::ClipboardData(vec![("image/png".into(), vec![0u8; twl_core::data::MAX_IMAGE + 1])])).unwrap();
    a.wait_absent("a selection for an oversize image", 300, |x| x.count("data.selection true") > 1);
    server.alive();
}
