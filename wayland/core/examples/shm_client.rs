//! `cargo run --example shm_client` (connects to /tmp/twl-test, see examples/headless.rs): shows a green 200x200 toplevel.
#[path = "../tests/common/mod.rs"]
mod common;

fn main() {
    let server = common::Server { tx: twl_core::channel().0, snapshot: Default::default(), socket: "/tmp/twl-test".into() };
    let mut c = common::Client::connect(&server, false);
    c.toplevel(200, 200, 0xFF00_C000);
    println!("frame presented");
}
