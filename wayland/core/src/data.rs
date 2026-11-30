//! wl_data_device_manager: the clipboard (selection) and drag and drop between Wayland clients. The compositor never reads
//! the data itself, it only forwards `receive` requests to the source (the selection is bridged to Android as text).
//!
//! Drag and drop: `start_drag` takes over the pointer (or the touch point that started it) while the button is down; the
//! client under it gets enter / motion / leave with an offer of the source's types, the receiver negotiates the action
//! (`set_actions`, `accept`), releasing the button drops. The icon surface is drawn at the pointer.

use crate::state::State;
use std::os::fd::{AsFd, FromRawFd};
use std::sync::{Arc, Mutex};
use wayland_server::protocol::wl_surface::WlSurface;
use wayland_server::protocol::{
    wl_data_device::{self, WlDataDevice},
    wl_data_device_manager::{self, WlDataDeviceManager},
    wl_data_offer::{self, WlDataOffer},
    wl_data_source::{self, WlDataSource},
};
use wayland_server::{Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New, Resource};

pub fn init(dh: &DisplayHandle) {
    dh.create_global::<State, WlDataDeviceManager, ()>(3, ());
}

/// mime types offered, and the drag-and-drop actions the source supports (`set_actions`)
pub struct SourceData(pub Mutex<Vec<String>>, pub Mutex<u32>);

/// The clipboard: a client's data source, or text that came from Android.
pub enum Selection {
    Client(AnySource),
    /// content that came from Android: text, html, an image
    Data(Arc<ClipData>),
}

/// Clipboard content from Android: one entry per mime type (text is offered under both text types).
#[derive(PartialEq, Eq)]
pub struct ClipData(pub Vec<(String, Arc<Vec<u8>>)>);

impl ClipData {
    /// Android's items (mime, bytes); `text/plain` becomes the two text types Wayland clients ask for.
    pub fn from_android(items: Vec<(String, Vec<u8>)>) -> ClipData {
        let mut out: Vec<(String, Arc<Vec<u8>>)> = Vec::new();
        for (mime, bytes) in items {
            let bytes = Arc::new(bytes);
            if mime == "text/plain" {
                for m in TEXT_MIMES {
                    out.push((m.to_string(), bytes.clone()));
                }
            } else {
                out.push((mime, bytes));
            }
        }
        ClipData(out)
    }

    pub fn mimes(&self) -> Vec<String> {
        self.0.iter().map(|(m, _)| m.clone()).collect()
    }

    pub fn get(&self, mime: &str) -> Option<Arc<Vec<u8>>> {
        self.0.iter().find(|(m, _)| m == mime).map(|(_, b)| b.clone())
    }
}

/// A data source of any protocol that can own the selection: a wl_data_source, or the sources of the two data-control protocols
/// (clipboard managers, `wl-copy`).
#[derive(Clone)]
pub enum AnySource {
    Wl(WlDataSource),
    Wlr(crate::data_control::WlrSource),
    Ext(crate::data_control::ExtSource),
}

impl AnySource {
    pub fn is_alive(&self) -> bool {
        match self {
            AnySource::Wl(s) => s.is_alive(),
            AnySource::Wlr(s) => s.is_alive(),
            AnySource::Ext(s) => s.is_alive(),
        }
    }
    pub fn same(&self, other: &AnySource) -> bool {
        match (self, other) {
            (AnySource::Wl(a), AnySource::Wl(b)) => a.id() == b.id(),
            (AnySource::Wlr(a), AnySource::Wlr(b)) => a.id() == b.id(),
            (AnySource::Ext(a), AnySource::Ext(b)) => a.id() == b.id(),
            _ => false,
        }
    }
    /// Asks the owner to write `mime` into `fd`.
    pub fn send(&self, mime: String, fd: std::os::fd::BorrowedFd<'_>) {
        match self {
            AnySource::Wl(s) => s.send(mime, fd),
            AnySource::Wlr(s) => s.send(mime, fd),
            AnySource::Ext(s) => s.send(mime, fd),
        }
    }
    /// The selection moved on: the owner is told it is replaced.
    pub fn cancel(&self) {
        match self {
            AnySource::Wl(s) => s.cancelled(),
            AnySource::Wlr(s) => s.cancelled(),
            AnySource::Ext(s) => s.cancelled(),
        }
    }
    pub fn mimes(&self) -> Option<Vec<String>> {
        match self {
            AnySource::Wl(s) => s.data::<SourceData>().map(|d| d.0.lock().unwrap().clone()),
            AnySource::Wlr(s) => s.data::<crate::data_control::ControlSourceData>().map(|d| d.0.lock().unwrap().clone()),
            AnySource::Ext(s) => s.data::<crate::data_control::ControlSourceData>().map(|d| d.0.lock().unwrap().clone()),
        }
    }
}

