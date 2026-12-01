//! Host test server on /tmp/twl-test: `cargo run --example headless`, then `WAYLAND_DISPLAY=/tmp/twl-test wayland-info`.
use twl_core::State;
use wayland_server::Display;

fn main() -> std::io::Result<()> {
    let display = Display::<State>::new().unwrap();
    let state = State::new(&display.handle(), (1280, 720));
    let (tx, rx) = twl_core::channel();
    twl_core::ctl::serve("/tmp/twl-test.ctl".into(), tx);
    twl_core::run(std::path::Path::new("/tmp/twl-test"), state, display, rx)
}
