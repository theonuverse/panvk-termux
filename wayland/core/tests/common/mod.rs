//! Minimal wl_shm test client: shows one solid-colour ARGB surface and waits for its frame callback.
use std::os::fd::{AsFd, FromRawFd, OwnedFd};
use wayland_client::protocol::{wl_buffer::WlBuffer, wl_callback::WlCallback, wl_compositor::WlCompositor, wl_registry::WlRegistry, wl_shm::{Format, WlShm}, wl_shm_pool::WlShmPool, wl_surface::WlSurface};
use wayland_client::{delegate_noop, globals::{registry_queue_init, GlobalListContents}, Connection, Dispatch, QueueHandle};

#[derive(Default)]
struct App {
    frame_done: bool,
}

impl Dispatch<WlRegistry, GlobalListContents> for App {
    fn event(_: &mut Self, _: &WlRegistry, _: wayland_client::protocol::wl_registry::Event, _: &GlobalListContents, _: &Connection, _: &QueueHandle<Self>) {}
}
impl Dispatch<WlCallback, ()> for App {
    fn event(app: &mut Self, _: &WlCallback, _: wayland_client::protocol::wl_callback::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        app.frame_done = true;
    }
}
delegate_noop!(App: WlCompositor);
delegate_noop!(App: ignore WlShm);
delegate_noop!(App: WlShmPool);
delegate_noop!(App: WlSurface);
delegate_noop!(App: ignore WlBuffer);

/// Shows a `w` x `h` surface filled with `argb` and returns once the compositor has presented it.
/// Connects to `$WAYLAND_DISPLAY` inside `$XDG_RUNTIME_DIR`.
pub fn show_solid(w: i32, h: i32, argb: u32) {
    let conn = Connection::connect_to_env().unwrap();
    let (globals, mut queue) = registry_queue_init::<App>(&conn).unwrap();
    let qh = queue.handle();
    let compositor: WlCompositor = globals.bind(&qh, 1..=6, ()).unwrap();
    let shm: WlShm = globals.bind(&qh, 1..=1, ()).unwrap();

    let size = (w * h * 4) as usize;
    let fd = unsafe { libc::memfd_create(c"twl-test".as_ptr(), 0) };
    assert!(fd >= 0);
    let fd = unsafe { OwnedFd::from_raw_fd(fd) };
    let file = std::fs::File::from(fd.try_clone().unwrap());
    file.set_len(size as u64).unwrap();
    let mut map = unsafe { memmap2::MmapMut::map_mut(&file).unwrap() };
    for px in map.chunks_exact_mut(4) {
        px.copy_from_slice(&argb.to_le_bytes());
    }

    let pool = shm.create_pool(fd.as_fd(), size as i32, &qh, ());
    let buffer = pool.create_buffer(0, w, h, w * 4, Format::Argb8888, &qh, ());
    let surface = compositor.create_surface(&qh, ());
    surface.attach(Some(&buffer), 0, 0);
    surface.frame(&qh, ());
    surface.commit();

    let mut app = App::default();
    for _ in 0..500 {
        queue.roundtrip(&mut app).unwrap();
        if app.frame_done {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    panic!("no frame callback");
}
