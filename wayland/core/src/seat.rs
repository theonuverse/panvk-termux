//! wl_seat with wl_pointer, wl_keyboard and wl_touch. Input enters through `State::input` (see `Input`).

use crate::keymap::{self, Mods};
use crate::state::State;
use std::collections::HashMap;
use std::os::fd::{AsFd, OwnedFd};
use wayland_server::protocol::{
    wl_keyboard::{self, KeyState, KeymapFormat, WlKeyboard},
    wl_pointer::{self, Axis, ButtonState, WlPointer},
    wl_seat::{self, Capability, WlSeat},
    wl_surface::WlSurface,
    wl_touch::{self, WlTouch},
};
use wayland_server::{Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New, Resource};

/// A closure for `Input::Inspect` (clonable and printable, so `Input` stays both).
#[derive(Clone)]
pub struct Inspector(std::sync::Arc<std::sync::Mutex<Option<Box<dyn FnOnce(&mut State) + Send>>>>);

impl Inspector {
    pub fn new(f: impl FnOnce(&mut State) + Send + 'static) -> Self {
        Inspector(std::sync::Arc::new(std::sync::Mutex::new(Some(Box::new(f)))))
    }
}

impl std::fmt::Debug for Inspector {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Inspector")
    }
}

/// What the Android side (or a test) feeds the compositor. Times are milliseconds, positions output pixels,
/// keys Linux evdev codes, buttons evdev button codes (BTN_LEFT = 0x110).
#[derive(Debug, Clone)]
pub enum Input {
    PointerMotion { time: u32, x: f64, y: f64 },
    PointerButton { time: u32, button: u32, pressed: bool },
    PointerAxis { time: u32, dx: f64, dy: f64 },
    Key { time: u32, key: u32, pressed: bool },
    TouchDown { time: u32, id: i32, x: f64, y: f64 },
    TouchMotion { time: u32, id: i32, x: f64, y: f64 },
    TouchUp { time: u32, id: i32 },
    /// The Android window (`ANativeWindow*`, one reference handed over) or its size changed.
    /// scale in 120ths
    Window { ptr: usize, width: i32, height: i32, scale: i32 },
    /// A trackpad gesture (swipe, pinch, hold) in progress; deltas are output pixels.
    Stylus { time: u32, stylus: crate::tablet::Stylus },
    Gesture { time: u32, kind: crate::gestures::GestureKind, phase: crate::gestures::GesturePhase },
    /// A window manager command: "window:next", "workspace:2", "switcher:open" ... (see `windows::wm_command`).
    Wm(String),
    /// a message from the X11 window manager (rootless Xwayland, wayland/README.md)
    Xwm(crate::xwm::ToComp),
    /// The keyboard layout (an id of `keymap::LAYOUTS`, e.g. "de"); unknown ids are ignored.
    Layout(String),
    /// A pointing device is in use (true) or only touch (false): the compositor draws the pointer image or not.
    ShowCursor(bool),
    /// The display's refresh rate in millihertz (sent before the window).
    Refresh(i32),
    /// The vendor driver reported a fatal GPU fault (possibly caused by another process): the window is rebuilt.
    GpuFault,
    /// The window is going away; the sender is signalled once the swapchain is destroyed.
    WindowLost(std::sync::mpsc::Sender<()>),
    /// The Android clipboard changed: this text becomes the Wayland selection.
    Clipboard(String),
    /// Android's clipboard with more than text: (mime type, bytes) items, e.g. text/plain, text/html, image/png.
    ClipboardData(Vec<(String, Vec<u8>)>),
    /// Android's captured pointer (View.requestPointerCapture): unbounded motion in output pixels
    PointerRelative { time: u32, dx: f64, dy: f64 },
    /// Android's input method: committed text, composing text (cursor -1 = none), deleted text around the cursor, composition finished.
    ImeCommit(String),
    /// Characters to press as keys, whatever the focused client's text input: for key events that mean a character.
    TypeText(String),
    ImePreedit { text: String, cursor_begin: i32, cursor_end: i32 },
    ImeDelete { before: u32, after: u32 },
    ImeFinish,
    /// Runs a closure on the compositor state (tests look at what has no protocol event: cursor image, hints, flags).
    #[doc(hidden)]
    Inspect(Inspector),
    Quit,
}