pub enum OfferData {
    Source(AnySource),
    Data(Arc<ClipData>),
    /// an offer of a running drag
    Drag(WlDataSource, DragOffer),
}

/// Receiver side of a drag offer.
#[derive(Default)]
pub struct DragOffer {
    /// (actions the receiver supports, preferred action)
    actions: Mutex<(u32, u32)>,
    accepted: Mutex<Option<String>>,
    /// the drop happened / the receiver said it is done
    dropped: Mutex<bool>,
    finished: Mutex<bool>,
}

/// The running drag and drop (`State::drag`).
pub struct Drag {
    pub source: Option<WlDataSource>,
    pub icon: Option<WlSurface>,
    /// the surface under the pointer that receives enter/motion, and the offer it was given
    pub focus: Option<WlSurface>,
    pub offer: Option<WlDataOffer>,
    /// started by this touch point (None = by the pointer)
    pub touch: Option<i32>,
}

/// What an Android-owned selection offers, and the text types we accept from a client source (best first).
pub const TEXT_MIMES: [&str; 2] = ["text/plain;charset=utf-8", "text/plain"];
const EXPORT_MIMES: [&str; 5] = ["text/plain;charset=utf-8", "UTF8_STRING", "text/plain", "TEXT", "STRING"];
/// Larger text is not bridged in either direction; images may be bigger.
pub const MAX_BRIDGE: usize = 4 << 20;
pub const MAX_IMAGE: usize = 32 << 20;

impl GlobalDispatch<WlDataDeviceManager, ()> for State {
    fn bind(_: &mut Self, _: &DisplayHandle, _: &Client, res: New<WlDataDeviceManager>, _: &(), init: &mut DataInit<'_, Self>) {
        init.init(res, ());
    }
}

impl Dispatch<WlDataDeviceManager, ()> for State {
    fn request(state: &mut Self, _: &Client, _: &WlDataDeviceManager, req: wl_data_device_manager::Request, _: &(), _: &DisplayHandle, init: &mut DataInit<'_, Self>) {
        match req {
            wl_data_device_manager::Request::CreateDataSource { id } => {
                init.init(id, SourceData(Mutex::new(vec![]), Mutex::new(0)));
            }
            wl_data_device_manager::Request::GetDataDevice { id, .. } => {
                let dev = init.init(id, ());
                state.data_devices.push(dev.clone());
                // a device created while its client already has focus must learn the selection
                if state.seat.keyboard_focus().is_some_and(|f| f.client().map(|c| c.id()) == dev.client().map(|c| c.id())) {
                    state.send_selection(&dev);
                }
            }
            _ => {}
        }
    }
}

impl Dispatch<WlDataSource, SourceData> for State {
    fn request(_: &mut Self, _: &Client, source: &WlDataSource, req: wl_data_source::Request, data: &SourceData, _: &DisplayHandle, _: &mut DataInit<'_, Self>) {
        match req {
            wl_data_source::Request::Offer { mime_type } => data.0.lock().unwrap().push(mime_type),
            wl_data_source::Request::SetActions { dnd_actions } => {
                let bits = match dnd_actions {
                    wayland_server::WEnum::Value(v) => v.bits(),
                    wayland_server::WEnum::Unknown(v) => v,
                };
                if bits & !7 != 0 {
                    return source.post_error(wl_data_source::Error::InvalidActionMask, "invalid action mask");
                }
                *data.1.lock().unwrap() = bits;
            }
            _ => {}
        }
    }

