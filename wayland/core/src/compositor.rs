//! wl_compositor, wl_surface, wl_region, wl_callback.
//! Roles and positions arrive with xdg-shell (step 3); until then every surface is drawn at 0,0 in creation order.

use crate::render::{Draw, Frame, Renderer};
use crate::dmabuf::DmabufBuffer;
use crate::shm::ShmBuffer;
use crate::state::State;
use std::time::Instant;
use std::collections::VecDeque;
use std::os::fd::{AsFd, OwnedFd};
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

impl RegionData {
    pub fn ops(&self) -> Ops {
        self.0.lock().unwrap().clone()
    }
}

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
pub(crate) struct Pending {
    /// `Some(None)` = attach(NULL)
    buffer: Option<Option<WlBuffer>>,
    frames: Vec<WlCallback>,
    scale: Option<i32>,
    input: Option<Option<Ops>>,
    pub vp_src: Option<Option<[f64; 4]>>,
    pub vp_dst: Option<Option<(i32, i32)>>,
    pub alpha: Option<f32>,
    // taken from their objects at commit, so that a commit applied later carries what was set before it
    feedback: Vec<wayland_protocols::wp::presentation_time::server::wp_presentation_feedback::WpPresentationFeedback>,
    geometry: Option<crate::xdg::Rect>,
    layer: Option<crate::layer::Props>,
    // what the client asked of this surface's subsurfaces since its last commit: their order and their positions
    stack: Option<Vec<WlSurface>>,
    positions: Vec<(WlSurface, (i32, i32))>,
}

impl Pending {
    /// Lays a later commit of the same surface over this one (the cache of a synchronised subsurface).
    fn merge(&mut self, new: Pending, s: &Surf) {
        if let Some(buf) = new.buffer {
            let old = self.buffer.replace(buf).flatten();
            if let Some(old) = old.filter(|old| self.buffer.as_ref().and_then(Option::as_ref) != Some(old)) {
                release_unused(s, old); // never shown
            }
            crate::presentation::discard_all(std::mem::replace(&mut self.feedback, new.feedback));
        } else {
            // no new buffer is still a content update (subsurfaces, damage): it is shown with the next frame
            self.feedback.extend(new.feedback);
        }
        self.frames.extend(new.frames);
        self.scale = new.scale.or(self.scale);
        self.input = new.input.or(self.input.take());
        self.vp_src = new.vp_src.or(self.vp_src);
        self.vp_dst = new.vp_dst.or(self.vp_dst);
        self.alpha = new.alpha.or(self.alpha);
        self.geometry = new.geometry.or(self.geometry);
        self.layer = new.layer.or(self.layer.take());
        self.stack = new.stack.or(self.stack.take());
        self.positions.extend(new.positions); // applied in order: the later one wins
    }
}

/// State on its way to being current: one `wl_surface.commit` together with the cached state of the synchronised
/// subsurfaces that applies with it. All of it is applied at once, when every buffer in it is finished.
#[derive(Default)]
pub(crate) struct Commit {
    parts: Vec<Part>,
}

struct Part {
    surface: WlSurface,
    state: Pending,
    /// the GPU work on the part's dma-buf, if it was still running at commit
    fence: Option<OwnedFd>,
}

impl Commit {
    pub(crate) fn is_empty(&self) -> bool {
        self.parts.is_empty()
    }

    fn add(&mut self, new: Part) {
        match self.parts.iter_mut().find(|p| p.surface == new.surface) {
            Some(p) => {
                if new.state.buffer.is_some() {
                    p.fence = new.fence;
                }
                p.state.merge(new.state, &crate::subsurface::surf(&new.surface));
            }
            None => self.parts.push(new),
        }
    }

    /// Adds a later commit. The caller holds no surface lock.
    fn absorb(&mut self, later: Commit) {
        later.parts.into_iter().for_each(|p| self.add(p));
    }

    fn ready(&self) -> bool {
        self.parts.iter().all(|p| p.fence.as_ref().is_none_or(|f| crate::dmabuf::signalled(f.as_fd())))
    }

    /// Forgets what would have changed `surface` (it is being destroyed). The caller holds no surface lock.
    fn discard(&mut self, surface: &WlSurface) {
        self.parts.retain_mut(|p| {
            if p.surface != *surface {
                return true;
            }
            crate::presentation::discard_all(std::mem::take(&mut p.state.feedback));
            if let Some(Some(b)) = p.state.buffer.take() {
                release_unused(&crate::subsurface::surf(surface), b);
            }
            false
        });
    }
}