pub struct SeatState {
    keymap: (OwnedFd, u32),
    /// the layout the keymap above was made from (key text, AltGr, characters for the input method)
    pub layout: &'static keymap::Layout,
    pointers: Vec<WlPointer>,
    keyboards: Vec<WlKeyboard>,
    touches: Vec<WlTouch>,
    kb_focus: Option<WlSurface>,
    ptr_focus: Option<WlSurface>,
    pub(crate) pos: (f64, f64),
    /// the image the focused client asked for (drawn by the renderer)
    pub cursor: crate::cursor::Cursor,
    pub(crate) mods: Mods,
    /// number of pointer buttons held (a client's move/resize request is only honoured while one is)
    pub(crate) buttons_down: u32,
    pressed: Vec<u32>,
    /// touch id -> (surface, surface position) for touches that are delivered as wl_touch
    touch_targets: HashMap<i32, (WlSurface, (i32, i32))>,
    /// touch id of the finger currently emulating the pointer
    emulating: Option<i32>,
    /// where every touch point is now (a client's move request needs the finger's position)
    touch_pos: HashMap<i32, (f64, f64)>,
    /// the finger that drives a window-manager drag (title bar, border, or a client's move/resize request)
    wm_touch: Option<i32>,
    /// the focused client's keyboards hold a virtual keyboard's keymap instead of the seat's
    pub(crate) vk_active: bool,
}

impl SeatState {
    pub fn new() -> std::io::Result<Self> {
        Ok(SeatState {
            keymap: keymap::fd_for(keymap::default_layout().keymap)?,
            layout: keymap::default_layout(),
            pointers: vec![],
            keyboards: vec![],
            touches: vec![],
            kb_focus: None,
            ptr_focus: None,
            pos: (0.0, 0.0),
            cursor: Default::default(),
            mods: Mods::default(),
            buttons_down: 0,
            pressed: vec![],
            touch_targets: HashMap::new(),
            emulating: None,
            touch_pos: HashMap::new(),
            wm_touch: None,
            vk_active: false,
        })
    }

    pub fn keyboard_focus(&self) -> Option<&WlSurface> {
        self.kb_focus.as_ref()
    }

}

impl State {
    /// The keyboard layout changes: every keyboard gets the new keymap (and the modifier state again, it is relative to the keymap).
    pub fn set_layout(&mut self, id: &str) {
        let Some(layout) = keymap::Layout::find(id) else { return };
        if std::ptr::eq(layout, self.seat.layout) {
            return;
        }
        let Ok(km) = keymap::fd_for(layout.keymap) else { return };
        self.seat.keymap = km;
        self.seat.layout = layout;
        self.seat.keyboards.retain(|k| k.is_alive());
        let (d, l) = mod_mask(&self.seat.mods);
        for kb in self.seat.keyboards.clone() {
            kb.keymap(KeymapFormat::XkbV1, self.seat.keymap.0.as_fd(), self.seat.keymap.1);
            let serial = self.next_serial();
            kb.modifiers(serial, d, 0, l, 0);
        }
    }
}

impl SeatState {
    /// The wl_keyboard objects of the client that has keyboard focus.
    pub(crate) fn focused_keyboards(&self) -> Vec<WlKeyboard> {
        let Some(f) = self.kb_focus.as_ref() else { return vec![] };
        self.keyboards.iter().filter(|k| k.is_alive() && same_client(*k, f)).cloned().collect()
    }

    pub fn pointer_focus(&self) -> Option<&WlSurface> {
        self.ptr_focus.as_ref()
    }

    /// Moves the pointer without sending events (used for a lock's position hint).
    pub fn set_pos(&mut self, pos: (f64, f64)) {
        self.pos = pos;
    }
}