    fn destroyed(state: &mut Self, _: wayland_server::backend::ClientId, source: &WlDataSource, _: &SourceData) {
        if state.drag.as_ref().is_some_and(|d| d.source.as_ref().is_some_and(|s| s.id() == source.id())) {
            state.drag_cancel();
        }
        if matches!(&state.selection, Some(Selection::Client(AnySource::Wl(s))) if s.id() == source.id()) {
            state.selection = None;
            state.selection_changed();
        }
    }
}

impl Dispatch<WlDataDevice, ()> for State {
    fn request(state: &mut Self, _: &Client, _: &WlDataDevice, req: wl_data_device::Request, _: &(), _: &DisplayHandle, _: &mut DataInit<'_, Self>) {
        match req {
            wl_data_device::Request::SetSelection { source, .. } => {
                let new = source.map(AnySource::Wl);
                state.set_client_selection(new);
            }
            wl_data_device::Request::StartDrag { source, origin, icon, .. } => state.dnd_start(source, origin, icon),
            _ => {}
        }
    }
}

impl Dispatch<WlDataOffer, OfferData> for State {
    fn request(state: &mut Self, _: &Client, offer: &WlDataOffer, req: wl_data_offer::Request, data: &OfferData, _: &DisplayHandle, _: &mut DataInit<'_, Self>) {
        match req {
            wl_data_offer::Request::Receive { mime_type, fd } => match data {
                OfferData::Source(src) if src.is_alive() => src.send(mime_type, fd.as_fd()),
                OfferData::Drag(src, _) if src.is_alive() => src.send(mime_type, fd.as_fd()),
                OfferData::Source(_) | OfferData::Drag(..) => {}
                // the text is ours: write it from a short-lived thread, the reader may be slow
                OfferData::Data(data) => {
                    if let Some(bytes) = data.get(&mime_type) {
                        std::thread::spawn(move || {
                            let _ = std::io::Write::write_all(&mut std::fs::File::from(fd), &bytes);
                        });
                    }
                }
            },
            wl_data_offer::Request::Accept { mime_type, .. } => {
                if let OfferData::Drag(src, d) = data {
                    *d.accepted.lock().unwrap() = mime_type.clone();
                    if src.is_alive() && src.version() >= 1 {
                        src.target(mime_type);
                    }
                }
            }
            wl_data_offer::Request::SetActions { dnd_actions, preferred_action } => {
                if let OfferData::Drag(src, d) = data {
                    let bits = |v: wayland_server::WEnum<_>| match v {
                        wayland_server::WEnum::Value(v) => wl_data_device_manager::DndAction::bits(&v),
                        wayland_server::WEnum::Unknown(u) => u,
                    };
                    let (a, p) = (bits(dnd_actions), bits(preferred_action));
                    if a & !7 != 0 || p.count_ones() > 1 || (p != 0 && a & p == 0) {
                        return offer.post_error(wl_data_offer::Error::InvalidAction, "invalid action");
                    }
                    *d.actions.lock().unwrap() = (a, p);
                    state.negotiate_drag_action(src, offer, d);
                }
            }
            wl_data_offer::Request::Finish => {
                if let OfferData::Drag(src, d) = data {
                    if !*d.dropped.lock().unwrap() || d.accepted.lock().unwrap().is_none() {
                        return offer.post_error(wl_data_offer::Error::InvalidFinish, "finish before a drop or without an accepted type");
                    }
                    *d.finished.lock().unwrap() = true;
                    if src.is_alive() && src.version() >= 3 {
                        src.dnd_finished();
                    }
                }
            }
            _ => {}
        }
    }

