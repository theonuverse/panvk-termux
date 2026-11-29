//! wl_compositor, wl_surface, wl_region, wl_callback.
//! Roles and positions arrive with xdg-shell (step 3); until then every surface is drawn at 0,0 in creation order.

use crate::render::{Draw, Frame, Renderer};
use crate::shm::ShmBuffer;
use crate::state::State;
use std::sync::Mutex;
use wayland_server::protocol::{
    wl_buffer::WlBuffer,
    wl_callback::WlCallback,
    wl_compositor::{self, WlCompositor},
    wl_region::{self, WlRegion},
    wl_surface::{self, WlSurface},
};
use wayland_server::{Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New, Resource};

pub fn init(dh: &DisplayHandle) {
    dh.create_global::<State, WlCompositor, ()>(6, ());
}

/// Region as (add?, x, y, w, h) operations in surface coordinates.
pub type Ops = Vec<(bool, i32, i32, i32, i32)>;

pub struct RegionData(Mutex<Ops>);

/// Does the region contain the point? `None` = no region set = the whole surface.
pub fn region_contains(r: &Option<Ops>, x: f64, y: f64) -> bool {
    let Some(ops) = r else { return true };
    let mut inside = false;
    for &(add, rx, ry, rw, rh) in ops {
        if x >= rx as f64 && y >= ry as f64 && x < (rx + rw) as f64 && y < (ry + rh) as f64 {
            inside = add;
        }
    }
    inside
}

#[derive(Default)]
struct Pending {
    /// `Some(None)` = attach(NULL)
    buffer: Option<Option<WlBuffer>>,
    frames: Vec<WlCallback>,
    scale: Option<i32>,
    input: Option<Option<Ops>>,
}

#[derive(Default)]
pub struct Surf {
    pending: Pending,
    tex: Option<crate::render::TexId>,
    /// frame callbacks waiting for the next submitted frame
    frames: Vec<WlCallback>,
    pub scale: i32,
    pub size: (i32, i32), // buffer pixels
    pub input: Option<Ops>,
    pub xdg: crate::xdg::XdgState,
}

#[derive(Default)]
pub struct SurfaceData(pub Mutex<Surf>);

impl GlobalDispatch<WlCompositor, ()> for State {
    fn bind(_: &mut Self, _: &DisplayHandle, _: &Client, res: New<WlCompositor>, _: &(), init: &mut DataInit<'_, Self>) {
        init.init(res, ());
    }
}

impl Dispatch<WlCompositor, ()> for State {
    fn request(state: &mut Self, _: &Client, _: &WlCompositor, req: wl_compositor::Request, _: &(), _: &DisplayHandle, init: &mut DataInit<'_, Self>) {
        match req {
            wl_compositor::Request::CreateSurface { id } => {
                let s = init.init(id, SurfaceData(Mutex::new(Surf { scale: 1, ..Default::default() })));
                state.surfaces.push(s);
            }
            wl_compositor::Request::CreateRegion { id } => {
                init.init(id, RegionData(Mutex::new(vec![])));
            }
            _ => {}
        }
    }
}

impl Dispatch<WlRegion, RegionData> for State {
    fn request(_: &mut Self, _: &Client, _: &WlRegion, req: wl_region::Request, data: &RegionData, _: &DisplayHandle, _: &mut DataInit<'_, Self>) {
        let mut ops = data.0.lock().unwrap();
        match req {
            wl_region::Request::Add { x, y, width, height } => ops.push((true, x, y, width, height)),
            wl_region::Request::Subtract { x, y, width, height } => ops.push((false, x, y, width, height)),
            _ => {}
        }
    }
}

impl Dispatch<WlCallback, ()> for State {
    fn request(_: &mut Self, _: &Client, _: &WlCallback, _: wayland_server::protocol::wl_callback::Request, _: &(), _: &DisplayHandle, _: &mut DataInit<'_, Self>) {}
}

impl Dispatch<WlSurface, SurfaceData> for State {
    fn request(state: &mut Self, _: &Client, surface: &WlSurface, req: wl_surface::Request, data: &SurfaceData, _: &DisplayHandle, init: &mut DataInit<'_, Self>) {
        let mut s = data.0.lock().unwrap();
        match req {
            wl_surface::Request::Attach { buffer, .. } => s.pending.buffer = Some(buffer),
            wl_surface::Request::Frame { callback } => {
                let cb = init.init(callback, ());
                s.pending.frames.push(cb);
            }
            wl_surface::Request::SetBufferScale { scale } => {
                if scale < 1 {
                    return surface.post_error(wl_surface::Error::InvalidScale, "scale must be positive");
                }
                s.pending.scale = Some(scale);
            }
            wl_surface::Request::SetInputRegion { region } => {
                s.pending.input = Some(region.map(|r| r.data::<RegionData>().unwrap().0.lock().unwrap().clone()));
            }
            // opaque region, damage, transform and offset are not needed: every commit re-uploads the whole buffer
            wl_surface::Request::Commit => commit(state, surface, &mut s),
            _ => {}
        }
    }