pub fn init(dh: &DisplayHandle) {
    dh.create_global::<State, WlSeat, ()>(7, ());
}

pub(crate) fn same_client(a: &impl Resource, b: &impl Resource) -> bool {
    a.client().map(|c| c.id()) == b.client().map(|c| c.id())
}

fn key_bytes(keys: &[u32]) -> Vec<u8> {
    keys.iter().flat_map(|k| k.to_ne_bytes()).collect()
}

fn mod_mask(m: &Mods) -> (u32, u32) {
    (m.depressed, m.locked)
}

impl GlobalDispatch<WlSeat, ()> for State {
    fn bind(_: &mut Self, _: &DisplayHandle, _: &Client, res: New<WlSeat>, _: &(), init: &mut DataInit<'_, Self>) {
        let seat = init.init(res, ());
        seat.capabilities(Capability::Pointer | Capability::Keyboard | Capability::Touch);
        if seat.version() >= 2 {
            seat.name("seat0".into());
        }
    }
}

impl Dispatch<WlSeat, ()> for State {
    fn request(state: &mut Self, _: &Client, _: &WlSeat, req: wl_seat::Request, _: &(), _: &DisplayHandle, init: &mut DataInit<'_, Self>) {
        match req {
            wl_seat::Request::GetPointer { id } => {
                let p = init.init(id, ());
                state.seat.pointers.push(p);
            }
            wl_seat::Request::GetTouch { id } => {
                let t = init.init(id, ());
                state.seat.touches.push(t);
            }
            wl_seat::Request::GetKeyboard { id } => {
                let kb = init.init(id, ());
                let seat = &state.seat;
                kb.keymap(KeymapFormat::XkbV1, seat.keymap.0.as_fd(), seat.keymap.1);
                if kb.version() >= 4 {
                    kb.repeat_info(25, 600);
                }
                let focus = seat.kb_focus.clone();
                state.seat.keyboards.push(kb.clone());
                if let Some(f) = focus.filter(|f| same_client(f, &kb)) {
                    enter_keyboard(state, &kb, &f);
                }
            }
            _ => {}
        }
    }
}

