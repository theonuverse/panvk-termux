//! wl_data_device_manager: the clipboard (selection) between Wayland clients. Drag and drop is not supported:
//! `start_drag` just cancels the source. The compositor never reads the data itself, it only forwards `receive`
//! requests to the source. No bridge to the Android clipboard yet.

use crate::state::State;
use std::os::fd::{AsFd, FromRawFd};
use std::sync::{Arc, Mutex};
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

pub struct SourceData(Mutex<Vec<String>>);

/// The clipboard: a client's data source, or text that came from Android.
pub enum Selection {
    Client(WlDataSource),
    Text(Arc<String>),
}

pub enum OfferData {
    Source(WlDataSource),
    Text(Arc<String>),
}

/// What an Android-owned selection offers, and the text types we accept from a client source (best first).
pub const TEXT_MIMES: [&str; 2] = ["text/plain;charset=utf-8", "text/plain"];
const EXPORT_MIMES: [&str; 5] = ["text/plain;charset=utf-8", "UTF8_STRING", "text/plain", "TEXT", "STRING"];
/// Larger clipboards are not bridged in either direction.
pub const MAX_BRIDGE: usize = 1 << 20;

impl GlobalDispatch<WlDataDeviceManager, ()> for State {
    fn bind(_: &mut Self, _: &DisplayHandle, _: &Client, res: New<WlDataDeviceManager>, _: &(), init: &mut DataInit<'_, Self>) {
        init.init(res, ());
    }
}

impl Dispatch<WlDataDeviceManager, ()> for State {
    fn request(state: &mut Self, _: &Client, _: &WlDataDeviceManager, req: wl_data_device_manager::Request, _: &(), _: &DisplayHandle, init: &mut DataInit<'_, Self>) {
        match req {
            wl_data_device_manager::Request::CreateDataSource { id } => {
                init.init(id, SourceData(Mutex::new(vec![])));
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
    fn request(_: &mut Self, _: &Client, _: &WlDataSource, req: wl_data_source::Request, data: &SourceData, _: &DisplayHandle, _: &mut DataInit<'_, Self>) {
        if let wl_data_source::Request::Offer { mime_type } = req {
            data.0.lock().unwrap().push(mime_type);
        }
    }

    fn destroyed(state: &mut Self, _: wayland_server::backend::ClientId, source: &WlDataSource, _: &SourceData) {
        if matches!(&state.selection, Some(Selection::Client(s)) if s.id() == source.id()) {
            state.selection = None;
            state.broadcast_selection();
        }
    }
}

impl Dispatch<WlDataDevice, ()> for State {
    fn request(state: &mut Self, _: &Client, _: &WlDataDevice, req: wl_data_device::Request, _: &(), _: &DisplayHandle, _: &mut DataInit<'_, Self>) {
        match req {
            wl_data_device::Request::SetSelection { source, .. } => {
                if let Some(Selection::Client(old)) = state.selection.take() {
                    if Some(&old) != source.as_ref() {
                        old.cancelled();
                    }
                }
                state.selection = source.map(Selection::Client);
                state.broadcast_selection();
                state.export_selection();
            }
            wl_data_device::Request::StartDrag { source: Some(s), .. } => s.cancelled(),
            _ => {}
        }
    }
}

impl Dispatch<WlDataOffer, OfferData> for State {
    fn request(_: &mut Self, _: &Client, _: &WlDataOffer, req: wl_data_offer::Request, data: &OfferData, _: &DisplayHandle, _: &mut DataInit<'_, Self>) {
        if let wl_data_offer::Request::Receive { mime_type, fd } = req {
            match data {
                OfferData::Source(src) if src.is_alive() => src.send(mime_type, fd.as_fd()),
                OfferData::Source(_) => {}
                // the text is ours: write it from a short-lived thread, the reader may be slow
                OfferData::Text(text) => {
                    let text = text.clone();
                    std::thread::spawn(move || {
                        let _ = std::io::Write::write_all(&mut std::fs::File::from(fd), text.as_bytes());
                    });
                }
            }
        }
    }
}

impl State {
    /// Sends the current selection (or none) to one device.
    pub fn send_selection(&mut self, dev: &WlDataDevice) {
        let Some(client) = dev.client() else { return dev.selection(None) };
        let (mimes, data) = match &self.selection {
            Some(Selection::Client(src)) => match src.data::<SourceData>().map(|d| d.0.lock().unwrap().clone()) {
                Some(m) => (m, OfferData::Source(src.clone())),
                None => return dev.selection(None),
            },
            Some(Selection::Text(t)) => (TEXT_MIMES.iter().map(|m| m.to_string()).collect(), OfferData::Text(t.clone())),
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
        if text.len() > MAX_BRIDGE || matches!(&self.selection, Some(Selection::Text(t)) if **t == text) {
            return;
        }
        if let Some(Selection::Client(old)) = self.selection.take() {
            old.cancelled();
        }
        self.selection = Some(Selection::Text(Arc::new(text)));
        self.broadcast_selection();
    }

    /// A client now owns the selection: read its text (if it offers any) and hand it to `clipboard_out` (Android).
    /// The client answers through its own connection, so the read happens on a thread with a timeout.
    pub fn export_selection(&mut self) {
        let (Some(out), Some(Selection::Client(src))) = (self.clipboard_out.clone(), &self.selection) else { return };
        let Some(mimes) = src.data::<SourceData>().map(|d| d.0.lock().unwrap().clone()) else { return };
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

/// Reads a pipe to EOF, at most `MAX_BRIDGE` bytes and `timeout` long. `None` when it is too big, not UTF-8 text or too slow.
fn read_all(fd: std::os::fd::OwnedFd, timeout: std::time::Duration) -> Option<String> {
    use std::os::fd::AsRawFd;
    let end = std::time::Instant::now() + timeout;
    let mut buf = Vec::new();
    let mut chunk = [0u8; 8192];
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
        if buf.len() > MAX_BRIDGE {
            return None;
        }
    }
    String::from_utf8(buf).ok()
}
