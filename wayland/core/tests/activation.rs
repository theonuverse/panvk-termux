//! xdg_activation_v1: single-use tokens bring a window to the front and give it the keyboard focus.
mod common;

fn token(c: &mut common::Client) -> String {
    let n = c.count("token ");
    let t = c.activation.clone().expect("activation").get_activation_token(&c.qh(), ());
    t.commit();
    c.wait("token", |a| a.count("token ") > n);
    c.app.log.iter().rev().find_map(|l| l.strip_prefix("token ")).unwrap().to_string()
}

#[test]
fn a_token_raises_the_window_and_is_single_use() {
    let server = common::spawn_server("twl-act", (200, 100), false);
    let mut a = common::Client::connect(&server, false);
    let wa = a.toplevel_filling(100, 50, 0xFF202020);
    a.wait("a focused", |x| x.has("kb.enter"));
    let mut b = common::Client::connect(&server, false);
    let _wb = b.toplevel_filling(100, 50, 0xFF303030);
    b.wait("b focused", |x| x.has("kb.enter"));
    a.wait("a lost the focus", |x| x.has("kb.leave"));

    // b hands a token to a, a activates itself with it
    let t = token(&mut b);
    assert_eq!(t.len(), 32, "128 bit token");
    a.activation.clone().unwrap().activate(t.clone(), &wa.surface);
    a.wait("a gets the keyboard focus back", |x| x.count("kb.enter") == 2);
    b.wait("b lost it", |x| x.has("kb.leave"));

    // the token is spent: a second activation does nothing
    b.activation.clone().unwrap().activate(t, &_wb.surface);
    b.wait_absent("a reused token raised the window", 150, |x| x.count("kb.enter") > 1);
    server.alive();
}

#[test]
fn unknown_tokens_and_unmapped_surfaces_are_ignored() {
    let server = common::spawn_server("twl-act-bad", (200, 100), false);
    let mut a = common::Client::connect(&server, false);
    let wa = a.toplevel_filling(100, 50, 0xFF202020);
    let mut b = common::Client::connect(&server, false);
    let wb = b.toplevel_filling(100, 50, 0xFF303030);
    b.wait("b focused", |x| x.has("kb.enter"));
    a.activation.clone().unwrap().activate("not-a-token".into(), &wa.surface);
    a.pump();
    let t = token(&mut a);
    let bare = a.bare_toplevel_filling(); // not mapped yet
    a.activation.clone().unwrap().activate(t, &bare.surface);
    a.pump();
    b.wait_absent("b lost the focus", 150, |x| x.has("kb.leave"));
    let _ = wb;
    server.alive();
}

#[test]
fn committing_a_token_twice_is_an_error() {
    let server = common::spawn_server("twl-act-twice", (200, 100), false);
    let mut a = common::Client::connect(&server, false);
    let t = a.activation.clone().unwrap().get_activation_token(&a.qh(), ());
    t.commit();
    t.commit();
    assert!(a.queue.roundtrip(&mut a.app).is_err(), "already_used");
    server.alive();
}