impl Dispatch<WlPointer, ()> for State {
    fn request(state: &mut Self, _: &Client, p: &WlPointer, req: wl_pointer::Request, _: &(), _: &DisplayHandle, _: &mut DataInit<'_, Self>) {
        if let wl_pointer::Request::SetCursor { surface, hotspot_x, hotspot_y, .. } = req {
            crate::cursor::set_cursor(state, p, surface, hotspot_x, hotspot_y);
        }
    }
}
impl Dispatch<WlKeyboard, ()> for State {
    fn request(_: &mut Self, _: &Client, _: &WlKeyboard, _: wl_keyboard::Request, _: &(), _: &DisplayHandle, _: &mut DataInit<'_, Self>) {}
}
impl Dispatch<WlTouch, ()> for State {
    fn request(_: &mut Self, _: &Client, _: &WlTouch, _: wl_touch::Request, _: &(), _: &DisplayHandle, _: &mut DataInit<'_, Self>) {}
}

fn enter_keyboard(state: &mut State, kb: &WlKeyboard, surface: &WlSurface) {
    let serial = state.next_serial();
    kb.enter(serial, surface, key_bytes(&state.seat.pressed));
    let (d, l) = mod_mask(&state.seat.mods);
    let serial = state.next_serial();
    kb.modifiers(serial, d, 0, l, 0);
}

pub fn set_keyboard_focus(state: &mut State, new: Option<WlSurface>) {
    if state.seat.kb_focus == new {
        return;
    }
    // a locked session: the keyboard stays with the lock surface
    if state.session_locked() && new.as_ref() != state.lock_surface().as_ref() {
        return;
    }
    state.vk_restore();
    let old_focus = state.seat.kb_focus.clone();
    if let Some(old) = state.seat.kb_focus.take() {
        let serial = state.next_serial();
        for kb in state.seat.keyboards.iter().filter(|k| k.is_alive() && same_client(*k, &old)) {
            kb.leave(serial, &old);
        }
    }
    if let Some(s) = new {
        let kbs: Vec<_> = state.seat.keyboards.iter().filter(|k| k.is_alive() && same_client(*k, &s)).cloned().collect();
        state.seat.kb_focus = Some(s.clone());
        for kb in kbs {
            enter_keyboard(state, &kb, &s);
        }
        state.broadcast_selection();
        state.broadcast_primary();
    }
    let focus = state.seat.keyboard_focus().cloned();
    if focus.as_ref().is_none_or(|f| state.toplevels.contains(f)) {
        state.active_window = focus;
    }
    state.text_input_focus_changed(old_focus.as_ref(), state.seat.keyboard_focus().cloned().as_ref());
    state.update_shortcut_inhibitors();
    state.windows_focus_changed(old_focus.as_ref(), state.seat.keyboard_focus().cloned().as_ref());
}

/// A surface vanished: nothing may keep pointing at it.
pub fn forget_surface(state: &mut State, surface: &WlSurface) {
    if state.seat.kb_focus.as_ref() == Some(surface) {
        state.seat.kb_focus = None;
    }
    if state.seat.ptr_focus.as_ref() == Some(surface) {
        state.seat.ptr_focus = None;
        state.seat.cursor = Default::default();
    }
    state.seat.touch_targets.retain(|_, (s, _)| s != surface);
    if state.constraint.as_ref().is_some_and(|c| c.surface == *surface) {
        state.constraint = None;
        state.emit_capture();
    }
}

impl State {
    /// Topmost surface under the point with surface-local coordinates, honouring input regions.
    pub(crate) fn surface_at(&self, x: f64, y: f64) -> Option<(WlSurface, f64, f64)> {
        match self.hit_test(x, y) {
            Some(crate::windows::Hit::Surface(s, lx, ly)) => Some((s, lx, ly)),
            // a decoration (title bar, border) is under the pointer: no client surface is
            _ => None,
        }
    }

    pub fn input(&mut self, ev: Input) {
        // anything a person does (not the compositor's own bookkeeping) ends idleness
        if !matches!(ev, Input::Window { .. } | Input::WindowLost(_) | Input::GpuFault | Input::Clipboard(_) | Input::ClipboardData(_) | Input::Inspect(_) | Input::Xwm(_) | Input::Quit) {
            self.note_activity();
        }
        match ev {
            // positions arrive in output pixels, everything inside works in logical units
            Input::PointerMotion { time, x, y } => self.pointer_motion(time, x / self.scale_f(), y / self.scale_f()),
            Input::PointerButton { time, button, pressed } => {
                if self.lat_trace && pressed {
                    self.lat_input = Some((std::time::Instant::now(), 0));
                    log::info!("lat: pointer button");
                }
                self.pointer_button(time, button, pressed)
            }
            Input::PointerAxis { time, dx, dy } => self.pointer_axis(time, dx, dy),
            Input::Gesture { time, kind, phase } => self.gesture(time, kind, phase),
            Input::Stylus { time, stylus } => self.stylus(time, stylus),
            Input::Key { time, key, pressed } => self.key(time, key, pressed),
            Input::TouchDown { time, id, x, y } => {
                if self.lat_trace {
                    self.lat_input = Some((std::time::Instant::now(), 0));
                    log::info!("lat: touch down");
                }
                self.touch_down(time, id, x / self.scale_f(), y / self.scale_f())
            }
            Input::TouchMotion { time, id, x, y } => self.touch_motion(time, id, x / self.scale_f(), y / self.scale_f()),
            Input::TouchUp { time, id } => self.touch_up(time, id),
            Input::Layout(id) => self.set_layout(&id),
            Input::Wm(cmd) => self.wm_command(&cmd),
            Input::ShowCursor(on) => {
                self.cursor_visible = on;
                self.dirty = true;
            }
            Input::Refresh(mhz) => self.set_refresh(mhz),
            Input::Window { ptr, width, height, scale } => self.window_changed(ptr, width, height, scale),
            Input::WindowLost(ack) => {
                if let Some(r) = self.renderer.as_mut() {
                    r.clear_window();
                }
                let _ = ack.send(());
            }
            Input::GpuFault => self.recover_gpu(),
            Input::Clipboard(text) => self.set_android_text(text),
            Input::ClipboardData(items) => self.set_android_data(items),
            Input::PointerRelative { time, dx, dy } => self.pointer_relative(time, dx / self.scale_f(), dy / self.scale_f()),
            Input::ImeCommit(text) => self.ime_commit(text),
            Input::TypeText(text) => self.ime_commit_as_keys(&text),
            Input::ImePreedit { text, cursor_begin, cursor_end } => self.ime_preedit(text, cursor_begin, cursor_end),
            Input::ImeDelete { before, after } => self.ime_delete(before, after),
            Input::ImeFinish => self.ime_finish(),
            Input::Inspect(f) => {
                if let Some(f) = f.0.lock().unwrap().take() {
                    f(self);
                }
            }
            Input::Xwm(ev) => self.xwm_event(ev),
            Input::Quit => self.quit = true,
        }
    }