/// Gives back a buffer that was replaced before it was used, unless the surface still holds it: a client may attach
/// the same buffer again, and the release has to wait for the last use.
fn release_unused(s: &Surf, buf: WlBuffer) {
    if s.held.as_ref() != Some(&buf) && s.dma_pending.as_ref() != Some(&buf) {
        buf.release();
    }
}

#[derive(Default)]
pub struct Surf {
    pub(crate) pending: Pending,
    tex: Option<crate::render::TexId>,
    /// dma-buf shown right now: held until the GPU frame that may sample it has finished
    held: Option<WlBuffer>,
    /// newest committed dma-buf that has not been drawn yet: imported lazily when a frame is rendered
    dma_pending: Option<WlBuffer>,
    /// a synchronised subsurface's committed state, waiting for its parent's commit
    pub(crate) cached: Commit,
    /// frame callbacks waiting for the next submitted frame
    frames: Vec<WlCallback>,
    pub scale: i32,
    pub size: (i32, i32), // buffer pixels
    pub input: Option<Ops>,
    pub xdg: crate::xdg::XdgState,
    pub has_tearing_control: bool,
    /// zwlr_layer_surface_v1 role
    pub layer: Option<crate::layer::LayerState>,
    /// ext_session_lock_surface_v1 role
    pub lock: Option<crate::session_lock::LockSurf>,
    /// wp_content_type_v1: an object exists, and what it says (0 none, 1 photo, 2 video, 3 game)
    /// xwayland_surface_v1 role: this surface is an X11 window's
    pub xwl: Option<crate::xwayland_shell::XwlSurf>,
    /// the last buffer was a dma-buf (the client renders on the GPU and hands the picture over without a copy); false: shared memory (CPU)
    pub dmabuf_content: bool,
    pub has_alpha_modifier: bool,
    /// wp_alpha_modifier_v1 multiplier (1.0 = opaque), applied at commit
    pub alpha: f32,
    pub has_content_type: bool,
    pub content_type: u32,
    /// wp_viewport state (applied at commit): source rectangle in surface units, destination size
    pub vp_src: Option<[f64; 4]>,
    pub vp_dst: Option<(i32, i32)>,
    pub viewport: Option<wayland_protocols::wp::viewporter::server::wp_viewport::WpViewport>,
    /// subsurface role (position, parent) and, for a parent, its back-to-front stack including itself
    pub sub: Option<crate::subsurface::SubInfo>,
    pub stack: Vec<WlSurface>,
    /// the stack as the client last asked for it, which becomes current with a commit (`order_changed`)
    pub(crate) order: Vec<WlSurface>,
    pub(crate) order_changed: bool,
    /// presentation feedback: asked since the last commit / committed and waiting for the frame that shows it
    pub fb_requested: Vec<wayland_protocols::wp::presentation_time::server::wp_presentation_feedback::WpPresentationFeedback>,
    pub fb_waiting: Vec<wayland_protocols::wp::presentation_time::server::wp_presentation_feedback::WpPresentationFeedback>,
}

impl Surf {
    /// Size in logical units: the buffer divided by its scale.
    pub fn logical_size(&self) -> (i32, i32) {
        if let Some(d) = self.vp_dst {
            return d;
        }
        if let Some(s) = self.vp_src {
            return (s[2].round() as i32, s[3].round() as i32);
        }
        (self.size.0 / self.scale.max(1), self.size.1 / self.scale.max(1))
    }

    /// Part of the texture that is shown: u0, v0, du, dv.
    pub fn uv(&self) -> [f32; 4] {
        let Some(s) = self.vp_src else { return [0.0, 0.0, 1.0, 1.0] };
        let (k, bw, bh) = (self.scale.max(1) as f64, self.size.0.max(1) as f64, self.size.1.max(1) as f64);
        [(s[0] * k / bw) as f32, (s[1] * k / bh) as f32, (s[2] * k / bw) as f32, (s[3] * k / bh) as f32]
    }
}

#[derive(Default)]
pub struct SurfaceData(pub Mutex<Surf>);

