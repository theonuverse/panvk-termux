use wayland_server::backend::{ClientData, ClientId, DisconnectReason};
use crate::render::Renderer;
use std::sync::{Arc, Mutex};
use std::time::Instant;
use wayland_server::protocol::{wl_buffer::WlBuffer, wl_output::WlOutput, wl_surface::WlSurface};
use wayland_server::DisplayHandle;

pub struct Client;
impl ClientData for Client {
    fn initialized(&self, _: ClientId) {}
    fn disconnected(&self, _: ClientId, _: DisconnectReason) {}
}

pub struct State {
    pub quit: bool,
    /// logical output size in pixels
    pub output_size: (i32, i32),
    pub outputs: Vec<WlOutput>,
    pub surfaces: Vec<WlSurface>,
    /// mapped toplevels, newest (shown, focused) last
    pub toplevels: Vec<WlSurface>,
    pub popups: Vec<WlSurface>,
    pub seat: crate::seat::SeatState,
    pub serial: u32,
    /// `None` = headless without GPU: frames complete at once
    pub renderer: Option<Renderer>,
    /// something changed since the last submitted frame
    pub dirty: bool,
    /// client dma-bufs waiting for the GPU frame (serial) that may still sample them
    pub releases: Vec<(u64, WlBuffer)>,
    pub start: Instant,
    /// tests: pixels of the last frame (offscreen renderer only)
    pub snapshot: Option<Arc<Mutex<Option<(u32, u32, Vec<u8>)>>>>,
}

impl State {
    /// Installs the renderer; the dma-buf global is advertised only if it can import dma-bufs.
    pub fn set_renderer(&mut self, dh: &DisplayHandle, r: Renderer) {
        if r.dmabuf_supported() {
            crate::dmabuf::init(dh);
        }
        self.renderer = Some(r);
    }

    /// Registers every implemented global on `dh`.
    pub fn new(dh: &DisplayHandle, output_size: (i32, i32)) -> Self {
        crate::compositor::init(dh);
        crate::shm::init(dh);
        crate::output::init(dh);
        crate::seat::init(dh);
        crate::xdg::init(dh);
        crate::decoration::init(dh);
        State { quit: false, output_size, outputs: Vec::new(), surfaces: Vec::new(), toplevels: Vec::new(), popups: Vec::new(), seat: crate::seat::SeatState::new().expect("keymap memfd"), serial: 0, renderer: None, dirty: false, releases: Vec::new(), start: Instant::now(), snapshot: None }
    }
}