    pub(crate) fn recover_gpu(&mut self) {
        self.last_recover = Some(std::time::Instant::now());
        if let Some(r) = self.renderer.as_mut() {
            match r.recover() {
                Ok(()) => log::warn!("GPU fault: Vulkan device rebuilt"),
                Err(e) => log::error!("GPU fault: rebuilding the Vulkan device failed: {e}"),
            }
            self.dirty = true;
        }
    }

    /// Scroll the focused client: positive values scroll down / right.
    pub(crate) fn pointer_axis(&mut self, time: u32, dx: f64, dy: f64) {
        let Some(f) = self.seat.ptr_focus.clone() else { return };
        for p in self.seat.pointers.iter().filter(|p| p.is_alive() && same_client(*p, &f)) {
            if dx != 0.0 {
                p.axis(time, Axis::HorizontalScroll, dx);
            }
            if dy != 0.0 {
                p.axis(time, Axis::VerticalScroll, dy);
            }
            if p.version() >= 5 {
                p.frame();
            }
        }
    }

    /// The scene changed under a stationary pointer (a surface mapped, unmapped or moved): the surface now under it gets the pointer focus,
    /// as in every compositor. Without this a desktop that starts under the pointer never sees it, and a click goes nowhere.
    pub(crate) fn refresh_pointer_focus(&mut self) {
        if self.drag.is_some() || self.wm.drag.is_some() || self.seat.pointers.is_empty() {
            return;
        }
        let (x, y) = self.seat.pos;
        let now = self.surface_at(x, y).map(|h| h.0);
        if now != self.seat.ptr_focus {
            let t = self.start.elapsed().as_millis() as u32;
            self.pointer_motion(t, x, y);
        }
    }

    pub(crate) fn pointer_motion(&mut self, time: u32, x: f64, y: f64) {
        let (dx, dy) = (x - self.seat.pos.0, y - self.seat.pos.1);
        // a lock keeps the pointer where it is, a confine keeps it inside its region; relative motion still flows
        if !matches!(self.constraint_allows(x, y), crate::pointer::Allowed::Yes) {
            if self.seat.ptr_focus.is_some() {
                self.send_relative(time, dx, dy);
            }
            return;
        }
        if self.drag.is_some() {
            return self.drag_motion(time, x, y);
        }
        self.seat.pos = (x, y);
        if self.cursor_visible {
            self.dirty = true;
        }
        if self.wm_pointer_motion(x, y) {
            return; // a window drag owns the pointer
        }
        let hit = self.surface_at(x, y);
        let new_focus = hit.as_ref().map(|h| h.0.clone());
        let stayed = new_focus.is_some() && new_focus == self.seat.ptr_focus;
        if stayed {
            self.send_relative(time, dx, dy);
        }
        if new_focus != self.seat.ptr_focus {
            if let Some(old) = self.seat.ptr_focus.take() {
                let serial = self.next_serial();
                for p in self.seat.pointers.iter().filter(|p| p.is_alive() && same_client(*p, &old)) {
                    p.leave(serial, &old);
                    if p.version() >= 5 {
                        p.frame();
                    }
                }
            }
            if let Some((s, lx, ly)) = &hit {
                let serial = self.next_serial();
                for p in self.seat.pointers.iter().filter(|p| p.is_alive() && same_client(*p, s)) {
                    p.enter(serial, s, *lx, *ly);
                }
                self.seat.ptr_focus = Some(s.clone());
            }
            // a client sets its cursor again after every enter
            self.seat.cursor = Default::default();
            self.update_constraint();
        }
        if let Some((s, lx, ly)) = hit {
            for p in self.seat.pointers.iter().filter(|p| p.is_alive() && same_client(*p, &s)) {
                p.motion(time, lx, ly);
                if p.version() >= 5 {
                    p.frame();
                }
            }
        }
    }