impl SurfaceData {
    /// Hints of a surface, for tests and shells: wp_content_type, xdg_dialog modality, xdg_toplevel_icon name.
    #[doc(hidden)]
    pub fn content_type_of(s: &WlSurface) -> u32 {
        s.data::<SurfaceData>().unwrap().0.lock().unwrap().content_type
    }
    #[doc(hidden)]
    pub fn modal_of(s: &WlSurface) -> bool {
        s.data::<SurfaceData>().unwrap().0.lock().unwrap().xdg.modal
    }
    #[doc(hidden)]
    pub fn icon_name_of(s: &WlSurface) -> String {
        s.data::<SurfaceData>().unwrap().0.lock().unwrap().xdg.icon_name.clone()
    }

    /// Is the surface-local point inside the surface?
    pub fn logical_contains(surface: &WlSurface, x: f64, y: f64) -> bool {
        let (w, h) = surface.data::<SurfaceData>().unwrap().0.lock().unwrap().logical_size();
        x >= 0.0 && y >= 0.0 && x < w as f64 && y < h as f64
    }
}

impl GlobalDispatch<WlCompositor, ()> for State {
    fn bind(_: &mut Self, _: &DisplayHandle, _: &Client, res: New<WlCompositor>, _: &(), init: &mut DataInit<'_, Self>) {
        init.init(res, ());
    }
}

