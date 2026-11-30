//! zwp_tablet_manager_v2: the phone's stylus as a drawing tablet (pressure, tilt, eraser end, barrel buttons) for clients that bind
//! a tablet seat (Krita, GIMP, Xournal++). A client without tablet support gets the stylus as a mouse instead: hovering moves the
//! pointer, touching presses the left button, the first barrel button is the right button.
//!
//! The app sends `Input::Stylus` (phase: hover/in, down, move, up, out). Positions are output pixels.

use crate::seat::same_client;
use crate::state::State;
use wayland_protocols::wp::tablet::zv2::server::{
    zwp_tablet_manager_v2::{self, ZwpTabletManagerV2},
    zwp_tablet_seat_v2::ZwpTabletSeatV2,
    zwp_tablet_tool_v2::{self, Capability, Type as ToolType, ZwpTabletToolV2},
    zwp_tablet_v2::{self, ZwpTabletV2},
};
use wayland_server::protocol::wl_surface::WlSurface;
use wayland_server::{Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New, Resource};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    /// the tool is near the screen (hover) or moves while hovering
    Hover,
    Down,
    Move,
    Up,
    /// the tool left the screen
    Out,
}

#[derive(Debug, Clone)]
pub struct Stylus {
    pub eraser: bool,
    pub phase: Phase,
    pub x: f64,
    pub y: f64,
    /// 0.0 ..= 1.0
    pub pressure: f64,
    /// degrees, -90 ..= 90
    pub tilt_x: f64,
    pub tilt_y: f64,
    /// barrel buttons: bit 0 = first (BTN_STYLUS), bit 1 = second (BTN_STYLUS2)
    pub buttons: u32,
}

/// What one client got from a tablet seat binding.
pub struct TabletSeatObjs {
    pub seat: ZwpTabletSeatV2,
    pub tablet: ZwpTabletV2,
    pub pen: ZwpTabletToolV2,
    pub eraser: ZwpTabletToolV2,
}

#[derive(Default)]
pub struct TabletState {
    pub seats: Vec<TabletSeatObjs>,
    /// the tool currently near the screen with the surface it entered (None = it acts as a mouse)
    active: Option<(bool, Option<WlSurface>)>,
    down: bool,
    buttons: u32,
}

pub fn init(dh: &DisplayHandle) {
    dh.create_global::<State, ZwpTabletManagerV2, ()>(2, ());
}

impl GlobalDispatch<ZwpTabletManagerV2, ()> for State {
    fn bind(_: &mut Self, _: &DisplayHandle, _: &Client, res: New<ZwpTabletManagerV2>, _: &(), init: &mut DataInit<'_, Self>) {
        init.init(res, ());
    }
}

impl Dispatch<ZwpTabletManagerV2, ()> for State {
    fn request(state: &mut Self, client: &Client, _: &ZwpTabletManagerV2, req: zwp_tablet_manager_v2::Request, _: &(), dh: &DisplayHandle, init: &mut DataInit<'_, Self>) {
        if let zwp_tablet_manager_v2::Request::GetTabletSeat { tablet_seat, .. } = req {
            let seat = init.init(tablet_seat, ());
            let v = seat.version();
            let (Ok(tablet), Ok(pen), Ok(eraser)) = (
                client.create_resource::<ZwpTabletV2, (), State>(dh, v, ()),
                client.create_resource::<ZwpTabletToolV2, (), State>(dh, v, ()),
                client.create_resource::<ZwpTabletToolV2, (), State>(dh, v, ()),
            ) else {
                return;
            };
            seat.tablet_added(&tablet);
            tablet.name("Android stylus".into());
            tablet.id(0, 0);
            tablet.path("android:stylus".into());
            tablet.done();
            for (tool, ty) in [(&pen, ToolType::Pen), (&eraser, ToolType::Eraser)] {
                seat.tool_added(tool);
                tool._type(ty);
                tool.hardware_serial(0, if ty == ToolType::Pen { 1 } else { 2 });
                tool.capability(Capability::Pressure);
                tool.capability(Capability::Tilt);
                tool.done();
            }
            state.tablet.seats.retain(|s| s.seat.is_alive());
            state.tablet.seats.push(TabletSeatObjs { seat, tablet, pen, eraser });
        }
    }
}