    pub(crate) fn pointer_button(&mut self, time: u32, button: u32, pressed: bool) {
        self.seat.buttons_down = if pressed { self.seat.buttons_down + 1 } else { self.seat.buttons_down.saturating_sub(1) };
        if self.drag.as_ref().is_some_and(|d| d.touch.is_none()) {
            // a drag by the pointer ends with the last button
            if !pressed && self.seat.buttons_down == 0 {
                self.drag_drop();
            }
            return;
        }
        if self.wm_pointer_button(button, pressed) {
            return;
        }
        let hit = self.surface_at(self.seat.pos.0, self.seat.pos.1).map(|h| h.0);
        if pressed {
            self.dismiss_popups_unless(hit.as_ref());
            // clicking a popup keeps the keyboard where it is; clicking the toplevel focuses it
            if let Some(h) = hit.as_ref().filter(|h| self.toplevels.contains(h) || self.layer_takes_click_focus(h)) {
                set_keyboard_focus(self, Some(h.clone()));
            }
        }
        let Some(f) = self.seat.ptr_focus.clone() else { return };
        let serial = self.next_serial();
        let st = if pressed { ButtonState::Pressed } else { ButtonState::Released };
        for p in self.seat.pointers.iter().filter(|p| p.is_alive() && same_client(*p, &f)) {
            p.button(serial, time, button, st);
            if p.version() >= 5 {
                p.frame();
            }
        }
    }

    pub(crate) fn key(&mut self, time: u32, key: u32, pressed: bool) {
        self.vk_restore();
        if pressed == self.seat.pressed.contains(&key) {
            return; // auto-repeat from the OS or a stray release
        }
        if pressed {
            self.seat.pressed.push(key);
        } else {
            self.seat.pressed.retain(|k| *k != key);
        }
        // a modifier bit with two physical keys (left and right) stays set while either is down
        let before = self.seat.mods;
        let altgr = self.seat.layout.altgr();
        self.seat.mods.update(key, pressed, altgr);
        if !pressed {
            let twin = match key { 42 => 54, 54 => 42, 29 => 97, 97 => 29, 56 => 100, 100 => 56, 125 => 126, 126 => 125, _ => 0 };
            if twin != 0 && self.seat.pressed.contains(&twin) {
                self.seat.mods.update(twin, true, altgr);
            }
        }
        if self.wm_key(key, pressed) {
            return; // a compositor shortcut
        }
        let Some(f) = self.seat.kb_focus.clone() else { return };
        let serial = self.next_serial();
        let st = if pressed { KeyState::Pressed } else { KeyState::Released };
        let kbs: Vec<_> = self.seat.keyboards.iter().filter(|k| k.is_alive() && same_client(*k, &f)).cloned().collect();
        for kb in &kbs {
            kb.key(serial, time, key, st);
        }
        if self.seat.mods != before {
            let (d, l) = mod_mask(&self.seat.mods);
            let serial = self.next_serial();
            for kb in &kbs {
                kb.modifiers(serial, d, 0, l, 0);
            }
        }
    }