    fn destroyed(_: &mut Self, _: wayland_server::backend::ClientId, _: &WlDataOffer, data: &OfferData) {
        // the receiver let go of a dropped offer without finishing it: the transfer failed
        if let OfferData::Drag(src, d) = data {
            if *d.dropped.lock().unwrap() && !*d.finished.lock().unwrap() && src.is_alive() {
                src.cancelled();
            }
        }
    }
}

impl State {
    /// Sends the current selection (or none) to one device.
    pub fn send_selection(&mut self, dev: &WlDataDevice) {
        let Some(client) = dev.client() else { return dev.selection(None) };
        let (mimes, data) = match &self.selection {
            Some(Selection::Client(src)) => match src.mimes() {
                Some(m) => (m, OfferData::Source(src.clone())),
                None => return dev.selection(None),
            },
            Some(Selection::Data(d)) => (d.mimes(), OfferData::Data(d.clone())),
            None => return dev.selection(None),
        };
        match client.create_resource::<WlDataOffer, OfferData, State>(&self.dh, dev.version(), data) {
            Ok(offer) => {
                dev.data_offer(&offer);
                for m in mimes {
                    offer.offer(m);
                }
                dev.selection(Some(&offer));
            }
            Err(_) => dev.selection(None),
        }
    }

    /// The selection changed: tell the devices of the client that has keyboard focus.
    pub fn broadcast_selection(&mut self) {
        let Some(focus) = self.seat.keyboard_focus().and_then(|f| f.client()).map(|c| c.id()) else { return };
        self.data_devices.retain(|d| d.is_alive());
        for dev in self.data_devices.clone() {
            if dev.client().map(|c| c.id()) == Some(focus.clone()) {
                self.send_selection(&dev);
            }
        }
    }

    /// Android's clipboard changed: its text becomes the selection (the previous client source is cancelled).
    pub fn set_android_text(&mut self, text: String) {
        self.set_android_data(vec![("text/plain".to_string(), text.into_bytes())]);
    }

    /// Android's clipboard changed: its items (text, html, images) become the selection; too big or unchanged content is ignored.
    pub fn set_android_data(&mut self, items: Vec<(String, Vec<u8>)>) {
        let too_big = items.iter().any(|(m, b)| b.len() > if m.starts_with("image/") { MAX_IMAGE } else { MAX_BRIDGE });
        if items.is_empty() || too_big {
            return;
        }
        let data = ClipData::from_android(items);
        if matches!(&self.selection, Some(Selection::Data(d)) if **d == data) {
            return;
        }
        if let Some(Selection::Client(old)) = self.selection.take() {
            old.cancel();
        }
        self.selection = Some(Selection::Data(Arc::new(data)));
        self.selection_changed();
    }

    /// A client (a wl_data_device or a data-control device) becomes the owner of the selection, or clears it (None).
    pub fn set_client_selection(&mut self, new: Option<AnySource>) {
        if let Some(Selection::Client(old)) = self.selection.take() {
            if new.as_ref().is_none_or(|n| !n.same(&old)) {
                old.cancel();
            }
        }
        self.selection = new.map(Selection::Client);
        self.selection_changed();
        self.export_selection();
    }

    /// The selection changed: the focused client's devices and every data-control device learn it.
    pub fn selection_changed(&mut self) {
        self.broadcast_selection();
        self.broadcast_control_selection();
    }

