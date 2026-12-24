use wayland_server::backend::{ClientData, ClientId, DisconnectReason};
use crate::render::Renderer;
use std::sync::{Arc, Mutex};
use std::time::Instant;
use wayland_server::protocol::{wl_buffer::WlBuffer, wl_output::WlOutput, wl_surface::WlSurface};
use wayland_server::DisplayHandle;

/// Clients connected right now (the app shows a hint while there are none).
pub static CLIENTS: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(0);

pub struct Client;
impl ClientData for Client {
    fn initialized(&self, _: ClientId) {
        CLIENTS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    }
    fn disconnected(&self, _: ClientId, _: DisconnectReason) {
        let _ = CLIENTS.fetch_update(std::sync::atomic::Ordering::Relaxed, std::sync::atomic::Ordering::Relaxed, |n| Some((n - 1).max(0)));
    }
}

/// The fence of a dma-buf (`State::fence_source`).
pub type FenceSource = Box<dyn FnMut(std::os::fd::BorrowedFd<'_>) -> Option<std::os::fd::OwnedFd>>;

/// Counters logged once per second while the compositor is busy (`logcat -s twl`).
#[derive(Default)]
pub struct Stats {
    pub commits: u32,
    /// commits that waited for the GPU work on their dma-buf
    pub blocked: u32,
    pub frames: u32,
    pub busy: u32,
    pub skipped: u32,
    pub imports: u32,
    pub import_us: u64,
    pub cb_done: u32,
    pub released: u32,
    pub ticks: u32,
    pub last: Option<Instant>,
    /// first events are logged one by one (the per-second line is lost when the loop goes idle)
    pub trace: u32,
}

pub struct State {
    pub dh: DisplayHandle,
    pub stats: Stats,
    /// `wm trace:latency` (a diagnostic): the time of the last input event and how many client commits were logged since
    pub lat_trace: bool,
    pub lat_input: Option<(std::time::Instant, u32)>,
    /// frames submitted in the last full second (status socket, `pave`)
    pub fps: u32,
    pub started: Instant,
    pub quit: bool,
    /// output size in pixels and the scale between it and the logical coordinates clients see, in 120ths (wp_fractional_scale: 240 = 2.0)
    pub output_size: (i32, i32),
    pub output_scale120: i32,
    /// refresh rate of the display in millihertz (wl_output.mode, presentation feedback)
    pub output_refresh_mhz: i32,
    pub xdg_outputs: Vec<(wayland_protocols::xdg::xdg_output::zv1::server::zxdg_output_v1::ZxdgOutputV1, WlOutput)>,
    /// xdg_system_bell: the app vibrates
    pub bell_out: Option<std::sync::Arc<dyn Fn() + Send + Sync>>,
    pub idle_inhibitors: Vec<(wayland_protocols::wp::idle_inhibit::zv1::server::zwp_idle_inhibitor_v1::ZwpIdleInhibitorV1, WlSurface)>,
    /// the screen must stay on while an idle inhibitor's surface shows content (Android: FLAG_KEEP_SCREEN_ON)
    pub idle_inhibit_out: Option<std::sync::Arc<dyn Fn(bool) + Send + Sync>>,
    pub last_idle_inhibited: bool,
    pub idle_notifications: Vec<crate::idle::Notification>,
    pub last_activity: Instant,
    /// primary selection (select to copy, middle click to paste)
    pub primary: Option<wayland_protocols::wp::primary_selection::zv1::server::zwp_primary_selection_source_v1::ZwpPrimarySelectionSourceV1>,
    pub primary_devices: Vec<wayland_protocols::wp::primary_selection::zv1::server::zwp_primary_selection_device_v1::ZwpPrimarySelectionDeviceV1>,
    /// pointer gesture objects of all clients, and the surface the running gesture goes to
    pub gestures: Vec<crate::gestures::GestureObj>,
    pub gesture_surface: Option<WlSurface>,
    /// (serial, surface) pairs from xwayland_surface_v1.set_serial, for the X11 window manager to match
    pub xwayland_serials: Vec<(u64, WlSurface)>,
    /// X11 windows of the rootless Xwayland (wayland/README.md)
    pub xwm: crate::xwayland_wm::XwmState,
    pub tablet: crate::tablet::TabletState,
    /// foreign-toplevel handles for taskbars
    pub tl: crate::toplevel_mgmt::ToplevelMgmt,
    /// the font atlas on the GPU
    pub font_tex: Option<crate::render::TexId>,
    /// ext-workspace pagers
    pub ws: crate::workspaces::Workspaces,
    /// ext-session-lock: Some while the session is locked
    pub slock: Option<crate::session_lock::SessionLock>,
    /// screencopy frames waiting for their pixels
    pub screencopies: Vec<crate::screencopy::Pending>,
    pub image_copies: Vec<crate::image_copy::Pending>,
    /// wlr-output-management heads
    pub om: crate::output_mgmt::OutputMgmt,
    /// the scale was changed by a client (wlr-randr): Android keeps it (120ths)
    pub scale_out: Option<std::sync::Arc<dyn Fn(i32) + Send + Sync>>,
    /// the lock surface that is to get the keyboard (applied after the commit, outside the surface lock)
    pub pending_lock_focus: Option<WlSurface>,
    pub shortcut_inhibitors: Vec<(wayland_protocols::wp::keyboard_shortcuts_inhibit::zv1::server::zwp_keyboard_shortcuts_inhibitor_v1::ZwpKeyboardShortcutsInhibitorV1, WlSurface, bool)>,
    /// a shortcuts inhibitor is active: Android's key capture lets every key through
    pub shortcuts_out: Option<std::sync::Arc<dyn Fn(bool) + Send + Sync>>,
    pub last_shortcuts_inhibited: bool,
    /// draw the pointer (a mouse or trackpad is in use; with direct touch there is no pointer to show)
    pub cursor_visible: bool,
    /// the compositor's own cursor image as a texture: glyph, integer scale, texture, size and hotspot in pixels
    pub cursor_cache: Option<(crate::cursor_theme::Kind, u32, crate::render::TexId, (u32, u32), (i32, i32))>,
    /// layer-shell surfaces, creation order; the area windows may use (output minus exclusive zones; None = the whole output)
    pub wm: crate::windows::Wm,
    pub layers: Vec<WlSurface>,
    pub usable: Option<crate::xdg::Rect>,
    /// the layer surface that took the keyboard exclusively (the focus goes back to a window when it goes)
    pub exclusive_focus: Option<WlSurface>,
    /// the window that had the keyboard last: still the active one for taskbars while a panel or launcher has the keyboard
    pub active_window: Option<WlSurface>,
    /// something changed that needs the layers / windows laid out again (done in `tick`, never while a surface is locked)
    pub relayout: bool,
    pub activation_tokens: Vec<(String, Instant)>,
    pub fractional: Vec<(wayland_protocols::wp::fractional_scale::v1::server::wp_fractional_scale_v1::WpFractionalScaleV1, WlSurface)>,
    pub outputs: Vec<WlOutput>,
    pub surfaces: Vec<WlSurface>,
    /// mapped toplevels, newest (shown, focused) last
    pub toplevels: Vec<WlSurface>,
    pub popups: Vec<WlSurface>,
    pub seat: crate::seat::SeatState,
    pub serial: u32,
    pub text_inputs: Vec<wayland_protocols::wp::text_input::zv3::server::zwp_text_input_v3::ZwpTextInputV3>,
    /// state of the active text input for Android (soft keyboard, getTextBeforeCursor)
    pub ime_out: Option<std::sync::Arc<dyn Fn(crate::text_input::ImeState) + Send + Sync>>,
    pub last_ime: Option<crate::text_input::ImeState>,
    /// a nested compositor says one of its own clients has a focused text field (`ctl` command "ime"): the soft keyboard is wanted
    pub ime_hint: bool,
    /// Android should capture the pointer while a lock/confine is active (relative deltas without screen edges)
    pub capture_out: Option<std::sync::Arc<dyn Fn(bool) + Send + Sync>>,
    pub last_capture: bool,
    /// keys typed for the composition in progress (clients without a text input: see ime.rs)
    pub ime_composed: usize,
    /// last timer driven frame callback while there is no window
    pub bg_last: Instant,
    pub constraint: Option<crate::pointer::Constraint>,
    pub relative_pointers: Vec<wayland_protocols::wp::relative_pointer::zv1::server::zwp_relative_pointer_v1::ZwpRelativePointerV1>,
    pub selection: Option<crate::data::Selection>,
    /// data-control devices of all clients (clipboard managers)
    pub control_devices: Vec<crate::data_control::ControlDevice>,
    /// the running drag and drop
    pub drag: Option<crate::data::Drag>,
    /// text of a selection a client set, for the Android clipboard
    pub clipboard_out: Option<std::sync::Arc<dyn Fn(String) + Send + Sync>>,
    /// like `clipboard_out` with more types (html, png): (Android mime type, bytes) items; when set it is used instead
    pub clipboard_data_out: Option<std::sync::Arc<dyn Fn(Vec<(String, Vec<u8>)>) + Send + Sync>>,
    pub data_devices: Vec<wayland_server::protocol::wl_data_device::WlDataDevice>,
    pub present_seq: u64,
    /// `None` = headless without GPU: frames complete at once
    pub renderer: Option<Renderer>,
    pub(crate) last_recover: Option<std::time::Instant>,
    /// something changed since the last submitted frame
    pub dirty: bool,
    /// client dma-bufs waiting for the GPU frame (serial) that may still sample them
    pub releases: Vec<(u64, WlBuffer)>,
    /// commits that wait for GPU work or for their turn, oldest first; empty almost always (see compositor.rs)
    pub(crate) commits: std::collections::VecDeque<crate::compositor::Commit>,
    /// fences of queued commits that the event loop has yet to watch
    pub(crate) new_fences: Vec<std::os::fd::OwnedFd>,
    /// tests: the fence of a committed dma-buf, in place of asking the kernel
    #[doc(hidden)]
    pub fence_source: Option<FenceSource>,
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
        crate::tearing::init(dh);
        crate::viewporter::init(dh);
        crate::subsurface::init(dh);
        crate::presentation::init(dh);
        crate::data::init(dh);
        crate::data_control::init(dh);
        crate::pointer::init(dh);
        crate::text_input::init(dh);
        crate::fractional::init(dh);
        crate::xdg_output::init(dh);
        crate::shell_hints::init(dh);
        crate::activation::init(dh);
        crate::cursor::init(dh);
        crate::shortcuts_inhibit::init(dh);
        crate::idle::init(dh);
        crate::primary_selection::init(dh);
        crate::single_pixel::init(dh);
        crate::alpha_modifier::init(dh);
        crate::xwayland_shell::init(dh);
        crate::layer::init(dh);
        crate::virtual_input::init(dh);
        crate::gestures::init(dh);
        crate::tablet::init(dh);
        crate::toplevel_mgmt::init(dh);
        crate::workspaces::init(dh);
        crate::session_lock::init(dh);
        crate::screencopy::init(dh);
        crate::image_copy::init(dh);
        crate::output_mgmt::init(dh);
        State {
            dh: dh.clone(),
            lat_trace: false,
            lat_input: None,
            stats: Stats { trace: 40, ..Default::default() },
            fps: 0,
            started: Instant::now(),
            quit: false,
            output_size,
            output_scale120: 120,
            output_refresh_mhz: 60_000,
            fractional: Vec::new(),
            cursor_visible: false,
            cursor_cache: None,
            wm: Default::default(),
            layers: Vec::new(),
            usable: None,
            exclusive_focus: None,
            active_window: None,
            relayout: false,
            activation_tokens: Vec::new(),
            idle_inhibitors: Vec::new(),
            idle_inhibit_out: None,
            last_idle_inhibited: false,
            idle_notifications: Vec::new(),
            last_activity: Instant::now(),
            primary: None,
            primary_devices: Vec::new(),
            shortcut_inhibitors: Vec::new(),
            shortcuts_out: None,
            last_shortcuts_inhibited: false,
            gestures: Vec::new(),
            gesture_surface: None,
            xwayland_serials: Vec::new(),
            xwm: Default::default(),
            tablet: Default::default(),
            tl: Default::default(),
            font_tex: None,
            ws: Default::default(),
            slock: None,
            screencopies: Vec::new(),
            image_copies: Vec::new(),
            om: Default::default(),
            scale_out: None,
            pending_lock_focus: None,
            xdg_outputs: Vec::new(),
            bell_out: None,
            outputs: Vec::new(),
            surfaces: Vec::new(),
            toplevels: Vec::new(),
            popups: Vec::new(),
            seat: crate::seat::SeatState::new().expect("keymap memfd"),
            serial: 0,
            text_inputs: Vec::new(),
            ime_out: None,
            last_ime: None,
            ime_hint: false,
            capture_out: None,
            last_capture: false,
            ime_composed: 0,
            bg_last: Instant::now(),
            constraint: None,
            relative_pointers: Vec::new(),
            selection: None,
            control_devices: Vec::new(),
            drag: None,
            clipboard_out: None,
            clipboard_data_out: None,
            data_devices: Vec::new(),
            present_seq: 0,
            renderer: None,
            last_recover: None,
            dirty: false,
            releases: Vec::new(),
            commits: Default::default(),
            new_fences: Vec::new(),
            fence_source: None,
            start: Instant::now(),
            snapshot: None,
        }
    }
}

