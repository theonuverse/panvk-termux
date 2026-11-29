//! zxdg_output_manager_v1: logical position and size follow the output size and scale; events per version.
mod common;
use twl_core::Input;

#[test]
fn logical_geometry_is_sent_at_creation_and_follows_the_output() {
    let server = common::spawn_server("twl-xo", (200, 100), false);
    let mut c = common::Client::connect(&server, false);
    let _xo = c.xdg_output_mgr.clone().expect("xdg_output manager").get_xdg_output(&c.output, &c.qh(), ());
    c.wait("done", |a| a.has("output.done") && a.has("xo.size 200 100"));
    common::assert_order(&c.app.log, &["xo.pos 0 0", "xo.size 200 100", "xo.name TWL-1", "xo.description"]);
    assert_eq!(c.count("xo.done"), 0, "version 3: wl_output.done ends the update");

    // the output is 400x200 pixels at scale 2.0: logical 200x100 again; at 1.5: 266x133
    server.tx.send(Input::Window { ptr: 0, width: 300, height: 150, scale: 180 }).unwrap();
    c.wait("new logical size", |a| a.has("xo.size 200 100") && a.count("xo.size") >= 2);
    server.tx.send(Input::Window { ptr: 0, width: 400, height: 200, scale: 180 }).unwrap();
    c.wait("fractional", |a| a.has("xo.size 266 133"));
    server.alive();
}

#[test]
fn version_one_and_two_get_their_own_done() {
    use wayland_client::globals::registry_queue_init;
    for v in [1u32, 2] {
        let name: &'static str = if v == 1 { "twl-xo-v1" } else { "twl-xo-v2" };
        let server = common::spawn_server(name, (200, 100), false);
        let stream = std::os::unix::net::UnixStream::connect(&server.socket).unwrap();
        let conn = wayland_client::Connection::from_socket(stream).unwrap();
        let (globals, mut queue) = registry_queue_init::<common::App>(&conn).unwrap();
        let qh = queue.handle();
        let mut app = common::App::default();
        let out: wayland_client::protocol::wl_output::WlOutput = globals.bind(&qh, 2..=4, ()).unwrap();
        let mgr: common::small::ZxdgOutputManagerV1 = globals.bind(&qh, v..=v, ()).unwrap();
        let _xo = mgr.get_xdg_output(&out, &qh, ());
        queue.roundtrip(&mut app).unwrap();
        queue.roundtrip(&mut app).unwrap();
        assert_eq!(app.count("xo.done"), 1, "v{v}: its own done event");
        assert_eq!(app.count("xo.name"), usize::from(v >= 2), "v{v}: name only from version 2");
        server.alive();
    }
}

#[test]
fn the_refresh_rate_reaches_wl_output_and_presentation_feedback() {
    let server = common::spawn_server("twl-refresh", (200, 100), false);
    let mut c = common::Client::connect(&server, false);
    assert!(c.app.log.iter().any(|l| l == "output.mode 200 100 60000"), "60 Hz until Android says otherwise");
    server.tx.send(Input::Refresh(120_000)).unwrap();
    c.wait("a new mode event", |a| a.log.iter().any(|l| l == "output.mode 200 100 120000"));
    // an unknown / absurd rate is clamped, not trusted
    server.tx.send(Input::Refresh(5)).unwrap();
    c.wait("clamped", |a| a.log.iter().any(|l| l == "output.mode 200 100 10000"));
    server.alive();
}
