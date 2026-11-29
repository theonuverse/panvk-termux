//! shm client -> compositor -> Vulkan (lavapipe on the host) -> offscreen pixels.
mod common;

use std::sync::{Arc, Mutex};
use twl_core::{render::Renderer, State};
use wayland_server::Display;

#[test]
fn solid_surface_reaches_the_framebuffer() {
    let dir = std::env::temp_dir().join(format!("twl-render-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::env::set_var("XDG_RUNTIME_DIR", &dir);
    std::env::set_var("WAYLAND_DISPLAY", "twl-render");

    let snapshot = Arc::new(Mutex::new(None));
    let snap = snapshot.clone();
    std::thread::spawn(move || {
        let display = Display::<State>::new().unwrap();
        let mut state = State::new(&display.handle(), (128, 128));
        state.renderer = Some(Renderer::offscreen(128, 128).expect("vulkan renderer"));
        state.snapshot = Some(snap);
        twl_core::run("twl-render", state, display).unwrap();
    });
    for _ in 0..200 {
        if dir.join("twl-render").exists() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }

    common::show_solid(64, 64, 0xFFFF0000); // opaque red

    let (w, h, px) = snapshot.lock().unwrap().clone().expect("a frame was rendered");
    let at = |x: usize, y: usize| -> [u8; 4] { let i = (y * w as usize + x) * 4; px[i..i + 4].try_into().unwrap() };
    assert_eq!((w, h), (128, 128));
    assert_eq!(at(10, 10), [0x00, 0x00, 0xFF, 0xFF], "inside the surface: red (BGRA)");
    assert_eq!(at(100, 100), [0x00, 0x00, 0x00, 0xFF], "outside: cleared black");
}