impl State {
    /// Logical output size: what xdg configure, positions and pointer coordinates use.
    pub fn logical_output(&self) -> (i32, i32) {
        let k = self.output_scale120 as i64;
        ((self.output_size.0 as i64 * 120 / k) as i32, (self.output_size.1 as i64 * 120 / k) as i32)
    }

    /// Output pixels per logical unit.
    pub fn scale_f(&self) -> f64 {
        self.output_scale120 as f64 / 120.0
    }

    /// The display's refresh rate (millihertz) became known or changed: outputs announce it, presentation feedback reports it.
    pub fn set_refresh(&mut self, mhz: i32) {
        use wayland_server::protocol::wl_output::Mode;
        use wayland_server::Resource;
        let mhz = mhz.clamp(10_000, 1_000_000);
        if mhz == self.output_refresh_mhz {
            return;
        }
        self.output_refresh_mhz = mhz;
        self.outputs.retain(|o| o.is_alive());
        let (w, h) = self.output_size;
        for o in &self.outputs {
            o.mode(Mode::Current | Mode::Preferred, w, h, mhz);
            if o.version() >= 2 {
                o.done();
            }
        }
    }

    /// The output changed size or scale: tell the outputs and re-configure the visible toplevel.
    pub fn set_output(&mut self, w: i32, h: i32, scale120: i32) {
        use wayland_server::protocol::wl_output::Mode;
        use wayland_server::Resource;
        let scale = scale120.clamp(120, 480);
        if self.output_size == (w, h) && self.output_scale120 == scale {
            return;
        }
        self.output_size = (w, h);
        self.output_scale120 = scale;
        self.outputs.retain(|o| o.is_alive());
        self.xdg_outputs.retain(|(x, o)| x.is_alive() && o.is_alive());
        for o in &self.outputs {
            o.mode(Mode::Current | Mode::Preferred, w, h, self.output_refresh_mhz);
            if o.version() >= 2 {
                o.scale((scale + 119) / 120);
            }
            self.xdg_output_changed(o);
            if o.version() >= 2 {
                o.done();
            }
        }
        self.send_preferred_scale();
        self.usable = None;
        self.relayout = true;
        if let Some(top) = self.toplevels.last().cloned() {
            crate::xdg::send_configure(self, &top);
        }
        self.dirty = true;
    }

    /// An Android window appeared or changed size (the renderer takes over the `ANativeWindow` reference).
    #[cfg(target_os = "android")]
    pub fn window_changed(&mut self, ptr: usize, width: i32, height: i32, scale: i32) {
        if self.renderer.is_none() {
            match Renderer::new() {
                Ok(r) => {
                    let dh = self.dh.clone();
                    self.set_renderer(&dh, r);
                }
                Err(e) => {
                    log::error!("vulkan renderer: {e}");
                    return;
                }
            }
        }
        if let Some(r) = self.renderer.as_mut() {
            if let Err(e) = unsafe { r.set_window(ptr as *mut _) } {
                log::error!("swapchain: {e}");
            }
        }
        self.set_output(width, height, scale);
        self.dirty = true;
    }

    #[cfg(not(target_os = "android"))]
    pub fn window_changed(&mut self, _ptr: usize, width: i32, height: i32, scale: i32) {
        // host: a window coming back is a new offscreen target
        if let Some(r) = self.renderer.as_mut().filter(|r| !r.has_target()) {
            let _ = r.set_offscreen(width as u32, height as u32);
        }
        self.set_output(width, height, scale);
        self.dirty = true;
    }
}