    /// A client now owns the selection: read its text (if it offers any) and hand it to `clipboard_out` (Android).
    /// The client answers through its own connection, so the read happens on a thread with a timeout.
    pub fn export_selection(&mut self) {
        if let (Some(out), Some(Selection::Client(src))) = (self.clipboard_data_out.clone(), &self.selection) {
            return export_data(src, out);
        }
        let (Some(out), Some(Selection::Client(src))) = (self.clipboard_out.clone(), &self.selection) else { return };
        let Some(mimes) = src.mimes() else { return };
        let Some(mime) = EXPORT_MIMES.iter().find(|m| mimes.iter().any(|x| x == *m)) else { return };
        let mut fds = [0i32; 2];
        if unsafe { libc::pipe2(fds.as_mut_ptr(), libc::O_CLOEXEC) } != 0 {
            return;
        }
        let (r, w) = unsafe { (std::os::fd::OwnedFd::from_raw_fd(fds[0]), std::os::fd::OwnedFd::from_raw_fd(fds[1])) };
        src.send(mime.to_string(), w.as_fd());
        drop(w); // only the client holds the write end now: EOF means it is done
        std::thread::spawn(move || {
            if let Some(text) = read_all(r, std::time::Duration::from_secs(2)) {
                out(text);
            }
        });
    }
}

/// Reads a pipe to EOF, at most `limit` bytes and `timeout` long. `None` when it is too big or too slow.
fn read_bytes(fd: std::os::fd::OwnedFd, timeout: std::time::Duration, limit: usize) -> Option<Vec<u8>> {
    use std::os::fd::AsRawFd;
    let end = std::time::Instant::now() + timeout;
    let mut buf = Vec::new();
    let mut chunk = [0u8; 65536];
    loop {
        let left = end.checked_duration_since(std::time::Instant::now())?;
        let mut p = libc::pollfd { fd: fd.as_raw_fd(), events: libc::POLLIN, revents: 0 };
        if unsafe { libc::poll(&mut p, 1, left.as_millis() as i32) } <= 0 {
            return None;
        }
        let n = unsafe { libc::read(fd.as_raw_fd(), chunk.as_mut_ptr().cast(), chunk.len()) };
        if n < 0 {
            return None;
        }
        if n == 0 {
            break;
        }
        buf.extend_from_slice(&chunk[..n as usize]);
        if buf.len() > limit {
            return None;
        }
    }
    Some(buf)
}

/// Text: UTF-8 only.
fn read_all(fd: std::os::fd::OwnedFd, timeout: std::time::Duration) -> Option<String> {
    String::from_utf8(read_bytes(fd, timeout, MAX_BRIDGE)?).ok()
}

// ---- drag and drop -----------------------------------------------------------------------------------------------------------

use wayland_server::protocol::wl_data_device_manager::DndAction;

impl State {
    fn devices_of(&mut self, s: &WlSurface) -> Vec<WlDataDevice> {
        self.data_devices.retain(|d| d.is_alive());
        self.data_devices.iter().filter(|d| crate::seat::same_client(*d, s)).cloned().collect()
    }

    /// `wl_data_device.start_drag`: valid while the button (or the touch point) that started it is down over `origin`.
    pub(crate) fn dnd_start(&mut self, source: Option<WlDataSource>, origin: WlSurface, icon: Option<WlSurface>) {
        let touch = self.seat_touch_for(&origin);
        let by_pointer = self.seat_buttons_down() > 0 && self.seat_pointer_focus().is_some_and(|f| crate::seat::same_client(&f, &origin));
        if self.drag.is_some() || (!by_pointer && touch.is_none()) {
            if let Some(s) = source {
                s.cancelled();
            }
            return;
        }
        if by_pointer {
            self.seat_clear_pointer_focus();
        } else if let Some(id) = touch {
            self.seat_cancel_touch(id);
        }
        self.drag = Some(Drag { source, icon, focus: None, offer: None, touch: if by_pointer { None } else { touch } });
        let (x, y) = self.seat.pos;
        self.drag_motion(0, x, y);
        self.dirty = true;
    }

