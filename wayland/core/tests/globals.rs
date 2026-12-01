//! A real client must see every implemented global.
mod common;
use wayland_client::{globals::registry_queue_init, Connection};

#[test]
fn advertises_globals() {
    let server = common::spawn_server("twl-globals", (1280, 720), false);
    struct App;
    impl wayland_client::Dispatch<wayland_client::protocol::wl_registry::WlRegistry, wayland_client::globals::GlobalListContents> for App {
        fn event(_: &mut Self, _: &wayland_client::protocol::wl_registry::WlRegistry, _: wayland_client::protocol::wl_registry::Event,
                 _: &wayland_client::globals::GlobalListContents, _: &Connection, _: &wayland_client::QueueHandle<Self>) {}
    }
    let conn = Connection::from_socket(std::os::unix::net::UnixStream::connect(&server.socket).unwrap()).unwrap();
    let (globals, _q) = registry_queue_init::<App>(&conn).unwrap();
    let names: Vec<String> = globals.contents().clone_list().into_iter().map(|g| g.interface).collect();
    for want in ["wl_compositor", "wl_shm", "wl_output", "wl_seat", "xdg_wm_base", "zxdg_decoration_manager_v1", "wp_tearing_control_manager_v1", "zwlr_virtual_pointer_manager_v1", "zwp_virtual_keyboard_manager_v1", "zwp_pointer_gestures_v1"] {
        assert!(names.iter().any(|n| n == want), "missing {want}: {names:?}");
    }
    server.alive();
}

/// A client that binds wl_output at version 2 must never receive the version-4 `name`/`description` events
/// (libwayland clients abort on events their listener table does not know).
#[test]
fn old_wl_output_version_gets_only_its_events() {
    use wayland_client::protocol::{wl_output::{self, WlOutput}, wl_registry::WlRegistry};
    use wayland_client::{Dispatch, QueueHandle};
    struct Log(Vec<&'static str>);
    impl Dispatch<WlRegistry, wayland_client::globals::GlobalListContents> for Log {
        fn event(_: &mut Self, _: &WlRegistry, _: wayland_client::protocol::wl_registry::Event, _: &wayland_client::globals::GlobalListContents, _: &Connection, _: &QueueHandle<Self>) {}
    }
    impl Dispatch<WlOutput, ()> for Log {
        fn event(l: &mut Self, _: &WlOutput, e: wl_output::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
            l.0.push(match e {
                wl_output::Event::Geometry { .. } => "geometry",
                wl_output::Event::Mode { .. } => "mode",
                wl_output::Event::Scale { .. } => "scale",
                wl_output::Event::Done => "done",
                wl_output::Event::Name { .. } => "name",
                wl_output::Event::Description { .. } => "description",
                _ => "other",
            });
        }
    }
    let server = common::spawn_server("twl-output-v2", (1280, 720), false);
    let conn = Connection::from_socket(std::os::unix::net::UnixStream::connect(&server.socket).unwrap()).unwrap();
    let (globals, mut q) = registry_queue_init::<Log>(&conn).unwrap();
    let _out: WlOutput = globals.bind(&q.handle(), 2..=2, ()).unwrap();
    let mut log = Log(vec![]);
    q.roundtrip(&mut log).unwrap();
    assert_eq!(log.0, ["geometry", "mode", "scale", "done"]);
    server.alive();
}

/// The Xfce settings dialog names a monitor by the wl_output model, xfdesktop by its connector name: both must be the same string.
#[test]
fn the_output_model_equals_its_connector_name() {
    let server = common::spawn_server("twl-out-name", (200, 100), false);
    let mut c = common::Client::connect(&server, false);
    c.wait("output described", |a| a.has("output.name") && a.has("output.geometry"));
    let (name, model) = (c.app.output_name.clone().expect("a name"), c.app.output_model.clone().expect("a model"));
    assert_eq!(model, name, "the Xfce settings dialog (model) and xfdesktop (connector) must name the same monitor");
    server.alive();
}
