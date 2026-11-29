//! wl_compositor, wl_surface, wl_region, wl_callback.
//! Roles and positions arrive with xdg-shell (step 3); until then every surface is drawn at 0,0 in creation order.

use crate::render::{Draw, Frame, Renderer};
use crate::dmabuf::DmabufBuffer;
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
    /// dma-buf shown right now: held until the GPU frame that may sample it has finished
    held: Option<WlBuffer>,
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
        drop_content(state, &mut data.0.lock().unwrap());
        state.surfaces.retain(|s| s.id() != surface.id());
        state.unmap(surface);
        crate::seat::forget_surface(state, surface);
        state.dirty = true;
    }
}

/// Forgets the surface's texture and gives its dma-buf back once the GPU is done with it.
fn drop_content(state: &mut State, s: &mut Surf) {
    let busy = match (s.tex.take(), state.renderer.as_mut()) {
        (Some(t), Some(r)) => {
            r.destroy_tex(t);
            r.busy_serial()
        }
        _ => 0,
    };
    if let Some(b) = s.held.take() {
        state.release_after(busy, b);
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
            drop_content(state, s);
            s.size = (0, 0);
        }
        Some(Some(buf)) => {
            if let Some(shm) = buf.data::<ShmBuffer>() {
                drop_dma(state, s);
                s.size = (shm.width, shm.height);
                if let Some(r) = state.renderer.as_mut() {
                    if let Err(e) = upload(r, s, shm) {
                        log::warn!("shm upload failed: {e}");
                    }
                }
                // the pixels are copied into a staging buffer: the client can have its buffer back right away
                buf.release();
            } else if let Some(dma) = buf.data::<DmabufBuffer>() {
                let imported = state.renderer.as_mut().map(|r| r.import_dmabuf(std::os::fd::AsFd::as_fd(&dma.fd), dma.width as u32, dma.height as u32, dma.format, dma.offset, dma.stride, dma.modifier));
                match imported {
                    Some(Ok(tex)) => {
                        drop_content(state, s);
                        s.tex = Some(tex);
                        s.held = Some(buf.clone());
                        s.size = (dma.width, dma.height);
                    }
                    other => {
                        if let Some(Err(e)) = &other {
                            log::warn!("dma-buf import failed: {e}");
                        }
                        if other.is_none() {
                            s.size = (dma.width, dma.height); // headless without a renderer: shown, nothing to draw
                        }
                        buf.release(); // nothing to hold: no GPU, or the import failed (the old content stays)
                    }
                }
            } else {
                log::warn!("unknown buffer type");
                buf.release();
            }
        }
    }
    crate::xdg::on_commit(state, surface, s);
    state.dirty = true;
}

/// A shm commit replaces a dma-buf the surface showed.
fn drop_dma(state: &mut State, s: &mut Surf) {
    if s.held.is_some() {
        drop_content(state, s);
    }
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
        self.poll_releases();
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

impl State {
    /// Gives `buf` back to its client once frame `serial` has finished on the GPU (0 = now).
    pub fn release_after(&mut self, serial: u64, buf: WlBuffer) {
        if serial == 0 {
            buf.release();
        } else {
            self.releases.push((serial, buf));
        }
    }

    fn poll_releases(&mut self) {
        let Some(r) = self.renderer.as_mut() else { return };
        if self.releases.is_empty() {
            return;
        }
        r.poll();
        let done = r.completed();
        self.releases.retain(|(serial, buf)| {
            if *serial <= done {
                buf.release();
                false
            } else {
                true
            }
        });
    }

    /// Work is waiting for the GPU: the event loop must poll instead of sleeping.
    pub fn busy(&self) -> bool {
        (self.dirty && self.renderer.as_ref().is_none_or(|r| r.has_target())) || !self.releases.is_empty()
    }
}