    /// The pointer or touch point moved: enter/leave/motion for the client under it.
    pub(crate) fn drag_motion(&mut self, time: u32, x: f64, y: f64) {
        self.seat.pos = (x, y);
        self.dirty = true;
        let hit = self.surface_at(x, y);
        let focus = self.drag.as_ref().and_then(|d| d.focus.clone());
        let new_focus = hit.as_ref().map(|h| h.0.clone());
        if new_focus != focus {
            self.drag_leave();
            if let Some((s, lx, ly)) = &hit {
                self.drag_enter(s, *lx, *ly);
            }
        }
        if let Some((s, lx, ly)) = hit {
            for dev in self.devices_of(&s) {
                dev.motion(time, lx, ly);
            }
        }
    }

    fn drag_enter(&mut self, s: &WlSurface, lx: f64, ly: f64) {
        let Some(d) = self.drag.as_ref() else { return };
        let source = d.source.clone();
        let mimes = source.as_ref().and_then(|src| src.data::<SourceData>().map(|d| d.0.lock().unwrap().clone())).unwrap_or_default();
        let src_actions = source.as_ref().and_then(|src| src.data::<SourceData>().map(|d| *d.1.lock().unwrap())).unwrap_or(0);
        // a drag without a source only goes to its own client (the protocol's "internal drag")
        let own = self.drag.as_ref().is_some_and(|_| source.is_none());
        let serial = self.next_serial();
        let mut first_offer = None;
        for dev in self.devices_of(s) {
            if own && first_offer.is_some() {
                break;
            }
            let offer = match (&source, dev.client()) {
                (Some(src), Some(client)) => client.create_resource::<WlDataOffer, OfferData, State>(&self.dh, dev.version(), OfferData::Drag(src.clone(), DragOffer::default())).ok(),
                _ => None,
            };
            if let Some(o) = &offer {
                dev.data_offer(o);
                for m in &mimes {
                    o.offer(m.clone());
                }
                if o.version() >= 3 {
                    o.source_actions(DndAction::from_bits_truncate(src_actions));
                }
            }
            dev.enter(serial, s, lx, ly, offer.as_ref());
            if first_offer.is_none() {
                first_offer = offer;
            }
        }
        if let Some(d) = self.drag.as_mut() {
            d.focus = Some(s.clone());
            d.offer = first_offer;
        }
    }

    fn drag_leave(&mut self) {
        let Some(d) = self.drag.as_mut() else { return };
        let Some(f) = d.focus.take() else { return };
        d.offer = None;
        for dev in self.devices_of(&f) {
            dev.leave();
        }
        // the source learns that nobody accepts any more
        if let Some(src) = self.drag.as_ref().and_then(|d| d.source.clone()).filter(|s| s.is_alive()) {
            src.target(None);
            if src.version() >= 3 {
                src.action(DndAction::None);
            }
        }
    }

    /// The receiver's and the source's action sets give the action; both are told (`wl_data_source.action`, `wl_data_offer.action`).
    pub(crate) fn negotiate_drag_action(&mut self, src: &WlDataSource, offer: &WlDataOffer, d: &DragOffer) {
        if src.version() < 3 || !src.is_alive() {
            return;
        }
        let src_actions = src.data::<SourceData>().map(|s| *s.1.lock().unwrap()).unwrap_or(0);
        let (recv, preferred) = *d.actions.lock().unwrap();
        let common = src_actions & recv;
        let chosen = if preferred != 0 && common & preferred != 0 {
            preferred
        } else {
            // copy, then move, then ask
            [1u32, 2, 4].into_iter().find(|b| common & b != 0).unwrap_or(0)
        };
        let action = DndAction::from_bits_truncate(chosen);
        src.action(action);
        if offer.version() >= 3 {
            offer.action(action);
        }
    }

