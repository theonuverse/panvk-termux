//! shm client -> compositor -> Vulkan (lavapipe on the host) -> offscreen pixels.
mod common;

#[test]
fn gpu_toplevel_reaches_the_framebuffer() {
    let server = common::spawn_server("twl-render", (128, 128), true);
    let mut c = common::Client::connect(&server, false);
    c.toplevel_filling(100, 50, 0xFFFF0000); // opaque red, smaller than the output

    let (w, h, px) = server.snapshot.lock().unwrap().clone().expect("a frame was rendered");
    let at = |x: usize, y: usize| -> [u8; 4] { let i = (y * w as usize + x) * 4; px[i..i + 4].try_into().unwrap() };
    assert_eq!((w, h), (128, 128));
    // the 100x50 window is centred in the 128x128 output: origin (14, 39)
    assert_eq!(at(20, 45), [0x00, 0x00, 0xFF, 0xFF], "inside the surface: red (BGRA)");
    assert_eq!(at(5, 5), [0x00, 0x00, 0x00, 0xFF], "outside: cleared black");
    assert_eq!(at(120, 120), [0x00, 0x00, 0x00, 0xFF], "outside: cleared black");
    server.alive();
}

/// An injected GPU fault: the Vulkan device is built anew and every window's content is there again without the client doing anything.
#[test]
fn gpu_the_device_is_rebuilt_after_a_fault_and_windows_keep_their_content() {
    let server = common::spawn_server("twl-render-fault", (128, 128), true);
    let mut c = common::Client::connect(&server, false);
    let _w = c.toplevel_filling(100, 50, 0xFFFF0000);
    let before = server.inspect(|s| s.renderer.as_ref().unwrap().generation());
    *server.snapshot.lock().unwrap() = None;

    server.tx.send(twl_core::Input::GpuFault).unwrap();
    let after = server.inspect(|s| s.renderer.as_ref().unwrap().generation());
    assert_eq!(after, before + 1, "a new Vulkan device");
    let mut frame = None;
    for _ in 0..300 {
        frame = server.snapshot.lock().unwrap().clone();
        if frame.is_some() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    let (w, _, px) = frame.expect("a frame from the new device");
    let i = (45 * w as usize + 20) * 4;
    assert_eq!(px[i..i + 4], [0x00, 0x00, 0xFF, 0xFF], "the window is still red");

    // and the client goes on working
    let _w2 = c.toplevel_filling(100, 50, 0xFF00FF00);
    server.alive();
}
