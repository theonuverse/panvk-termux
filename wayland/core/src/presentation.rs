//! wp_presentation (presentation-time). A feedback request belongs to the next content commit of its surface:
//! `presented` when the frame that shows it is drawn (also for a commit without a new buffer: it is still a content
//! update), `discarded` when a new buffer replaces it first, the surface goes away or nothing is drawn (background).
//! Shortcut: the timestamp is the moment the frame is submitted (CLOCK_MONOTONIC), not the true display time, and the
//! refresh period is reported as unknown (0).

use crate::compositor::SurfaceData;
use crate::state::State;
use wayland_protocols::wp::presentation_time::server::{
    wp_presentation::{self, WpPresentation},
    wp_presentation_feedback::{self, Kind, WpPresentationFeedback},
};
use wayland_server::{Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New, Resource};

pub fn init(dh: &DisplayHandle) {
    dh.create_global::<State, WpPresentation, ()>(1, ());
}

impl GlobalDispatch<WpPresentation, ()> for State {
    fn bind(_: &mut Self, _: &DisplayHandle, _: &Client, res: New<WpPresentation>, _: &(), init: &mut DataInit<'_, Self>) {
        let p = init.init(res, ());
        p.clock_id(libc::CLOCK_MONOTONIC as u32);
    }
}

impl Dispatch<WpPresentation, ()> for State {
    fn request(_: &mut Self, _: &Client, _: &WpPresentation, req: wp_presentation::Request, _: &(), _: &DisplayHandle, init: &mut DataInit<'_, Self>) {
        if let wp_presentation::Request::Feedback { surface, callback } = req {
            let fb = init.init(callback, ());
            surface.data::<SurfaceData>().unwrap().0.lock().unwrap().fb_requested.push(fb);
        }
    }
}

impl Dispatch<WpPresentationFeedback, ()> for State {
    fn request(_: &mut Self, _: &Client, _: &WpPresentationFeedback, _: wp_presentation_feedback::Request, _: &(), _: &DisplayHandle, _: &mut DataInit<'_, Self>) {}
}

pub fn now_monotonic() -> (u64, u32) {
    let mut ts = libc::timespec { tv_sec: 0, tv_nsec: 0 };
    unsafe { libc::clock_gettime(libc::CLOCK_MONOTONIC, &mut ts) };
    (ts.tv_sec as u64, ts.tv_nsec as u32)
}

/// `refresh_ns` is the time between two refreshes of the display.
pub fn presented(fb: &WpPresentationFeedback, (sec, nsec): (u64, u32), refresh_ns: u32, seq: u64) {
    fb.presented((sec >> 32) as u32, sec as u32, nsec, refresh_ns, (seq >> 32) as u32, seq as u32, Kind::empty());
}

pub fn discard_all(list: Vec<WpPresentationFeedback>) {
    for fb in list {
        fb.discarded();
    }
}

impl State {
    /// A frame was submitted: everything it shows is presented now.
    pub fn send_presented(&mut self) {
        let now = now_monotonic();
        self.present_seq += 1;
        for p in self.scene() {
            let mut s = p.surface.data::<SurfaceData>().unwrap().0.lock().unwrap();
            if s.size.0 > 0 {
                for fb in std::mem::take(&mut s.fb_waiting) {
                    presented(&fb, now, (1_000_000_000_000u64 / self.output_refresh_mhz.max(1) as u64) as u32, self.present_seq);
                }
            }
        }
    }
}