    /// The button (or touch point) was released: drop on the client under it when it accepted a type and an action, else cancel.
    pub(crate) fn drag_drop(&mut self) {
        let Some(drag) = self.drag.take() else { return };
        self.dirty = true;
        let source = drag.source.clone();
        let accepted = drag.offer.as_ref().and_then(|o| match o.data::<OfferData>() {
            Some(OfferData::Drag(_, d)) => {
                let ok = d.accepted.lock().unwrap().is_some() && (source.as_ref().is_none_or(|s| s.version() < 3) || {
                    let (a, p) = *d.actions.lock().unwrap();
                    let src_actions = source.as_ref().and_then(|s| s.data::<SourceData>().map(|s| *s.1.lock().unwrap())).unwrap_or(0);
                    (a & src_actions != 0) || (p != 0 && p & src_actions != 0)
                });
                if ok {
                    *d.dropped.lock().unwrap() = true;
                }
                Some(ok)
            }
            _ => None,
        });
        match (drag.focus.clone(), accepted) {
            (Some(f), Some(true)) => {
                for dev in self.devices_of(&f) {
                    dev.drop();
                }
                if let Some(src) = source.filter(|s| s.is_alive() && s.version() >= 3) {
                    src.dnd_drop_performed();
                }
                // after the drop the offer stays alive until `finish`; the pointer goes back to normal
            }
            (focus, _) => {
                if let Some(f) = focus {
                    for dev in self.devices_of(&f) {
                        dev.leave();
                    }
                }
                if let Some(src) = source.filter(|s| s.is_alive()) {
                    src.cancelled();
                }
            }
        }
        self.drag_finished_pointer();
    }

    /// The drag is over without a drop (the source went away, the client disconnected).
    pub(crate) fn drag_cancel(&mut self) {
        if self.drag.is_none() {
            return;
        }
        self.drag_leave();
        if let Some(d) = self.drag.take() {
            if let Some(src) = d.source.filter(|s| s.is_alive()) {
                src.cancelled();
            }
        }
        self.dirty = true;
        self.drag_finished_pointer();
    }

    /// Ordinary pointer delivery resumes: the client under the pointer gets its enter.
    fn drag_finished_pointer(&mut self) {
        let (x, y) = self.seat.pos;
        let t = self.start.elapsed().as_millis() as u32;
        self.pointer_motion(t, x, y);
    }
}

/// Reads the text, html and image types of a client's selection (those it offers) and hands them to Android together.
/// The client answers through its own connection, so the reads happen on a thread, each with a timeout and a size limit.
fn export_data(src: &AnySource, out: Arc<dyn Fn(Vec<(String, Vec<u8>)>) + Send + Sync>) {
    let Some(mimes) = src.mimes() else { return };
    let mut wanted: Vec<(&'static str, String, usize)> = Vec::new(); // (Android type, the client's type, limit)
    if let Some(m) = EXPORT_MIMES.iter().find(|m| mimes.iter().any(|x| x == *m)) {
        wanted.push(("text/plain", m.to_string(), MAX_BRIDGE));
    }
    for (android, wl, limit) in [("text/html", "text/html", MAX_BRIDGE), ("image/png", "image/png", MAX_IMAGE)] {
        if mimes.iter().any(|x| x == wl) {
            wanted.push((android, wl.to_string(), limit));
        }
    }
    if wanted.is_empty() {
        return;
    }
    let mut pending = Vec::new();
    for (android, wl, limit) in wanted {
        let mut fds = [0i32; 2];
        if unsafe { libc::pipe2(fds.as_mut_ptr(), libc::O_CLOEXEC) } != 0 {
            return;
        }
        let (r, w) = unsafe { (std::os::fd::OwnedFd::from_raw_fd(fds[0]), std::os::fd::OwnedFd::from_raw_fd(fds[1])) };
        src.send(wl, w.as_fd());
        drop(w);
        pending.push((android, r, limit));
    }
    std::thread::spawn(move || {
        let mut items = Vec::new();
        for (android, fd, limit) in pending {
            if let Some(bytes) = read_bytes(fd, std::time::Duration::from_secs(if limit > MAX_BRIDGE { 8 } else { 2 }), limit) {
                if android == "text/plain" && String::from_utf8(bytes.clone()).is_err() {
                    continue;
                }
                items.push((android.to_string(), bytes));
            }
        }
        if !items.is_empty() {
            out(items);
        }
    });
}