    pub(crate) fn seat_buttons_down(&self) -> u32 {
        self.seat.buttons_down
    }

    pub(crate) fn seat_pointer_focus(&self) -> Option<WlSurface> {
        self.seat.ptr_focus.clone()
    }

    /// The touch point (id) that is down on `s` and not yet a drag.
    pub(crate) fn seat_touch_for(&self, s: &WlSurface) -> Option<i32> {
        self.seat.touch_targets.iter().find(|(_, (t, _))| t == s).map(|(id, _)| *id)
    }

    /// A touch point (id, position) of the client that owns `s`: a window's move/resize request by finger.
    pub(crate) fn seat_touch_of_client(&self, s: &WlSurface) -> Option<(i32, (f64, f64))> {
        let (id, _) = self.seat.touch_targets.iter().find(|(_, (t, _))| same_client(t, s))?;
        Some((*id, *self.seat.touch_pos.get(id)?))
    }

    pub(crate) fn seat_wm_touch_busy(&self) -> bool {
        self.seat.wm_touch.is_some()
    }

    pub(crate) fn seat_set_wm_touch(&mut self, id: i32, pos: (f64, f64)) {
        self.seat.wm_touch = Some(id);
        self.seat.pos = pos;
    }

    /// A drag took the touch point: the client's wl_touch is told it is cancelled.
    pub(crate) fn seat_cancel_touch(&mut self, id: i32) {
        if let Some((s, _)) = self.seat.touch_targets.remove(&id) {
            for t in self.seat.touches.iter().filter(|t| t.is_alive() && same_client(*t, &s)) {
                t.cancel();
            }
        }
    }

    /// While a drag runs the client under the pointer gets the drag's events instead of pointer events.
    pub(crate) fn seat_clear_pointer_focus(&mut self) {
        if let Some(old) = self.seat.ptr_focus.take() {
            let serial = self.next_serial();
            for p in self.seat.pointers.iter().filter(|p| p.is_alive() && same_client(*p, &old)) {
                p.leave(serial, &old);
                if p.version() >= 5 {
                    p.frame();
                }
            }
            self.seat.cursor = Default::default();
            self.update_constraint();
        }
    }

    fn focus_keyboards(&self) -> Vec<WlKeyboard> {
        match &self.seat.kb_focus {
            Some(f) => self.seat.keyboards.iter().filter(|k| k.is_alive() && same_client(*k, f)).cloned().collect(),
            None => vec![],
        }
    }

    /// A virtual keyboard's key: the focused client gets the virtual keyboard's keymap first (its keycodes mean something in it),
    /// the key goes straight through (no shortcuts, no modifier tracking of the seat).
    pub(crate) fn vk_key(&mut self, keymap: std::os::fd::BorrowedFd<'_>, size: u32, time: u32, key: u32, pressed: bool) {
        self.note_activity();
        let kbs = self.focus_keyboards();
        if !self.seat.vk_active {
            for kb in &kbs {
                kb.keymap(KeymapFormat::XkbV1, keymap, size);
            }
            self.seat.vk_active = true;
        }
        let serial = self.next_serial();
        let st = if pressed { KeyState::Pressed } else { KeyState::Released };
        for kb in &kbs {
            kb.key(serial, time, key, st);
        }
    }

    pub(crate) fn vk_modifiers(&mut self, depressed: u32, latched: u32, locked: u32, group: u32) {
        let serial = self.next_serial();
        for kb in self.focus_keyboards() {
            kb.modifiers(serial, depressed, latched, locked, group);
        }
    }

    /// The virtual keyboard is done (or a real key / another focus comes): the seat's keymap and modifiers go back to the client.
    pub(crate) fn vk_restore(&mut self) {
        if !self.seat.vk_active {
            return;
        }
        self.seat.vk_active = false;
        let (d, l) = mod_mask(&self.seat.mods);
        for kb in self.focus_keyboards() {
            kb.keymap(KeymapFormat::XkbV1, self.seat.keymap.0.as_fd(), self.seat.keymap.1);
            let serial = self.next_serial();
            kb.modifiers(serial, d, 0, l, 0);
        }
    }

