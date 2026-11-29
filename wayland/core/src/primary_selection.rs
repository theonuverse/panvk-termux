//! zwp_primary_selection_device_manager_v1: the "select to copy, middle click to paste" selection between Wayland clients.
//! Same shape as the clipboard in data.rs, a separate slot; there is no Android counterpart.

use crate::state::State;
use std::os::fd::AsFd;
use std::sync::Mutex;
use wayland_protocols::wp::primary_selection::zv1::server::{
    zwp_primary_selection_device_manager_v1::{self, ZwpPrimarySelectionDeviceManagerV1},
    zwp_primary_selection_device_v1::{self, ZwpPrimarySelectionDeviceV1},
    zwp_primary_selection_offer_v1::{self, ZwpPrimarySelectionOfferV1},
    zwp_primary_selection_source_v1::{self, ZwpPrimarySelectionSourceV1},
};
use wayland_server::{Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New, Resource};

pub fn init(dh: &DisplayHandle) {
    dh.create_global::<State, ZwpPrimarySelectionDeviceManagerV1, ()>(1, ());
}

pub struct SourceData(Mutex<Vec<String>>);

impl GlobalDispatch<ZwpPrimarySelectionDeviceManagerV1, ()> for State {
    fn bind(_: &mut Self, _: &DisplayHandle, _: &Client, res: New<ZwpPrimarySelectionDeviceManagerV1>, _: &(), init: &mut DataInit<'_, Self>) {
        init.init(res, ());
    }
}

impl Dispatch<ZwpPrimarySelectionDeviceManagerV1, ()> for State {
    fn request(state: &mut Self, _: &Client, _: &ZwpPrimarySelectionDeviceManagerV1, req: zwp_primary_selection_device_manager_v1::Request, _: &(), _: &DisplayHandle, init: &mut DataInit<'_, Self>) {
        match req {
            zwp_primary_selection_device_manager_v1::Request::CreateSource { id } => {
                init.init(id, SourceData(Mutex::new(vec![])));
            }
            zwp_primary_selection_device_manager_v1::Request::GetDevice { id, .. } => {
                let dev = init.init(id, ());
                state.primary_devices.push(dev.clone());
                if state.seat.keyboard_focus().is_some_and(|f| f.client().map(|c| c.id()) == dev.client().map(|c| c.id())) {
                    state.send_primary(&dev);
                }
            }
            _ => {}
        }
    }
}

impl Dispatch<ZwpPrimarySelectionSourceV1, SourceData> for State {
    fn request(_: &mut Self, _: &Client, _: &ZwpPrimarySelectionSourceV1, req: zwp_primary_selection_source_v1::Request, data: &SourceData, _: &DisplayHandle, _: &mut DataInit<'_, Self>) {
        if let zwp_primary_selection_source_v1::Request::Offer { mime_type } = req {
            data.0.lock().unwrap().push(mime_type);
        }
    }

    fn destroyed(state: &mut Self, _: wayland_server::backend::ClientId, source: &ZwpPrimarySelectionSourceV1, _: &SourceData) {
        if state.primary.as_ref().is_some_and(|s| s.id() == source.id()) {
            state.primary = None;
            state.broadcast_primary();
        }
    }
}

impl Dispatch<ZwpPrimarySelectionDeviceV1, ()> for State {
    fn request(state: &mut Self, _: &Client, _: &ZwpPrimarySelectionDeviceV1, req: zwp_primary_selection_device_v1::Request, _: &(), _: &DisplayHandle, _: &mut DataInit<'_, Self>) {
        if let zwp_primary_selection_device_v1::Request::SetSelection { source, .. } = req {
            if let Some(old) = state.primary.take() {
                if Some(&old) != source.as_ref() {
                    old.cancelled();
                }
            }
            state.primary = source;
            state.broadcast_primary();
        }
    }
}

impl Dispatch<ZwpPrimarySelectionOfferV1, ZwpPrimarySelectionSourceV1> for State {
    fn request(_: &mut Self, _: &Client, _: &ZwpPrimarySelectionOfferV1, req: zwp_primary_selection_offer_v1::Request, source: &ZwpPrimarySelectionSourceV1, _: &DisplayHandle, _: &mut DataInit<'_, Self>) {
        if let zwp_primary_selection_offer_v1::Request::Receive { mime_type, fd } = req {
            if source.is_alive() {
                source.send(mime_type, fd.as_fd());
            }
        }
    }
}

impl State {
    fn send_primary(&mut self, dev: &ZwpPrimarySelectionDeviceV1) {
        let Some(client) = dev.client() else { return dev.selection(None) };
        let Some(src) = self.primary.clone().filter(|s| s.is_alive()) else { return dev.selection(None) };
        let mimes = src.data::<SourceData>().map(|d| d.0.lock().unwrap().clone()).unwrap_or_default();
        match client.create_resource::<ZwpPrimarySelectionOfferV1, ZwpPrimarySelectionSourceV1, State>(&self.dh, dev.version(), src) {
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

    /// The primary selection changed or the focus moved: the devices of the client with keyboard focus hear it.
    pub fn broadcast_primary(&mut self) {
        let Some(focus) = self.seat.keyboard_focus().and_then(|f| f.client()).map(|c| c.id()) else { return };
        self.primary_devices.retain(|d| d.is_alive());
        for dev in self.primary_devices.clone() {
            if dev.client().map(|c| c.id()) == Some(focus.clone()) {
                self.send_primary(&dev);
            }
        }
    }
}
