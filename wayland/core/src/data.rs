//! wl_data_device_manager: the clipboard (selection) between Wayland clients. Drag and drop is not supported:
//! `start_drag` just cancels the source. The compositor never reads the data itself, it only forwards `receive`
//! requests to the source. No bridge to the Android clipboard yet.

use crate::state::State;
use std::os::fd::AsFd;
use std::sync::Mutex;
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
pub struct OfferData(WlDataSource);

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
        if state.selection.as_ref().is_some_and(|s| s.id() == source.id()) {
            state.selection = None;
            state.broadcast_selection();
        }
    }
}

impl Dispatch<WlDataDevice, ()> for State {
    fn request(state: &mut Self, _: &Client, _: &WlDataDevice, req: wl_data_device::Request, _: &(), _: &DisplayHandle, _: &mut DataInit<'_, Self>) {
        match req {
            wl_data_device::Request::SetSelection { source, .. } => {
                if let Some(old) = state.selection.take() {
                    if Some(&old) != source.as_ref() {
                        old.cancelled();
                    }
                }
                state.selection = source;
                state.broadcast_selection();
            }
            wl_data_device::Request::StartDrag { source: Some(s), .. } => s.cancelled(),
            _ => {}
        }
    }
}

impl Dispatch<WlDataOffer, OfferData> for State {
    fn request(_: &mut Self, _: &Client, _: &WlDataOffer, req: wl_data_offer::Request, data: &OfferData, _: &DisplayHandle, _: &mut DataInit<'_, Self>) {
        if let wl_data_offer::Request::Receive { mime_type, fd } = req {
            if data.0.is_alive() {
                data.0.send(mime_type, fd.as_fd());
            }
        }
    }
}

impl State {
    /// Sends the current selection (or none) to one device.
    pub fn send_selection(&mut self, dev: &WlDataDevice) {
        let (Some(src), Some(client)) = (self.selection.clone(), dev.client()) else { return dev.selection(None) };
        let Some(mimes) = src.data::<SourceData>().map(|d| d.0.lock().unwrap().clone()) else { return dev.selection(None) };
        match client.create_resource::<WlDataOffer, OfferData, State>(&self.dh, dev.version(), OfferData(src)) {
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
}