impl Dispatch<WlCompositor, ()> for State {
    fn request(state: &mut Self, _: &Client, _: &WlCompositor, req: wl_compositor::Request, _: &(), _: &DisplayHandle, init: &mut DataInit<'_, Self>) {
        match req {
            wl_compositor::Request::CreateSurface { id } => {
                let s = init.init(id, SurfaceData(Mutex::new(Surf { scale: 1, alpha: 1.0, ..Default::default() })));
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
        if let wl_surface::Request::Commit = req {
            return commit(state, surface); // takes the locks it needs: it also looks at the parent and the subsurfaces
        }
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
            _ => {}
        }
    }

    fn destroyed(state: &mut Self, _: wayland_server::backend::ClientId, surface: &WlSurface, data: &SurfaceData) {
        {
            let mut s = data.0.lock().unwrap();
            crate::presentation::discard_all(std::mem::take(&mut s.fb_requested));
            crate::presentation::discard_all(std::mem::take(&mut s.fb_waiting));
        }
        // nothing that waits may change it any more; `tick` then applies what was only waiting for it
        for other in &state.surfaces {
            let mut cached = std::mem::take(&mut crate::subsurface::surf(other).cached);
            cached.discard(surface);
            crate::subsurface::surf(other).cached = cached;
        }
        for c in &mut state.commits {
            c.discard(surface);
        }
        state.commits.retain(|c| !c.is_empty());
        drop_content(state, &mut data.0.lock().unwrap());
        crate::subsurface::detach(surface);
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
    let held = s.held.take();
    // never drawn, so the GPU never saw it (unless it is also the one being shown)
    if let Some(b) = s.dma_pending.take() {
        if held.as_ref() != Some(&b) {
            b.release();
        }
    }
    if let Some(b) = held {
        state.release_after(busy, b);
    }
}

fn commit(state: &mut State, surface: &WlSurface) {
    let (mut p, subsurfaces) = {
        let mut s = crate::subsurface::surf(surface);
        if state.lat_trace {
            if let Some((t, n)) = state.lat_input.as_mut() {
                // the first commits after an input event: how long the client takes to react, and at what pace it goes on
                if *n < 200 && t.elapsed().as_millis() < 1500 {
                    *n += 1;
                    log::info!("lat: client commit #{} +{} ms", n, t.elapsed().as_millis());
                }
            }
        }
        state.stats.commits += 1;
        if state.stats.trace > 0 {
            state.stats.trace -= 1;
            log::info!("trace: commit buffer={} frames_requested={}", s.pending.buffer.is_some(), s.pending.frames.len());
        }
        let mut p = std::mem::take(&mut s.pending);
        p.feedback = std::mem::take(&mut s.fb_requested);
        p.geometry = s.xdg.pending_geometry.take();
        p.layer = s.layer.as_ref().map(|l| l.pending.clone());
        if std::mem::take(&mut s.order_changed) {
            p.stack = Some(s.order.clone());
        }
        let subsurfaces: Vec<WlSurface> = s.order.iter().filter(|c| *c != surface).cloned().collect();
        (p, subsurfaces)
    };
    for child in &subsurfaces {
        if let Some(pos) = crate::subsurface::surf(child).sub.as_mut().and_then(|i| i.pending_pos.take()) {
            p.positions.push((child.clone(), pos));
        }
    }
    let fence = unsignalled_fence(state, &p);
    let mut new = Commit { parts: vec![Part { surface: surface.clone(), state: p, fence }] };
    for child in &subsurfaces {
        let cached = std::mem::take(&mut crate::subsurface::surf(child).cached);
        new.absorb(cached);
    }
    let synchronised = crate::subsurface::is_sync(surface);
    // normally empty; not so after the parent was destroyed
    let mut all = std::mem::take(&mut crate::subsurface::surf(surface).cached);
    all.absorb(new);
    if synchronised {
        crate::subsurface::surf(surface).cached = all;
    } else {
        submit(state, all);
    }
}

/// Applies a commit now, or queues it: behind its fences, and behind older commits of any surface it changes.
pub(crate) fn submit(state: &mut State, c: Commit) {
    let behind = |q: &Commit| q.parts.iter().any(|a| c.parts.iter().any(|b| a.surface == b.surface));
    if c.ready() && !state.commits.iter().any(behind) {
        return apply_commit(state, c);
    }
    for f in c.parts.iter().filter_map(|p| p.fence.as_ref()) {
        match f.try_clone() {
            // the event loop wakes up when this copy signals
            Ok(watch) => state.new_fences.push(watch),
            Err(e) => log::warn!("cannot watch a dma-buf fence: {e}"),
        }
    }
    state.stats.blocked += 1;
    state.commits.push_back(c);
}

fn apply_commit(state: &mut State, c: Commit) {
    for part in c.parts {
        let mut s = crate::subsurface::surf(&part.surface);
        apply(state, &part.surface, &mut s, part.state);
    }
}

/// The fence of the commit's dma-buf, if the GPU work it stands for is still running. None for any other buffer, a
/// finished one, or a buffer whose fence cannot be had (then it is shown at once).
fn unsignalled_fence(state: &mut State, p: &Pending) -> Option<OwnedFd> {
    let dma = p.buffer.as_ref()?.as_ref()?.data::<DmabufBuffer>()?;
    let fence = match state.fence_source.as_mut() {
        Some(f) => f(dma.fd.as_fd()),
        None => crate::dmabuf::read_fence(dma.fd.as_fd()),
    }?;
    (!crate::dmabuf::signalled(fence.as_fd())).then_some(fence)
}

/// Makes a commit's state current.
fn apply(state: &mut State, surface: &WlSurface, s: &mut Surf, p: Pending) {
    if let Some(sc) = p.scale {
        s.scale = sc;
    }
    if let Some(i) = p.input {
        s.input = i;
    }
    if let Some(v) = p.vp_src {
        s.vp_src = v;
    }
    if let Some(v) = p.vp_dst {
        s.vp_dst = v;
    }
    if let Some(a) = p.alpha {
        s.alpha = a;
    }
    if let (Some(vp), Some(src)) = (s.viewport.clone(), s.vp_src) {
        use wayland_protocols::wp::viewporter::server::wp_viewport::Error;
        if s.vp_dst.is_none() && (src[2].fract() != 0.0 || src[3].fract() != 0.0) {
            vp.post_error(Error::BadSize, "source size must be an integer without a destination");
        }
    }
    if let Some(g) = p.geometry {
        s.xdg.geometry = Some(g);
    }
    // a subsurface that lost its role since the commit stays out
    let is_child = |e: &WlSurface| crate::subsurface::surf(e).sub.as_ref().is_some_and(|i| i.parent == *surface);
    if let Some(mut order) = p.stack {
        order.retain(|e| e == surface || is_child(e));
        if order.len() == 1 {
            order.clear();
        }
        s.stack = order;
    }
    for (child, pos) in p.positions {
        if let Some(i) = crate::subsurface::surf(&child).sub.as_mut().filter(|i| i.parent == *surface) {
            i.pos = pos;
        }
    }
    s.frames.extend(p.frames);
    // feedback belongs to this commit: a new buffer supersedes content never shown; a commit without one is still a
    // content update (a nested compositor such as KWin commits its subsurfaces through it) and is shown with the next frame
    let asked = p.feedback;
    if p.buffer.is_some() {
        crate::presentation::discard_all(std::mem::replace(&mut s.fb_waiting, asked));
    } else {
        s.fb_waiting.extend(asked);
    }
    match p.buffer {
        None => {}
        Some(None) => {
            drop_content(state, s);
            s.size = (0, 0);
        }
        Some(Some(buf)) => {
            if let Some(shm) = buf.data::<ShmBuffer>() {
                s.dmabuf_content = false;
                drop_dma(state, s);
                s.size = (shm.width, shm.height);
                if let Some(r) = state.renderer.as_mut() {
                    if let Err(e) = upload(r, s, shm) {
                        log::warn!("shm upload failed: {e}");
                    }
                }
                // the pixels are copied into a staging buffer: the client can have its buffer back right away
                buf.release();
            } else if let Some(px) = buf.data::<crate::single_pixel::SinglePixel>() {
                drop_dma(state, s);
                s.size = (1, 1);
                if let Some(r) = state.renderer.as_mut() {
                    if let Err(e) = upload_pixels(r, s, 1, 1, px.opaque, 4, &px.bgra) {
                        log::warn!("single pixel upload failed: {e}");
                    }
                }
                buf.release();
            } else if let Some(dma) = buf.data::<DmabufBuffer>() {
                s.size = (dma.width, dma.height);
                s.dmabuf_content = true;
                if state.renderer.is_some() {
                    // attached again before it was given back: it is in use again, so that release is off
                    state.releases.retain(|(_, b)| *b != buf);
                    // lazy: a frame replaced before it is drawn is never imported (a fresh import costs ~260 us)
                    if let Some(old) = s.dma_pending.replace(buf.clone()).filter(|old| *old != buf) {
                        release_unused(s, old);
                        state.stats.released += 1;
                    }
                } else {
                    buf.release(); // no GPU: nothing will ever sample it
                }
            } else {
                log::warn!("unknown buffer type");
                buf.release();
            }
        }
    }
    // the source rectangle must fit the buffer this commit leaves the surface with (a client resizes both in one commit)
    if let (Some(vp), Some(src)) = (s.viewport.clone(), s.vp_src) {
        let k = s.scale.max(1) as f64;
        if s.size.0 > 0 && (src[0] + src[2] > s.size.0 as f64 / k + 1e-9 || src[1] + src[3] > s.size.1 as f64 / k + 1e-9) {
            vp.post_error(wayland_protocols::wp::viewporter::server::wp_viewport::Error::OutOfBuffer, "source rectangle is outside the buffer");
        }
    }
    crate::xdg::on_commit(state, surface, s);
    crate::xwayland_wm::on_commit(state, surface, s);
    crate::layer::on_commit(state, s, p.layer);
    crate::session_lock::on_commit(state, s, surface);
    state.dirty = true;
}

/// A shm commit replaces a dma-buf the surface showed.
fn drop_dma(state: &mut State, s: &mut Surf) {
    if s.held.is_some() || s.dma_pending.is_some() {
        drop_content(state, s);
    }
}

fn upload(r: &mut Renderer, s: &mut Surf, shm: &ShmBuffer) -> Result<(), String> {
    let opaque = shm.format == wayland_server::protocol::wl_shm::Format::Xrgb8888;
    shm.with_data(|d| upload_pixels(r, s, shm.width as u32, shm.height as u32, opaque, shm.stride as usize, d)).ok_or("pool shrank")?
}

/// Puts `w` x `h` premultiplied BGRA pixels into the surface's texture (created or resized as needed).
fn upload_pixels(r: &mut Renderer, s: &mut Surf, w: u32, h: u32, opaque: bool, stride: usize, data: &[u8]) -> Result<(), String> {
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
    r.upload(t, stride, data)
}

impl State {
    /// Applies every queued commit that has nothing left to wait for, oldest first; a commit never passes an older
    /// one that changes one of the same surfaces.
    fn apply_ready(&mut self) {
        if self.commits.is_empty() {
            return;
        }
        let mut waiting: Vec<WlSurface> = vec![];
        let mut kept = VecDeque::new();
        for c in std::mem::take(&mut self.commits) {
            if c.ready() && !c.parts.iter().any(|p| waiting.contains(&p.surface)) {
                apply_commit(self, c);
            } else {
                waiting.extend(c.parts.iter().map(|p| p.surface.clone()));
                kept.push_back(c);
            }
        }
        self.commits = kept; // applying queues nothing
    }

    /// Renders one frame if something changed. Never blocks: when the GPU is still busy the work stays `dirty`
    /// and the event loop polls again in a millisecond.
    pub fn tick(&mut self) {
        self.stats.ticks += 1;
        self.apply_ready();
        if std::mem::take(&mut self.relayout) {
            self.arrange_layers();
            self.update_layer_focus();
            self.configure_all();
        }
        if self.dirty {
            self.refresh_pointer_focus();
        }
        self.idle_tick();
        self.log_stats();
        self.poll_releases();
        // no window to draw into (the app is in the background): keep the clients alive with timer driven frame callbacks
        if self.renderer.as_ref().is_some_and(|r| !r.has_target()) {
            self.background_frame();
            return;
        }
        if !self.dirty {
            return;
        }
        self.surfaces.retain(|s| s.is_alive());
        // nothing is imported while the GPU is still busy: a frame replaced before it can be drawn is never imported
        let t_ready = std::time::Instant::now();
        let ready = self.renderer.as_mut().map(|r| r.ready());
        // reported by the driver: rebuild, at most once a second while that fails
        if self.renderer.as_ref().is_some_and(|r| r.lost()) {
            if self.last_recover.is_none_or(|t| t.elapsed().as_secs() >= 1) {
                self.recover_gpu();
            }
            return;
        }
        slow("renderer.ready (fence poll, swapchain acquire)", t_ready);
        if let Some(r) = self.renderer.as_mut() {
            if ready == Some(false) {
                if r.has_target() { self.stats.busy += 1 } else { self.stats.skipped += 1 }
                return;
            }
        }
        let t_import = std::time::Instant::now();
        self.import_pending();
        slow("import_pending (dma-buf import)", t_import);
        let draws = self.build_draws(true);
        let t_render = std::time::Instant::now();
        if let Some(r) = self.renderer.as_mut() {
            let rendered = r.render(&draws);
            slow("render (record + submit + present)", t_render);
            match rendered {
                Ok(Frame::Busy) => {
                    self.stats.busy += 1;
                    return;
                }
                Ok(Frame::Skipped) => {
                    self.stats.skipped += 1;
                    return;
                }
                Ok(Frame::Submitted) => self.stats.frames += 1,
                Err(e) => log::error!("render: {e}"),
            }
            if let Some(snap) = &self.snapshot {
                r.wait_idle();
                *snap.lock().unwrap() = r.offscreen_pixels();
            }
        }
        self.dirty = false;
        self.send_presented();
        let ms = self.start.elapsed().as_millis() as u32;
        if self.stats.trace > 0 {
            self.stats.trace -= 1;
            log::info!("trace: frame done at {ms} ms, pending release serials {:?}", self.releases.iter().map(|r| r.0).collect::<Vec<_>>());
        }
        for surf in &self.surfaces {
            for cb in std::mem::take(&mut surf.data::<SurfaceData>().unwrap().0.lock().unwrap().frames) {
                cb.done(ms);
                self.stats.cb_done += 1;
            }
        }
    }
}

/// A phase of the frame that took long (the compositor thread was blocked, most likely in the GPU driver) is logged: this is how a
/// stall of the whole loop shows which call it sits in.
pub(crate) fn slow(what: &str, since: std::time::Instant) {
    let ms = since.elapsed().as_millis();
    if ms >= 100 {
        log::warn!("stall: {what} took {ms} ms");
    }
}

impl State {
    /// The draw list of the current scene, back to front (windows, layers, drag icon, optionally the pointer).
    pub(crate) fn build_draws(&mut self, with_cursor: bool) -> Vec<Draw> {
        let mut draws = vec![];
        let k = self.scale_f() as f32;
        for item in self.frame_items() {
            match item {
                crate::windows::Item::Surface(p) => {
                    let s = p.surface.data::<SurfaceData>().unwrap().0.lock().unwrap();
                    if let Some(tex) = s.tex {
                        let (w, h) = s.logical_size();
                        draws.push(Draw { tex, rect: [p.pos.0 as f32 * k, p.pos.1 as f32 * k, w as f32 * k, h as f32 * k], uv: s.uv(), alpha: s.alpha });
                    }
                }
                crate::windows::Item::Solid { rect, rgba, .. } => {
                    if rgba[3] == 0 {
                        continue; // a hit zone only
                    }
                    if let Some(tex) = self.solid_tex(rgba) {
                        draws.push(Draw { tex, rect: [rect.0 as f32 * k, rect.1 as f32 * k, rect.2 as f32 * k, rect.3 as f32 * k], uv: [0.0, 0.0, 1.0, 1.0], alpha: 1.0 });
                    }
                }
                crate::windows::Item::Text { glyphs, alpha } => {
                    if let Some(tex) = self.font_tex() {
                        for (r, uv) in glyphs {
                            draws.push(Draw { tex, rect: [r[0] * k, r[1] * k, r[2] * k, r[3] * k], uv, alpha });
                        }
                    }
                }
                crate::windows::Item::Scaled { surface, rect } => {
                    let s = surface.data::<SurfaceData>().unwrap().0.lock().unwrap();
                    if let Some(tex) = s.tex {
                        draws.push(Draw { tex, rect: [rect.0 as f32 * k, rect.1 as f32 * k, rect.2 as f32 * k, rect.3 as f32 * k], uv: s.uv(), alpha: 1.0 });
                    }
                }
            }
        }
        if let Some(d) = self.drag_icon_draw(k) {
            draws.push(d);
        }
        if with_cursor {
            if let Some(d) = self.cursor_draw(k) {
                draws.push(d);
            }
        }
        draws
    }

    /// A screenshot of the output (BGRA, tightly packed, `output_size`), drawn separately from the window so it works whatever the
    /// display does; `None` when there is no renderer or the GPU refused. The dma-buf contents are imported first.
    pub fn capture_screen(&mut self, with_cursor: bool) -> Option<(u32, u32, Vec<u8>)> {
        self.renderer.as_ref()?;
        self.surfaces.retain(|s| s.is_alive());
        self.import_pending();
        let draws = self.build_draws(with_cursor);
        let (w, h) = (self.output_size.0.max(1) as u32, self.output_size.1.max(1) as u32);
        let pixels = match self.renderer.as_mut()?.capture(&draws, w, h) {
            Ok(p) => p,
            Err(e) => {
                log::warn!("capture: {e}");
                return None;
            }
        };
        Some((w, h, pixels))
    }

    /// The icon of a running drag, at the pointer.
    fn drag_icon_draw(&mut self, k: f32) -> Option<Draw> {
        let icon = self.drag.as_ref()?.icon.clone()?;
        let s = icon.data::<SurfaceData>()?.0.lock().ok()?;
        let tex = s.tex?;
        let (w, h) = s.logical_size();
        let (px, py) = self.seat.pos;
        Some(Draw { tex, rect: [px as f32 * k, py as f32 * k, w as f32 * k, h as f32 * k], uv: s.uv(), alpha: s.alpha })
    }

    /// The pointer image on top of everything: the client's own surface, or one of the compositor's glyphs.
    fn cursor_draw(&mut self, k: f32) -> Option<Draw> {
        use crate::cursor::Cursor;
        if !self.cursor_visible || self.pointer_locked() {
            return None;
        }
        let (px, py) = self.seat.pos;
        let kind = match self.seat.cursor.clone() {
            Cursor::Hidden => return None,
            Cursor::Surface { surface, hotspot } => {
                let s = surface.data::<SurfaceData>()?.0.lock().ok()?;
                let tex = s.tex?;
                let (w, h) = s.logical_size();
                return Some(Draw { tex, rect: [(px - hotspot.0 as f64) as f32 * k, (py - hotspot.1 as f64) as f32 * k, w as f32 * k, h as f32 * k], uv: s.uv(), alpha: s.alpha });
            }
            Cursor::Shape(n) => crate::cursor_theme::kind_of(n),
            Cursor::Default => crate::cursor_theme::Kind::Arrow,
        };
        let scale = (k.round() as u32).max(1);
        let r = self.renderer.as_mut()?;
        if self.cursor_cache.as_ref().is_none_or(|c| c.0 != kind || c.1 != scale) {
            if let Some(old) = self.cursor_cache.take() {
                r.destroy_tex(old.2);
            }
            let img = crate::cursor_theme::image(kind, scale);
            let tex = r.create_tex(img.w, img.h, false).ok()?;
            r.upload(tex, img.w as usize * 4, &img.bgra).ok()?;
            self.cursor_cache = Some((kind, scale, tex, (img.w, img.h), img.hotspot));
        }
        let (_, _, tex, (w, h), hot) = self.cursor_cache.clone()?;
        Some(Draw { tex, rect: [(px as f32 * k).round() - hot.0 as f32, (py as f32 * k).round() - hot.1 as f32, w as f32, h as f32], uv: [0.0, 0.0, 1.0, 1.0], alpha: 1.0 })
    }

    /// Imports the newest committed dma-buf of every surface; the texture it replaces is freed after its frame.
    fn import_pending(&mut self) {
        for surf in self.surfaces.clone() {
            let mut s = surf.data::<SurfaceData>().unwrap().0.lock().unwrap();
            let Some(buf) = s.dma_pending.take() else { continue };
            let dma = buf.data::<DmabufBuffer>().unwrap();
            let t0 = std::time::Instant::now();
            let imported = self.renderer.as_mut().map(|r| r.import_dmabuf(std::os::fd::AsFd::as_fd(&dma.fd), dma.width as u32, dma.height as u32, dma.format, dma.offset, dma.stride, dma.modifier));
            self.stats.imports += 1;
            self.stats.import_us += t0.elapsed().as_micros() as u64;
            match imported {
                Some(Ok(tex)) => {
                    // the buffer shown so far was attached again: it stays held
                    s.held.take_if(|h| *h == buf);
                    drop_content(self, &mut s);
                    s.tex = Some(tex);
                    s.held = Some(buf);
                }
                other => {
                    if let Some(Err(e)) = &other {
                        log::warn!("dma-buf import failed: {e}");
                    }
                    release_unused(&s, buf); // the previous content stays on screen
                }
            }
        }
    }

    /// Gives `buf` back to its client once frame `serial` has finished on the GPU (0 = now).
    pub fn release_after(&mut self, serial: u64, buf: WlBuffer) {
        if serial == 0 {
            buf.release();
            self.stats.released += 1;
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
                self.stats.released += 1;
                false
            } else {
                true
            }
        });
    }

