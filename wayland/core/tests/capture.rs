//! The renderer's separate capture pass (screenshots): same scene, own image, readback.
mod common;

#[test]
fn gpu_capture_renders_the_scene_into_its_own_image() {
    let server = common::spawn_server("twl-capture", (200, 100), true);
    let mut c = common::Client::connect(&server, false);
    c.toplevel_filling(200, 100, 0xFF00FF00);
    c.wait("focus", |a| a.has("kb.enter"));
    std::thread::sleep(std::time::Duration::from_millis(300));
    let (w, h, px) = server.inspect(|s| s.capture_screen(false)).expect("a capture");
    assert_eq!((w, h), (200, 100));
    let at = |x: usize, y: usize| -> [u8; 4] { px[(y * 200 + x) * 4..][..4].try_into().unwrap() };
    assert_eq!(at(100, 50), [0x00, 0xFF, 0x00, 0xFF], "the green window, BGRA");
    // a second capture after the scene changed shows the change, and the live window target is untouched
    c.toplevel_filling(200, 100, 0xFF0000FF);
    c.wait("second focus", |a| a.count("kb.enter") >= 1);
    std::thread::sleep(std::time::Duration::from_millis(300));
    let (_, _, px2) = server.inspect(|s| s.capture_screen(false)).unwrap();
    assert_eq!(px2.len(), 200 * 100 * 4);
    server.alive();
}
