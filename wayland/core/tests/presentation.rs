//! wp_presentation: clock id, presented feedback for every drawn commit (with or without a new buffer), discarded
//! for content a new buffer replaces before it is shown.
mod common;

#[test]
fn feedback_is_presented_for_every_drawn_commit() {
    let server = common::spawn_server("twl-pres", (200, 100), false);
    let mut c = common::Client::connect(&server, false);
    c.wait("clock", |a| a.has("pres.clock 1")); // CLOCK_MONOTONIC
    let win = c.toplevel_filling(100, 50, 0xFF181818);
    let pres = c.presentation.clone().expect("wp_presentation");

    // new content: presented, with a timestamp
    pres.feedback(&win.surface, &c.qh(), ());
    c.attach(&win.surface, 100, 50, 0xFF282828);
    c.wait("presented", |a| a.has("pres.presented true"));

    // a commit without a new buffer is still a content update (presentation-time: one feedback per wl_surface.commit,
    // discarded only when superseded or destroyed). KWin's nested output commits its subsurfaces this way, and takes
    // the time its clients' frame callbacks carry from these timestamps: discarding them froze that clock.
    c.app.log.clear();
    pres.feedback(&win.surface, &c.qh(), ());
    win.surface.commit();
    c.wait("presented without a new buffer", |a| a.has("pres.presented true"));
    assert!(!c.app.has("pres.discarded"));
    server.alive();
}