    /// Without a window the compositor has nothing to draw, but clients still wait for frame callbacks: answer them
    /// from a timer (about 60 Hz) so they neither stall nor spin. Nothing is shown, so presentation feedback is discarded
    /// and dma-bufs stay pending (a newer commit releases the older one at once).
    fn background_frame(&mut self) {
        let now = Instant::now();
        if now.duration_since(self.bg_last) < std::time::Duration::from_millis(15) {
            return;
        }
        self.bg_last = now;
        let ms = self.start.elapsed().as_millis() as u32;
        for surf in &self.surfaces {
            let mut s = surf.data::<SurfaceData>().unwrap().0.lock().unwrap();
            crate::presentation::discard_all(std::mem::take(&mut s.fb_waiting));
            for cb in std::mem::take(&mut s.frames) {
                cb.done(ms);
                self.stats.cb_done += 1;
            }
        }
    }

    /// True while a window-less compositor still owes frame callbacks: the event loop wakes up for the timer.
    pub fn background_waiting(&self) -> bool {
        self.renderer.as_ref().is_some_and(|r| !r.has_target())
            && self.surfaces.iter().any(|s| s.data::<SurfaceData>().is_some_and(|d| d.0.lock().is_ok_and(|s| !s.frames.is_empty())))
    }

    /// Work is waiting for the GPU: the event loop must poll instead of sleeping.
    pub fn busy(&self) -> bool {
        (self.dirty && self.renderer.as_ref().is_none_or(|r| r.has_target())) || !self.releases.is_empty()
    }
}

