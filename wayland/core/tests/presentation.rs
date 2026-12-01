//! wp_presentation: clock id, presented feedback for drawn content, discarded for commits without new content.
mod common;

#[test]
fn feedback_is_presented_or_discarded() {
    let server = common::spawn_server("twl-pres", (200, 100), false);
    let mut c = common::Client::connect(&server, false);
    c.wait("clock", |a| a.has("pres.clock 1")); // CLOCK_MONOTONIC
    let win = c.toplevel_filling(100, 50, 0xFF181818);
    let pres = c.presentation.clone().expect("wp_presentation");

    // new content: presented, with a timestamp
    pres.feedback(&win.surface, &c.qh(), ());
    c.attach(&win.surface, 100, 50, 0xFF282828);
    c.wait("presented", |a| a.has("pres.presented true"));

    // a commit without a new buffer has no content to present
    c.app.log.clear();
    pres.feedback(&win.surface, &c.qh(), ());
    win.surface.commit();
    c.wait("discarded", |a| a.has("pres.discarded"));
    assert!(!c.app.has("pres.presented"));
    server.alive();
}
