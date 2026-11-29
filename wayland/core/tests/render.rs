//! shm client -> compositor -> Vulkan (lavapipe on the host) -> offscreen pixels.
mod common;

#[test]
fn toplevel_reaches_the_framebuffer() {
    let server = common::spawn_server("twl-render", (128, 128), true);
    let mut c = common::Client::connect(&server, false);
    c.toplevel(100, 50, 0xFFFF0000); // opaque red, smaller than the output

    let (w, h, px) = server.snapshot.lock().unwrap().clone().expect("a frame was rendered");
    let at = |x: usize, y: usize| -> [u8; 4] { let i = (y * w as usize + x) * 4; px[i..i + 4].try_into().unwrap() };
    assert_eq!((w, h), (128, 128));
    assert_eq!(at(10, 10), [0x00, 0x00, 0xFF, 0xFF], "inside the surface: red (BGRA)");
    assert_eq!(at(110, 100), [0x00, 0x00, 0x00, 0xFF], "outside: cleared black");
}