impl State {
    fn log_stats(&mut self) {
        let now = Instant::now();
        let last = *self.stats.last.get_or_insert(now);
        if now.duration_since(last).as_secs() < 1 {
            return;
        }
        let (mut waiting_cbs, mut pending) = (0, 0);
        for surf in &self.surfaces {
            let sd = surf.data::<SurfaceData>().unwrap().0.lock().unwrap();
            waiting_cbs += sd.frames.len();
            pending += sd.dma_pending.is_some() as u32;
        }
        let trace = self.stats.trace;
        let st = std::mem::take(&mut self.stats);
        self.stats.trace = trace;
        self.fps = st.frames;
        if st.commits > 0 || st.frames > 0 || st.cb_done > 0 || st.skipped > 0 || st.busy > 0 {
            log::info!(
                "stats/s: commits {} (waited for the GPU {}) frames {} busy {} skipped {} ticks {} imports {} (avg {} us) cb_done {} released {} | waiting: frame_cbs {} dma_pending {} deferred_releases {} dirty {}",
                st.commits, st.blocked, st.frames, st.busy, st.skipped, st.ticks, st.imports, st.import_us.checked_div(st.imports as u64).unwrap_or(0),
                st.cb_done, st.released, waiting_cbs, pending, self.releases.len(), self.dirty
            );
        }
        self.stats.last = Some(now);
    }
}
