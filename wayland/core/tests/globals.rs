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
    for want in ["wl_compositor", "wl_shm", "wl_output", "wl_seat", "xdg_wm_base", "zxdg_decoration_manager_v1"] {
        assert!(names.iter().any(|n| n == want), "missing {want}: {names:?}");
    }
}
