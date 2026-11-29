//! Host test server: `XDG_RUNTIME_DIR=/tmp cargo run --example headless`, then `WAYLAND_DISPLAY=twl-test wayland-info`.
use twl_core::State;
use wayland_server::Display;

fn main() -> std::io::Result<()> {
    let display = Display::<State>::new().unwrap();
    let state = State::new(&display.handle(), (1280, 720));
    twl_core::run("twl-test", state, display)
}