impl Dispatch<ZwpTabletSeatV2, ()> for State {
    fn request(_: &mut Self, _: &Client, _: &ZwpTabletSeatV2, _: wayland_protocols::wp::tablet::zv2::server::zwp_tablet_seat_v2::Request, _: &(), _: &DisplayHandle, _: &mut DataInit<'_, Self>) {}
}
impl Dispatch<ZwpTabletV2, ()> for State {
    fn request(_: &mut Self, _: &Client, _: &ZwpTabletV2, _: zwp_tablet_v2::Request, _: &(), _: &DisplayHandle, _: &mut DataInit<'_, Self>) {}
}
impl Dispatch<ZwpTabletToolV2, ()> for State {
    fn request(_: &mut Self, _: &Client, _: &ZwpTabletToolV2, _: zwp_tablet_tool_v2::Request, _: &(), _: &DisplayHandle, _: &mut DataInit<'_, Self>) {}
}

const BTN_LEFT: u32 = 0x110;
const BTN_RIGHT: u32 = 0x111;
const BTN_STYLUS: u32 = 0x14b;
const BTN_STYLUS2: u32 = 0x14c;

impl State {
    pub(crate) fn stylus(&mut self, time: u32, s: Stylus) {
        let k = self.scale_f();
        let (x, y) = (s.x / k, s.y / k);
        self.tablet.seats.retain(|t| t.seat.is_alive());
        // the client under the tool; one with a tablet seat gets tablet events, the rest a mouse
        let hit = self.surface_at(x, y);
        let tablet_client = hit.as_ref().filter(|(surf, _, _)| self.tablet.seats.iter().any(|t| same_client(&t.seat, surf))).map(|(surf, _, _)| surf.clone());
        match (&tablet_client, s.phase) {
            (None, _) => self.stylus_as_mouse(time, &s, x, y),
            (Some(surface), phase) => self.stylus_as_tablet(time, &s, surface.clone(), hit.map(|h| (h.1, h.2)).unwrap_or((0.0, 0.0)), phase),
        }
    }

    fn stylus_as_mouse(&mut self, time: u32, s: &Stylus, x: f64, y: f64) {
        // a tablet-client tool that moved over a mouse-only surface leaves proximity first
        self.stylus_leave(time);
        match s.phase {
            Phase::Out => {
                if self.tablet.down {
                    self.tablet.down = false;
                    self.pointer_button(time, BTN_LEFT, false);
                }
            }
            Phase::Hover | Phase::Move | Phase::Down | Phase::Up => {
                self.pointer_motion(time, x, y);
                let want_down = matches!(s.phase, Phase::Down) || (self.tablet.down && !matches!(s.phase, Phase::Up));
                if want_down != self.tablet.down {
                    self.tablet.down = want_down;
                    self.pointer_button(time, BTN_LEFT, want_down);
                }
                let right = s.buttons & 1 != 0;
                let was = self.tablet.buttons & 1 != 0;
                if right != was {
                    self.pointer_button(time, BTN_RIGHT, right);
                }
                self.tablet.buttons = s.buttons;
            }
        }
    }

    /// The active tablet tool leaves its surface (it moved elsewhere, or went away).
    fn stylus_leave(&mut self, time: u32) {
        let Some((eraser, Some(surface))) = self.tablet.active.take() else { return };
        for t in self.tablet.seats.iter().filter(|t| same_client(&t.seat, &surface)) {
            let tool = if eraser { &t.eraser } else { &t.pen };
            if self.tablet.down {
                tool.up();
            }
            tool.proximity_out();
            tool.frame(time);
        }
        self.tablet.down = false;
    }

    fn stylus_as_tablet(&mut self, time: u32, s: &Stylus, surface: WlSurface, local: (f64, f64), phase: Phase) {
        if phase == Phase::Out {
            return self.stylus_leave(time);
        }
        let changed = match &self.tablet.active {
            Some((e, Some(old))) => *e != s.eraser || *old != surface,
            _ => true,
        };
        if changed {
            self.stylus_leave(time);
            let serial = self.next_serial();
            for t in self.tablet.seats.iter().filter(|t| same_client(&t.seat, &surface)) {
                let tool = if s.eraser { &t.eraser } else { &t.pen };
                tool.proximity_in(serial, &t.tablet, &surface);
            }
            self.tablet.active = Some((s.eraser, Some(surface.clone())));
            self.tablet.buttons = 0;
        }
        if phase == Phase::Down && !self.tablet.down {
            // touching a window focuses it, like a click
            if self.toplevels.contains(&surface) {
                crate::seat::set_keyboard_focus(self, Some(surface.clone()));
            }
        }
        let serial = self.next_serial();
        let pressed = self.tablet.down;
        let mut new_down = pressed;
        if phase == Phase::Down {
            new_down = true;
        } else if phase == Phase::Up {
            new_down = false;
        }
        let button_serial = self.next_serial();
        let old_buttons = self.tablet.buttons;
        for t in self.tablet.seats.iter().filter(|t| same_client(&t.seat, &surface)) {
            let tool = if s.eraser { &t.eraser } else { &t.pen };
            tool.motion(local.0, local.1);
            tool.pressure((s.pressure.clamp(0.0, 1.0) * 65535.0) as u32);
            tool.tilt(s.tilt_x, s.tilt_y);
            if new_down && !pressed {
                tool.down(serial);
            } else if !new_down && pressed {
                tool.up();
            }
            for (bit, code) in [(1u32, BTN_STYLUS), (2, BTN_STYLUS2)] {
                if (s.buttons ^ old_buttons) & bit != 0 {
                    tool.button(button_serial, code, if s.buttons & bit != 0 { zwp_tablet_tool_v2::ButtonState::Pressed } else { zwp_tablet_tool_v2::ButtonState::Released });
                }
            }
            tool.frame(time);
        }
        self.tablet.down = new_down;
        self.tablet.buttons = s.buttons;
    }
}