    fn destroyed(state: &mut Self, _: wayland_server::backend::ClientId, surface: &WlSurface, data: &SurfaceData) {
        if let Some(t) = data.0.lock().unwrap().tex.take() {
            if let Some(r) = state.renderer.as_mut() {
                r.destroy_tex(t);
            }
        }
        state.surfaces.retain(|s| s.id() != surface.id());
        state.unmap(surface);
        crate::seat::forget_surface(state, surface);
        state.dirty = true;
    }
}

fn commit(state: &mut State, surface: &WlSurface, s: &mut Surf) {
    let p = std::mem::take(&mut s.pending);
    if let Some(sc) = p.scale {
        s.scale = sc;
    }
    if let Some(i) = p.input {
        s.input = i;
    }
    s.frames.extend(p.frames);
    match p.buffer {
        None => {}
        Some(None) => {
            if let Some(t) = s.tex.take() {
                if let Some(r) = state.renderer.as_mut() {
                    r.destroy_tex(t);
                }
            }
            s.size = (0, 0);
        }
        Some(Some(buf)) => {
            match buf.data::<ShmBuffer>() {
                Some(shm) => {
                    s.size = (shm.width, shm.height);
                    if let Some(r) = state.renderer.as_mut() {
                        if let Err(e) = upload(r, s, shm) {
                            log::warn!("shm upload failed: {e}");
                        }
                    }
                }
                None => log::warn!("non-shm buffer not supported yet"),
            }
            // the pixels are copied into a staging buffer: the client can have its buffer back right away
            buf.release();
        }
    }
    crate::xdg::on_commit(state, surface, s);
    state.dirty = true;
}

fn upload(r: &mut Renderer, s: &mut Surf, shm: &ShmBuffer) -> Result<(), String> {
    let (w, h) = (shm.width as u32, shm.height as u32);
    let opaque = shm.format == wayland_server::protocol::wl_shm::Format::Xrgb8888;
    if let Some(t) = s.tex {
        if r.tex_size(t) != Some((w, h)) {
            r.destroy_tex(t);
            s.tex = None;
        }
    }
    let t = match s.tex {
        Some(t) => t,
        None => *s.tex.insert(r.create_tex(w, h, opaque)?),
    };
    shm.with_data(|d| r.upload(t, shm.stride as usize, d)).ok_or("pool shrank")?
}

impl State {
    /// Renders one frame if something changed. Never blocks: when the GPU is still busy the work stays `dirty`
    /// and the event loop polls again in a millisecond.
    pub fn tick(&mut self) {
        if !self.dirty {
            return;
        }
        self.surfaces.retain(|s| s.is_alive());
        let mut draws = vec![];
        for p in self.scene() {
            let s = p.surface.data::<SurfaceData>().unwrap().0.lock().unwrap();
            if let Some(tex) = s.tex {
                draws.push(Draw { tex, rect: [p.pos.0 as f32, p.pos.1 as f32, s.size.0 as f32, s.size.1 as f32], uv: [0.0, 0.0, 1.0, 1.0] });
            }
        }
        if let Some(r) = self.renderer.as_mut() {
            match r.render(&draws) {
                Ok(Frame::Busy | Frame::Skipped) => return,
                Ok(Frame::Submitted) => {}
                Err(e) => log::error!("render: {e}"),
            }
            if let Some(snap) = &self.snapshot {
                r.wait_idle();
                *snap.lock().unwrap() = r.offscreen_pixels();
            }
        }
        self.dirty = false;
        let ms = self.start.elapsed().as_millis() as u32;
        for surf in &self.surfaces {
            for cb in std::mem::take(&mut surf.data::<SurfaceData>().unwrap().0.lock().unwrap().frames) {
                cb.done(ms);
            }
        }
    }
}
