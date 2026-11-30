//! zwlr_data_control_manager_v1 (v2) and ext_data_control_manager_v1: clipboard managers and `wl-copy`/`wl-paste` without focus.
//! A data-control device sees every selection change whatever has the keyboard focus, and can set the selection. Both protocols
//! are the same apart from names, so one macro makes both.
//!
//! The regular selection works in both directions; the primary selection is reported as empty and `set_primary_selection` is
//! accepted and ignored (the compositor's primary selection belongs to wl clients).

use crate::data::{AnySource, OfferData, Selection};
use crate::state::State;
use std::os::fd::AsFd;
use std::sync::{Arc, Mutex};
use wayland_server::{Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New, Resource};

/// mime types a data-control source offers
#[derive(Default)]
pub struct ControlSourceData(pub Mutex<Vec<String>>);

macro_rules! data_control {
    ($variant:ident, $source_alias:ident, $device_alias:ident, $mgr_mod:ident, $dev_mod:ident, $src_mod:ident, $off_mod:ident, $Mgr:ident, $Dev:ident, $Src:ident, $Off:ident, $krate:path, $version:expr) => {
        #[allow(non_snake_case)]
        mod $variant {
            use super::*;
            use $krate::{$mgr_mod::{self, $Mgr}, $dev_mod::{self, $Dev}, $src_mod::{self, $Src}, $off_mod::{self, $Off}};

            pub fn init(dh: &DisplayHandle) {
                dh.create_global::<State, $Mgr, ()>($version, ());
            }

            impl GlobalDispatch<$Mgr, ()> for State {
                fn bind(_: &mut Self, _: &DisplayHandle, _: &Client, res: New<$Mgr>, _: &(), init: &mut DataInit<'_, Self>) {
                    init.init(res, ());
                }
            }

            impl Dispatch<$Mgr, ()> for State {
                fn request(state: &mut Self, _: &Client, _: &$Mgr, req: $mgr_mod::Request, _: &(), _: &DisplayHandle, init: &mut DataInit<'_, Self>) {
                    match req {
                        $mgr_mod::Request::CreateDataSource { id } => {
                            init.init(id, ControlSourceData::default());
                        }
                        $mgr_mod::Request::GetDataDevice { id, .. } => {
                            let dev = init.init(id, ());
                            state.control_devices.push(super::ControlDevice::$variant(dev.clone()));
                            // a new device learns the current selection at once
                            state.send_control_selection(&super::ControlDevice::$variant(dev));
                        }
                        _ => {}
                    }
                }
            }

            impl Dispatch<$Src, ControlSourceData> for State {
                fn request(_: &mut Self, _: &Client, _: &$Src, req: $src_mod::Request, data: &ControlSourceData, _: &DisplayHandle, _: &mut DataInit<'_, Self>) {
                    if let $src_mod::Request::Offer { mime_type } = req {
                        data.0.lock().unwrap().push(mime_type);
                    }
                }
                fn destroyed(state: &mut Self, _: wayland_server::backend::ClientId, src: &$Src, _: &ControlSourceData) {
                    if matches!(&state.selection, Some(Selection::Client(AnySource::$variant(s))) if s.id() == src.id()) {
                        state.selection = None;
                        state.selection_changed();
                    }
                }
            }

            impl Dispatch<$Dev, ()> for State {
                fn request(state: &mut Self, _: &Client, _: &$Dev, req: $dev_mod::Request, _: &(), _: &DisplayHandle, _: &mut DataInit<'_, Self>) {
                    if let $dev_mod::Request::SetSelection { source } = req {
                        state.set_client_selection(source.map(AnySource::$variant));
                    }
                }
                fn destroyed(state: &mut State, _: wayland_server::backend::ClientId, dev: &$Dev, _: &()) {
                    state.control_devices.retain(|d| !matches!(d, super::ControlDevice::$variant(x) if x.id() == dev.id()));
                }
            }

            impl Dispatch<$Off, OfferData> for State {
                fn request(_: &mut Self, _: &Client, _: &$Off, req: $off_mod::Request, data: &OfferData, _: &DisplayHandle, _: &mut DataInit<'_, Self>) {
                    if let $off_mod::Request::Receive { mime_type, fd } = req {
                        match data {
                            OfferData::Source(src) if src.is_alive() => src.send(mime_type, fd.as_fd()),
                            OfferData::Data(data) => {
                                if let Some(bytes) = data.get(&mime_type) {
                                    std::thread::spawn(move || {
                                        let _ = std::io::Write::write_all(&mut std::fs::File::from(fd), &bytes);
                                    });
                                }
                            }
                            _ => {}
                        }
                    }
                }
            }

            pub type Source = $Src;
            pub type Device = $Dev;

            /// Sends the selection to one device: a fresh offer with the types, then `selection`; the primary selection is empty.
            pub fn send(state: &mut State, dev: &$Dev) {
                let Some(client) = dev.client() else { return };
                let (mimes, data) = match &state.selection {
                    Some(Selection::Client(src)) => match src.mimes() {
                        Some(m) => (m, OfferData::Source(src.clone())),
                        None => return dev.selection(None),
                    },
                    Some(Selection::Data(d)) => (d.mimes(), OfferData::Data(Arc::clone(d))),
                    None => return dev.selection(None),
                };
                match client.create_resource::<$Off, OfferData, State>(&state.dh, dev.version(), data) {
                    Ok(offer) => {
                        dev.data_offer(&offer);
                        for m in mimes {
                            offer.offer(m);
                        }
                        dev.selection(Some(&offer));
                    }
                    Err(_) => dev.selection(None),
                }
                dev.primary_selection(None);
            }
        }
        pub type $source_alias = $variant::Source;
        pub type $device_alias = $variant::Device;
    };
}

data_control!(Wlr, WlrSource, WlrDevice, zwlr_data_control_manager_v1, zwlr_data_control_device_v1, zwlr_data_control_source_v1, zwlr_data_control_offer_v1,
    ZwlrDataControlManagerV1, ZwlrDataControlDeviceV1, ZwlrDataControlSourceV1, ZwlrDataControlOfferV1, wayland_protocols_wlr::data_control::v1::server, 2);
data_control!(Ext, ExtSource, ExtDevice, ext_data_control_manager_v1, ext_data_control_device_v1, ext_data_control_source_v1, ext_data_control_offer_v1,
    ExtDataControlManagerV1, ExtDataControlDeviceV1, ExtDataControlSourceV1, ExtDataControlOfferV1, wayland_protocols::ext::data_control::v1::server, 1);

#[derive(Clone)]
pub enum ControlDevice {
    Wlr(WlrDevice),
    Ext(ExtDevice),
}

pub fn init(dh: &DisplayHandle) {
    Wlr::init(dh);
    Ext::init(dh);
}

impl State {
    pub(crate) fn send_control_selection(&mut self, dev: &ControlDevice) {
        match dev {
            ControlDevice::Wlr(d) => Wlr::send(self, d),
            ControlDevice::Ext(d) => Ext::send(self, d),
        }
    }

    /// Every data-control device is told the selection, focus or not.
    pub fn broadcast_control_selection(&mut self) {
        self.control_devices.retain(|d| match d {
            ControlDevice::Wlr(d) => d.is_alive(),
            ControlDevice::Ext(d) => d.is_alive(),
        });
        for dev in self.control_devices.clone() {
            self.send_control_selection(&dev);
        }
    }
}
