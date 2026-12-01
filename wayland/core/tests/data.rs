//! Clipboard through wl_data_device: the selection follows keyboard focus, `receive` is forwarded to the source,
//! a new selection cancels the old source.
mod common;

#[test]
fn selection_is_offered_to_the_focused_client_and_data_is_forwarded() {
    let server = common::spawn_server("twl-data", (200, 100), false);
    let mut a = common::Client::connect(&server, false);
    a.toplevel_filling(100, 50, 0xFF101010);
    a.wait("a focus", |x| x.has("kb.enter"));
    a.set_clipboard("hello from a");

    // b's window opens later and takes the focus: it is offered the selection with the source's mime types
    let mut b = common::Client::connect(&server, false);
    b.toplevel_filling(100, 50, 0xFF202020);
    b.wait("selection offer", |x| x.has("data.selection true"));
    assert_eq!(b.app.offered, ["text/plain"]);
    assert_eq!(b.read_clipboard(&mut a), "hello from a");

    // b takes over the clipboard: a's source is cancelled
    b.set_clipboard("from b");
    a.wait("cancelled", |x| x.has("data.cancelled"));
    server.alive();
}
