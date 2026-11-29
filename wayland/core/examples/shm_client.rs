//! `WAYLAND_DISPLAY=twl-test XDG_RUNTIME_DIR=/tmp cargo run --example shm_client`: shows a green 200x200 surface.
#[path = "../tests/common/mod.rs"]
mod common;

fn main() {
    common::show_solid(200, 200, 0xFF00_C000);
    println!("frame presented");
}
