//! A real wayland-client connects to the compositor and must see every implemented global.
use twl_core::State;
use wayland_client::{globals::registry_queue_init, Connection};
use wayland_server::Display;

#[test]
fn advertises_globals() {
    let dir = std::env::temp_dir().join(format!("twl-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::env::set_var("XDG_RUNTIME_DIR", &dir);
    std::env::set_var("WAYLAND_DISPLAY", "twl-test");

    let display = Display::<State>::new().unwrap();
    let state = State::new(&display.handle(), (1280, 720));
    std::thread::spawn(move || twl_core::run("twl-test", state, display).unwrap());
    // wait for the socket
    for _ in 0..100 {
        if dir.join("twl-test").exists() { break; }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }

    struct App;
    impl wayland_client::Dispatch<wayland_client::protocol::wl_registry::WlRegistry, wayland_client::globals::GlobalListContents> for App {
        fn event(_: &mut Self, _: &wayland_client::protocol::wl_registry::WlRegistry, _: wayland_client::protocol::wl_registry::Event,
                 _: &wayland_client::globals::GlobalListContents, _: &Connection, _: &wayland_client::QueueHandle<Self>) {}
    }
    let conn = Connection::connect_to_env().unwrap();
    let (globals, _q) = registry_queue_init::<App>(&conn).unwrap();
    let names: Vec<String> = globals.contents().clone_list().into_iter().map(|g| g.interface).collect();
    for want in ["wl_shm", "wl_output", "wl_seat"] {
        assert!(names.iter().any(|n| n == want), "missing {want}: {names:?}");
    }
}