    /// Pointer objects of the focused client (virtual input and gestures send there).
    pub(crate) fn focus_pointer_client(&self) -> Option<WlSurface> {
        self.seat.ptr_focus.clone()
    }

    fn client_has_touch(&self, s: &WlSurface) -> bool {
        self.seat.touches.iter().any(|t| t.is_alive() && same_client(t, s))
    }

    fn touch_down(&mut self, time: u32, id: i32, x: f64, y: f64) {
        self.seat.touch_pos.insert(id, (x, y));
        // a finger on a window's frame (title bar, border, buttons) is a click for the window manager: move, resize, close ...
        if let Some(crate::windows::Hit::Deco(..)) = self.hit_test(x, y) {
            if self.seat.wm_touch.is_none() {
                self.seat.wm_touch = Some(id);
                self.seat.pos = (x, y);
                self.wm_pointer_button(0x110, true);
            }
            return;
        }
        let Some((s, lx, ly)) = self.surface_at(x, y) else {
            // a finger on nothing ends popup grabs too
            self.dismiss_popups_unless(None);
            return;
        };
        if self.client_has_touch(&s) {
            // the same rules as a click (xdg-shell popup grabs, click to focus and raise): a touch outside a grabbed popup dismisses it,
            // a touch on a window brings it to the front and gives it the keyboard
            self.dismiss_popups_unless(Some(&s));
            if let Some(w) = self.window_of(&s) {
                self.focus_window(&w);
            } else if self.layer_takes_click_focus(&s) {
                set_keyboard_focus(self, Some(s.clone()));
            }
            let pos = (x - lx, y - ly);
            self.seat.touch_targets.insert(id, (s.clone(), (pos.0 as i32, pos.1 as i32)));
            let serial = self.next_serial();
            for t in self.seat.touches.iter().filter(|t| t.is_alive() && same_client(*t, &s)) {
                t.down(serial, time, &s, id, lx, ly);
                t.frame();
            }
        } else if self.seat.emulating.is_none() {
            // clients without wl_touch get a pointer: the first finger is the left button
            self.seat.emulating = Some(id);
            self.pointer_motion(time, x, y);
            self.pointer_button(time, 0x110, true);
        }
    }

    fn touch_motion(&mut self, time: u32, id: i32, x: f64, y: f64) {
        self.seat.touch_pos.insert(id, (x, y));
        if self.seat.wm_touch == Some(id) {
            self.seat.pos = (x, y);
            self.wm_pointer_motion(x, y);
            return;
        }
        if self.drag.as_ref().is_some_and(|d| d.touch == Some(id)) {
            return self.drag_motion(time, x, y);
        }
        if self.seat.emulating == Some(id) {
            return self.pointer_motion(time, x, y);
        }
        let Some((s, pos)) = self.seat.touch_targets.get(&id).cloned() else { return };
        for t in self.seat.touches.iter().filter(|t| t.is_alive() && same_client(*t, &s)) {
            t.motion(time, id, x - pos.0 as f64, y - pos.1 as f64);
            t.frame();
        }
    }

    fn touch_up(&mut self, time: u32, id: i32) {
        self.seat.touch_pos.remove(&id);
        if self.seat.wm_touch == Some(id) {
            self.seat.wm_touch = None;
            self.wm_pointer_button(0x110, false);
            return;
        }
        if self.drag.as_ref().is_some_and(|d| d.touch == Some(id)) {
            return self.drag_drop();
        }
        if self.seat.emulating == Some(id) {
            self.seat.emulating = None;
            return self.pointer_button(time, 0x110, false);
        }
        let Some((s, _)) = self.seat.touch_targets.remove(&id) else { return };
        let serial = self.next_serial();
        for t in self.seat.touches.iter().filter(|t| t.is_alive() && same_client(*t, &s)) {
            t.up(serial, time, id);
            t.frame();
        }
    }
}
