//! Window management: three layouts (`Mode`), per-window state, borders and title bars, move/resize grabs, shortcuts, workspaces and the
//! Alt+Tab switcher.
//!
//! * `Mode::Full` is the phone behaviour and the default: the newest window fills the usable area (output minus panels), nothing is drawn around it.
//! * `Mode::Floating`: every window of the current workspace at its own rectangle, stacked in focus order, with a border (accent colour on the
//!   focused one) and, for windows that negotiated server-side decorations, a title bar with minimize / maximize / close buttons.
//! * `Mode::Tiling`: master and stack: the oldest window left, the others stacked on the right.
//!
//! Everything that is drawn or hit-tested comes from `frame_items`: surfaces, solid rectangles (borders, bars, buttons; some with a hit meaning,
//! some only a resize zone) and scaled thumbnails (switcher).

use crate::compositor::{Surf, SurfaceData};
use crate::state::State;
use crate::xdg::{self, Placed, Rect, Role};
use std::collections::HashMap;
use std::time::{Duration, Instant};
use wayland_protocols::xdg::shell::server::xdg_toplevel;
use wayland_server::protocol::wl_surface::WlSurface;
use wayland_server::Resource;

pub const TITLE_H: i32 = 26;
/// the title font's line height in logical pixels
const TITLE_FONT: f32 = 16.0;
pub const BORDER: i32 = 2;
pub const GAP: i32 = 6;
/// width of the resize zone outside the border
pub const GRAB: i32 = 6;
pub const WORKSPACES: u8 = 4;
const MIN_W: i32 = 100;
const MIN_H: i32 = 60;
const STEP: i32 = 32;

pub const EDGE_L: u32 = 1;
pub const EDGE_R: u32 = 2;
pub const EDGE_T: u32 = 4;
pub const EDGE_B: u32 = 8;
/// `Drag::edges` of a tiling swap drag
const SWAP: u32 = 0x100;

const ACCENT: [u8; 4] = [0xff, 0x9e, 0x4a, 0xff]; // BGRA: #4a9eff
const BORDER_IDLE: [u8; 4] = [0x55, 0x55, 0x55, 0xff];
const BAR_FOCUS: [u8; 4] = [0x3a, 0x2f, 0x2b, 0xff];
const BAR_IDLE: [u8; 4] = [0x28, 0x21, 0x1e, 0xff];
const BTN_CLOSE: [u8; 4] = [0x75, 0x6c, 0xe0, 0xff];
const BTN_MAX: [u8; 4] = [0x79, 0xc3, 0x98, 0xff];
const BTN_MIN: [u8; 4] = [0x7b, 0xc0, 0xe5, 0xff];
const DIM: [u8; 4] = [0x00, 0x00, 0x00, 0xa0];
const PANEL: [u8; 4] = [0x2b, 0x2f, 0x3a, 0xff];

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Mode {
    #[default]
    Full,
    Floating,
    Tiling,
}

/// What the window manager keeps per toplevel (in `XdgState`).
#[derive(Clone, Default)]
pub struct WinState {
    /// content rectangle in logical output coordinates (window geometry, without border and title bar)
    pub rect: Rect,
    pub seq: u64,
    pub workspace: u8,
    pub maximized: bool,
    pub minimized: bool,
    /// floating: a rectangle was chosen (at the first buffer)
    pub placed: bool,
    /// the floating rectangle to go back to after maximizing
    pub saved: Option<Rect>,
    /// the server-side decoration mode was negotiated: the compositor draws the title bar
    pub deco_server: bool,
    /// size and flags of the last configure, so an unchanged layout sends nothing
    pub last_conf: Option<(i32, i32, u32)>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Part {
    Bar,
    Close,
    Maximize,
    Minimize,
    Edge(u32),
}

/// One thing in the frame, back to front.
pub enum Item {
    Surface(Placed),
    /// A solid rectangle (premultiplied BGRA). `hit` makes it a decoration the pointer can grab; alpha 0 = only a hit zone, not drawn.
    Solid { rect: Rect, rgba: [u8; 4], hit: Option<(WlSurface, Part)> },
    /// A window's main surface scaled into `rect` (switcher thumbnail).
    Scaled { surface: WlSurface, rect: Rect },
    /// The wallpaper, covering `rect` (drawn from `State::wallpaper_texture`).
    Image { rect: Rect },
    /// Text from the embedded font: glyph quads in logical coordinates (x, y, w, h) with their atlas rectangle; `alpha` dims it.
    Text { glyphs: Vec<([f32; 4], [f32; 4])>, alpha: f32 },
}

pub enum Hit {
    Surface(WlSurface, f64, f64),
    Deco(WlSurface, Part),
}

pub struct Drag {
    pub win: WlSurface,
    /// 0 = move, otherwise the edges being resized
    pub edges: u32,
    pub start: (f64, f64),
    pub rect: Rect,
}

pub struct Switcher {
    pub order: Vec<WlSurface>,
    pub idx: usize,
}

#[derive(Default)]
pub struct Wm {
    pub mode: Mode,
    pub workspace: u8,
    pub seq: u64,
    pub drag: Option<Drag>,
    pub switcher: Option<Switcher>,
    /// keys whose press ran a shortcut: their release is not passed to the client either
    pub swallowed: Vec<u32>,
    /// 1x1 textures for solid rectangles, by colour
    pub solid: HashMap<[u8; 4], crate::render::TexId>,
    pub last_click: Option<(Instant, WlSurface)>,
}

fn surf(s: &WlSurface) -> std::sync::MutexGuard<'_, Surf> {
    s.data::<SurfaceData>().expect("wl_surface data").0.lock().unwrap()
}

fn inset(r: Rect, d: i32) -> Rect {
    (r.0 + d, r.1 + d, (r.2 - 2 * d).max(1), (r.3 - 2 * d).max(1))
}

fn contains(r: Rect, x: f64, y: f64) -> bool {
    x >= r.0 as f64 && y >= r.1 as f64 && x < (r.0 + r.2) as f64 && y < (r.1 + r.3) as f64
}

/// A new toplevel maps: its window state (called from the commit, with the surface locked).
pub fn init_window(state: &mut State, s: &mut Surf) {
    state.wm.seq += 1;
    s.xdg.win.seq = state.wm.seq;
    s.xdg.win.workspace = state.wm.workspace;
    s.xdg.win.minimized = false;
    let (w, h) = s.xdg.geometry.map(|g| (g.2, g.3)).unwrap_or_else(|| s.logical_size());
    let (ux, uy, uw, uh) = state.usable_area();
    let (w, h) = (w.min(uw).max(1), h.min(uh).max(1));
    // cascade: every window a little further down and right
    let k = (state.toplevels.len() as i32 - 1).max(0).rem_euclid(6); // the window is already in the list
    let (x, y) = (ux + 24 + 28 * k, uy + TITLE_H + 20 + 28 * k);
    let x = x.min(ux + uw - w).max(ux);
    let y = y.min(uy + uh - h).max(uy + TITLE_H);
    s.xdg.win.rect = (x, y, w, h);
    s.xdg.win.placed = true;
}

/// The first configure of a toplevel (its first commit, with the surface locked): the full layout gives it the usable area, a floating window
/// is free to choose its size.
pub fn initial_configure(state: &mut State, surface: &WlSurface, s: &mut Surf) {
    let serial = state.next_serial();
    let (_, _, uw, uh) = state.usable_area();
    let size = if state.wm.mode == Mode::Floating { (0, 0) } else { (uw, uh) };
    let Role::Toplevel(tl) = s.xdg.role_clone() else { return };
    let states = state.window_states(surface, s, &tl);
    let flags = states.iter().fold(0u32, |a, v| a | (1 << (*v).min(31)));
    s.xdg.win.last_conf = Some((size.0, size.1, flags));
    s.xdg.initial_sent = true;
    xdg::emit_toplevel_configure(s, size, states, serial);
}

impl State {
    // ---- which windows are shown, where ------------------------------------------------------------------------------------------------

    /// Toplevels shown now, back to front: the current workspace, not minimized. In `Full` only the newest.
    pub fn visible_windows(&self) -> Vec<WlSurface> {
        let v: Vec<WlSurface> = self.toplevels.iter().filter(|s| {
            let st = surf(s);
            st.xdg.win.workspace == self.wm.workspace && !st.xdg.win.minimized
        }).cloned().collect();
        if self.wm.mode == Mode::Full {
            v.last().cloned().into_iter().collect()
        } else {
            v
        }
    }

    fn wants_bar(&self, s: &Surf) -> bool {
        self.wm.mode != Mode::Full && s.xdg.win.deco_server && !s.xdg.fullscreen
    }

    /// Content rectangle (and whether a title bar goes above it) of every shown window, back to front.
    pub fn layout_rects(&self) -> Vec<(WlSurface, Rect, bool)> {
        let vis = self.visible_windows();
        let (ow, oh) = self.logical_output();
        let usable = self.usable_area();
        let mut out = vec![];
        match self.wm.mode {
            Mode::Full | Mode::Floating => {
                for s in vis {
                    let st = surf(&s);
                    if st.xdg.fullscreen {
                        out.push((s.clone(), (0, 0, ow, oh), false));
                        continue;
                    }
                    let bar = self.wants_bar(&st);
                    let r = if self.wm.mode == Mode::Full {
                        usable
                    } else if st.xdg.win.maximized {
                        let t = if bar { TITLE_H } else { 0 };
                        (usable.0, usable.1 + t, usable.2, (usable.3 - t).max(1))
                    } else {
                        st.xdg.win.rect
                    };
                    out.push((s.clone(), r, bar));
                }
            }
            Mode::Tiling => {
                let mut tiled: Vec<(u64, WlSurface)> = vis.iter().map(|s| (surf(s).xdg.win.seq, s.clone())).collect();
                tiled.sort_by_key(|t| t.0);
                let area = inset(usable, GAP);
                let n = tiled.len() as i32;
                let mut tiles: Vec<(WlSurface, Rect)> = vec![];
                for (i, (_, s)) in tiled.iter().enumerate() {
                    let i = i as i32;
                    let r = if n == 1 {
                        area
                    } else if i == 0 {
                        (area.0, area.1, (area.2 - GAP) / 2, area.3)
                    } else {
                        let x = area.0 + (area.2 - GAP) / 2 + GAP;
                        let h = (area.3 - (n - 2) * GAP) / (n - 1);
                        (x, area.1 + (i - 1) * (h + GAP), area.0 + area.2 - x, h)
                    };
                    tiles.push((s.clone(), r));
                }
                for s in vis {
                    let st = surf(&s);
                    let tile = tiles.iter().find(|t| t.0 == s).map(|t| t.1).unwrap_or(usable);
                    if st.xdg.fullscreen {
                        out.push((s.clone(), (0, 0, ow, oh), false));
                        continue;
                    }
                    let bar = self.wants_bar(&st);
                    let c = inset(tile, BORDER);
                    let t = if bar { TITLE_H } else { 0 };
                    out.push((s.clone(), (c.0, c.1 + t, c.2, (c.3 - t).max(1)), bar));
                }
            }
        }
        out
    }

    pub(crate) fn content_rect_of(&self, surface: &WlSurface) -> Option<(Rect, bool)> {
        self.content_rect(surface)
    }

    fn content_rect(&self, surface: &WlSurface) -> Option<(Rect, bool)> {
        self.layout_rects().into_iter().find(|l| &l.0 == surface).map(|l| (l.1, l.2))
    }

    // ---- configure ---------------------------------------------------------------------------------------------------------------------

    /// The states a window is configured with.
    fn window_states(&self, surface: &WlSurface, s: &Surf, tl: &xdg_toplevel::XdgToplevel) -> Vec<u32> {
        use xdg_toplevel::State as S;
        let focused = self.seat.keyboard_focus() == Some(surface);
        let mut v = vec![];
        if self.wm.mode == Mode::Full {
            v.push(S::Maximized as u32);
            v.push(S::Activated as u32);
        } else {
            if s.xdg.win.maximized || s.xdg.fullscreen {
                v.push(S::Maximized as u32);
            }
            if focused {
                v.push(S::Activated as u32);
            }
            if self.wm.mode == Mode::Tiling && tl.version() >= 2 {
                v.extend([S::TiledLeft as u32, S::TiledRight as u32, S::TiledTop as u32, S::TiledBottom as u32]);
            }
        }
        if s.xdg.fullscreen {
            v.push(S::Fullscreen as u32);
        }
        v
    }

    /// Sends the toplevel configure for the window's current target size; unless `force`, only when size or states changed.
    pub fn configure_window(&mut self, surface: &WlSurface, force: bool) {
        if surf(surface).xwl.is_some() {
            return self.xwayland_configure(surface, force);
        }
        let target = self.content_rect(surface);
        let floating_free = self.wm.mode == Mode::Floating && !surf(surface).xdg.win.placed;
        let size = if floating_free { (0, 0) } else { target.map(|t| (t.0 .2, t.0 .3)).unwrap_or_else(|| {
            let (_, _, w, h) = self.usable_area();
            (w, h)
        }) };
        let serial = self.next_serial();
        let mut s = surf(surface);
        let Role::Toplevel(tl) = s.xdg.role_clone() else { return };
        let states = self.window_states(surface, &s, &tl);
        let flags = states.iter().fold(0u32, |a, v| a | (1 << (*v).min(31)));
        if !force && s.xdg.initial_sent && s.xdg.win.last_conf == Some((size.0, size.1, flags)) {
            return;
        }
        s.xdg.win.last_conf = Some((size.0, size.1, flags));
        s.xdg.initial_sent = true;
        xdg::emit_toplevel_configure(&mut s, size, states, serial);
    }

    /// Configures every shown window whose target changed.
    pub fn configure_all(&mut self) {
        for s in self.visible_windows() {
            self.configure_window(&s, false);
        }
    }

    /// The usable area changed (a panel appeared or went).
    pub fn windows_usable_changed(&mut self) {
        self.configure_all();
    }

    /// The keyboard focus moved between windows: their Activated state changes. Deferred to the next tick: this runs while a window
    /// that is being committed may still be locked.
    pub fn windows_focus_changed(&mut self, _old: Option<&WlSurface>, new: Option<&WlSurface>) {
        self.xwayland_focus(new);
        if self.wm.mode != Mode::Full {
            self.relayout = true;
            self.dirty = true;
        }
    }

    // ---- what is on screen -------------------------------------------------------------------------------------------------------------

    fn push_window(&self, surface: &WlSurface, rect: Rect, bar: bool, out: &mut Vec<Item>) {
        let focused = self.seat.keyboard_focus() == Some(surface);
        let (full, maximized, fullscreen, geo, size) = {
            let s = surf(surface);
            (self.wm.mode == Mode::Full, s.xdg.win.maximized, s.xdg.fullscreen, s.xdg.geometry, s.logical_size())
        };
        if !full && !fullscreen {
            let colour = if focused { ACCENT } else { BORDER_IDLE };
            let top = if bar { TITLE_H } else { 0 };
            let outer = (rect.0 - BORDER, rect.1 - top - BORDER, rect.2 + 2 * BORDER, rect.3 + top + 2 * BORDER);
            // the four borders: only around windows the compositor decorates; a window that draws its own frame (GTK, Qt client-side
            // decorations) keeps that look, with invisible resize zones around it
            // (tiling has no bars: the border is the only focus indicator there)
            if bar || self.wm.mode == Mode::Tiling {
                out.push(Item::Solid { rect: (outer.0, outer.1, outer.2, BORDER), rgba: colour, hit: None });
                out.push(Item::Solid { rect: (outer.0, outer.1 + outer.3 - BORDER, outer.2, BORDER), rgba: colour, hit: None });
                out.push(Item::Solid { rect: (outer.0, outer.1, BORDER, outer.3), rgba: colour, hit: None });
                out.push(Item::Solid { rect: (outer.0 + outer.2 - BORDER, outer.1, BORDER, outer.3), rgba: colour, hit: None });
            }
            if bar {
                let b = (rect.0, rect.1 - TITLE_H, rect.2, TITLE_H);
                out.push(Item::Solid { rect: b, rgba: if focused { BAR_FOCUS } else { BAR_IDLE }, hit: Some((surface.clone(), Part::Bar)) });
                let close = (b.0 + b.2 - 6 - 14, b.1 + 6, 14, 14);
                let max = (close.0 - 20, close.1, 14, 14);
                let min = (max.0 - 20, max.1, 14, 14);
                out.push(Item::Solid { rect: close, rgba: BTN_CLOSE, hit: Some((surface.clone(), Part::Close)) });
                out.push(Item::Solid { rect: max, rgba: BTN_MAX, hit: Some((surface.clone(), Part::Maximize)) });
                out.push(Item::Solid { rect: min, rgba: BTN_MIN, hit: Some((surface.clone(), Part::Minimize)) });
                // the title, left aligned, cut before the buttons
                let title = surf(surface).xdg.title.clone();
                if !title.is_empty() {
                    let font = crate::font::font();
                    let scale = TITLE_FONT / font.line_height as f32;
                    let avail = ((min.0 - 8 - (b.0 + 8)).max(0) as f32 / scale) as u32;
                    let top = b.1 as f32 + (TITLE_H as f32 - TITLE_FONT) / 2.0;
                    let glyphs = font
                        .layout(&title, avail)
                        .into_iter()
                        .map(|g| ([(b.0 + 8) as f32 + g.x * scale, top + g.y * scale, g.w * scale, g.h * scale], g.uv))
                        .collect::<Vec<_>>();
                    if !glyphs.is_empty() {
                        out.push(Item::Text { glyphs, alpha: if focused { 1.0 } else { 0.65 } });
                    }
                }
            }
            // resize zones around the floating, not maximized window (corners first: they win)
            if self.wm.mode == Mode::Floating && !maximized {
                let o = (outer.0 - GRAB, outer.1 - GRAB, outer.2 + 2 * GRAB, outer.3 + 2 * GRAB);
                let c = 2 * GRAB + BORDER;
                let zones = [
                    ((o.0, o.1, c, c), EDGE_L | EDGE_T),
                    ((o.0 + o.2 - c, o.1, c, c), EDGE_R | EDGE_T),
                    ((o.0, o.1 + o.3 - c, c, c), EDGE_L | EDGE_B),
                    ((o.0 + o.2 - c, o.1 + o.3 - c, c, c), EDGE_R | EDGE_B),
                    ((o.0, o.1, o.2, GRAB), EDGE_T),
                    ((o.0, o.1 + o.3 - GRAB, o.2, GRAB), EDGE_B),
                    ((o.0, o.1, GRAB, o.3), EDGE_L),
                    ((o.0 + o.2 - GRAB, o.1, GRAB, o.3), EDGE_R),
                ];
                // pushed after the window so they sit above the windows below, the window's own surface still above them
                for (r, e) in zones.iter().rev() {
                    out.push(Item::Solid { rect: *r, rgba: [0, 0, 0, 0], hit: Some((surface.clone(), Part::Edge(*e))) });
                }
            }
        }
        // the surface tree
        let g = geo.map(|g| (g.0, g.1)).unwrap_or((0, 0));
        let gsize = geo.map(|g| (g.2, g.3)).unwrap_or(size);
        let origin = if full { (rect.0 + ((rect.2 - gsize.0) / 2).max(0), rect.1 + ((rect.3 - gsize.1) / 2).max(0)) } else { (rect.0, rect.1) };
        let mut placed = vec![];
        crate::subsurface::expand(surface, (origin.0 - g.0, origin.1 - g.1), origin, &mut placed);
        out.extend(placed.into_iter().map(Item::Surface));
    }

    /// Everything on screen, back to front: background and bottom layers, windows with their decorations, top and overlay layers, popups, switcher.
    pub fn frame_items(&self) -> Vec<Item> {
        use crate::layer::{BACKGROUND_LAYER, BOTTOM_LAYER, OVERLAY_LAYER, TOP_LAYER};
        if self.session_locked() {
            // black, and the lock surface once the locker has put one up
            let (w, h) = self.logical_output();
            let mut items = vec![Item::Solid { rect: (0, 0, w, h), rgba: [0, 0, 0, 0xff], hit: None }];
            if let Some(s) = self.lock_surface() {
                let mut placed = vec![];
                crate::subsurface::expand(&s, (0, 0), (0, 0), &mut placed);
                items.extend(placed.into_iter().map(Item::Surface));
            }
            return items;
        }
        let mut items: Vec<Item> = vec![];
        if self.wallpaper {
            let (ow, oh) = self.logical_output();
            items.push(Item::Image { rect: (0, 0, ow, oh) });
        }
        let mut surfaces: Vec<Placed> = vec![];
        self.push_layers(&[BACKGROUND_LAYER, BOTTOM_LAYER], &mut surfaces);
        items.extend(surfaces.drain(..).map(Item::Surface));
        for (s, rect, bar) in self.layout_rects() {
            self.push_window(&s, rect, bar, &mut items);
        }
        self.push_layers(&[TOP_LAYER, OVERLAY_LAYER], &mut surfaces);
        items.extend(surfaces.drain(..).map(Item::Surface));
        // override-redirect X11 windows (menus, tooltips) sit where X put them
        for (u, r) in self.unmanaged_x11() {
            let mut placed = vec![];
            crate::subsurface::expand(&u, (r.x, r.y), (r.x, r.y), &mut placed);
            items.extend(placed.into_iter().map(Item::Surface));
        }
        // popups hang below their parent's place in the tree: found through the items so far
        for p in &self.popups {
            let (parent, rect) = match &surf(p).xdg.role {
                Role::Popup(pp) => (pp.parent.clone(), pp.rect),
                _ => continue,
            };
            let Some(po) = items.iter().find_map(|i| match i {
                Item::Surface(q) if q.surface == parent => Some(q.origin),
                _ => None,
            }) else { continue };
            let origin = (po.0 + rect.0, po.1 + rect.1);
            let g = surf(p).xdg.geometry.map(|g| (g.0, g.1)).unwrap_or((0, 0));
            let mut placed = vec![];
            crate::subsurface::expand(p, (origin.0 - g.0, origin.1 - g.1), origin, &mut placed);
            items.extend(placed.into_iter().map(Item::Surface));
        }
        if self.wm.switcher.is_some() {
            self.push_switcher(&mut items);
        }
        items
    }

    /// The thumbnails strip of the Alt+Tab switcher over a dimmed screen.
    fn push_switcher(&self, items: &mut Vec<Item>) {
        let Some(sw) = &self.wm.switcher else { return };
        let (ow, oh) = self.logical_output();
        items.push(Item::Solid { rect: (0, 0, ow, oh), rgba: DIM, hit: None });
        let n = sw.order.len() as i32;
        if n == 0 {
            return;
        }
        let margin = 12;
        let cell_w = ((ow - margin * (n + 1)) / n).clamp(40, 220);
        let cell_h = (cell_w * 3 / 4).min(oh - 2 * margin).max(30);
        let total = n * cell_w + (n - 1) * margin;
        let (x0, y0) = ((ow - total) / 2, (oh - cell_h) / 2);
        for (i, w) in sw.order.iter().enumerate() {
            let x = x0 + i as i32 * (cell_w + margin);
            let sel = i == sw.idx;
            let pad = if sel { 4 } else { 1 };
            let colour = if sel { ACCENT } else { BORDER_IDLE };
            items.push(Item::Solid { rect: (x - pad, y0 - pad, cell_w + 2 * pad, cell_h + 2 * pad), rgba: colour, hit: None });
            items.push(Item::Solid { rect: (x, y0, cell_w, cell_h), rgba: PANEL, hit: None });
            // the window's picture, kept in proportion inside the cell
            let (sw_, sh_) = surf(w).logical_size();
            if sw_ > 0 && sh_ > 0 {
                let k = (cell_w as f64 / sw_ as f64).min(cell_h as f64 / sh_ as f64);
                let (tw, th) = ((sw_ as f64 * k) as i32, (sh_ as f64 * k) as i32);
                items.push(Item::Scaled { surface: w.clone(), rect: (x + (cell_w - tw) / 2, y0 + (cell_h - th) / 2, tw, th) });
            }
        }
    }

    /// The surfaces of the frame (what input, popups and frame callbacks care about).
    pub fn scene(&self) -> Vec<Placed> {
        self.frame_items().into_iter().filter_map(|i| if let Item::Surface(p) = i { Some(p) } else { None }).collect()
    }

    /// The topmost thing under a point: a surface (with surface-local coordinates) or a decoration of a window.
    pub fn hit_test(&self, x: f64, y: f64) -> Option<Hit> {
        for item in self.frame_items().into_iter().rev() {
            match item {
                Item::Surface(p) => {
                    let s = surf(&p.surface);
                    let (lx, ly) = (x - p.pos.0 as f64, y - p.pos.1 as f64);
                    let (w, h) = s.logical_size();
                    if lx >= 0.0 && ly >= 0.0 && lx < w as f64 && ly < h as f64 && crate::compositor::region_contains(&s.input, lx, ly) {
                        return Some(Hit::Surface(p.surface.clone(), lx, ly));
                    }
                }
                Item::Solid { rect, hit: Some((w, part)), .. } if contains(rect, x, y) => return Some(Hit::Deco(w, part)),
                // the switcher dims and blocks everything below it
                Item::Solid { rect, rgba, hit: None } if rgba == DIM && contains(rect, x, y) => return None,
                _ => {}
            }
        }
        None
    }

    /// A 1x1 texture of one colour, created on first use.
    pub fn solid_tex(&mut self, rgba: [u8; 4]) -> Option<crate::render::TexId> {
        if let Some(t) = self.wm.solid.get(&rgba) {
            return Some(*t);
        }
        let r = self.renderer.as_mut()?;
        let tex = r.create_tex(1, 1, rgba[3] == 255).ok()?;
        // premultiplied
        let a = rgba[3] as u32;
        let px = [(rgba[0] as u32 * a / 255) as u8, (rgba[1] as u32 * a / 255) as u8, (rgba[2] as u32 * a / 255) as u8, rgba[3]];
        r.upload(tex, 4, &px).ok()?;
        self.wm.solid.insert(rgba, tex);
        Some(tex)
    }

    /// The font atlas as a texture, uploaded on first use.
    pub fn font_tex(&mut self) -> Option<crate::render::TexId> {
        if let Some(t) = self.font_tex {
            return Some(t);
        }
        let f = crate::font::font();
        let r = self.renderer.as_mut()?;
        let tex = r.create_tex(f.atlas_w, f.atlas_h, false).ok()?;
        r.upload(tex, f.atlas_w as usize * 4, &f.bgra()).ok()?;
        self.font_tex = Some(tex);
        Some(tex)
    }

    // ---- focus, stacking ----------------------------------------------------------------------------------------------------------------

    /// The window that has the keyboard, or else the top shown window.
    pub fn focused_window(&self) -> Option<WlSurface> {
        self.seat.keyboard_focus().filter(|f| self.toplevels.contains(f)).cloned().or_else(|| self.visible_windows().last().cloned())
    }

    /// Brings a window to the front and gives it the keyboard (a click, activation, the switcher): on its workspace, not minimized.
    pub fn focus_window(&mut self, surface: &WlSurface) {
        if !self.toplevels.contains(surface) {
            return;
        }
        let (ws, was_min) = {
            let mut s = surf(surface);
            let m = s.xdg.win.minimized;
            s.xdg.win.minimized = false;
            (s.xdg.win.workspace, m)
        };
        let ws_changed = ws != self.wm.workspace;
        self.wm.workspace = ws;
        let was_top = self.toplevels.last() == Some(surface);
        if !was_top {
            self.toplevels.retain(|s| s != surface);
            self.toplevels.push(surface.clone());
        }
        if self.seat.keyboard_focus() != Some(surface) {
            if !self.has_exclusive_layer() {
                crate::seat::set_keyboard_focus(self, Some(surface.clone()));
            }
        }
        if !was_top || was_min || ws_changed {
            self.configure_all();
        }
        self.dirty = true;
    }

    pub fn raise_toplevel(&mut self, surface: &WlSurface) {
        self.focus_window(surface);
    }

    /// The next (or previous) window in stacking order gets the focus.
    fn cycle_focus(&mut self, forward: bool) {
        let vis = self.visible_windows();
        if vis.len() < 2 {
            return;
        }
        // stacking order changes with every focus: cycle through creation order instead, so repeated presses visit every window
        let mut by_seq: Vec<(u64, WlSurface)> = vis.iter().map(|s| (surf(s).xdg.win.seq, s.clone())).collect();
        by_seq.sort_by_key(|t| t.0);
        let cur = self.focused_window().and_then(|f| by_seq.iter().position(|t| t.1 == f)).unwrap_or(0);
        let n = by_seq.len();
        let next = if forward { (cur + 1) % n } else { (cur + n - 1) % n };
        let target = by_seq[next].1.clone();
        self.focus_window(&target);
    }

    // ---- window actions ----------------------------------------------------------------------------------------------------------------

    pub fn close_window(&mut self, surface: &WlSurface) {
        if self.xwayland_close(surface) {
            return;
        }
        if let Role::Toplevel(tl) = &surf(surface).xdg.role {
            tl.close();
        }
    }

    pub fn toggle_maximize(&mut self, surface: &WlSurface) {
        {
            let mut s = surf(surface);
            let rect = s.xdg.win.rect;
            if s.xdg.win.maximized {
                s.xdg.win.maximized = false;
                if let Some(r) = s.xdg.win.saved.take() {
                    s.xdg.win.rect = r;
                }
            } else {
                s.xdg.win.saved = Some(rect);
                s.xdg.win.maximized = true;
            }
        }
        self.configure_window(surface, true);
        self.dirty = true;
    }

    pub fn minimize_window(&mut self, surface: &WlSurface) {
        surf(surface).xdg.win.minimized = true;
        if self.seat.keyboard_focus() == Some(surface) {
            let next = self.visible_windows().last().cloned();
            crate::seat::set_keyboard_focus(self, next);
        }
        self.configure_all();
        self.dirty = true;
    }

    pub fn toggle_fullscreen(&mut self, surface: &WlSurface) {
        {
            let mut s = surf(surface);
            s.xdg.fullscreen = !s.xdg.fullscreen;
        }
        self.configure_window(surface, true);
        self.dirty = true;
    }

    /// Floating: the window takes the left or right half of the usable area.
    fn snap(&mut self, surface: &WlSurface, right: bool) {
        if self.wm.mode != Mode::Floating {
            return;
        }
        let (ux, uy, uw, uh) = self.usable_area();
        {
            let mut s = surf(surface);
            let bar = if s.xdg.win.deco_server { TITLE_H } else { 0 };
            let w = uw / 2 - 2 * BORDER;
            s.xdg.win.maximized = false;
            s.xdg.win.rect = (if right { ux + uw / 2 + BORDER } else { ux + BORDER }, uy + bar + BORDER, w, uh - bar - 2 * BORDER);
        }
        self.configure_window(surface, true);
        self.dirty = true;
    }

    /// Floating: moves or resizes the focused window by a fixed step.
    fn nudge(&mut self, surface: &WlSurface, dx: i32, dy: i32, resize: bool) {
        if self.wm.mode != Mode::Floating {
            return;
        }
        {
            let mut s = surf(surface);
            let r = &mut s.xdg.win.rect;
            if resize {
                r.2 = (r.2 + dx).max(MIN_W);
                r.3 = (r.3 + dy).max(MIN_H);
            } else {
                r.0 += dx;
                r.1 += dy;
            }
        }
        self.configure_window(surface, true);
        self.dirty = true;
    }

    pub fn set_mode(&mut self, mode: Mode) {
        if self.wm.mode == mode {
            return;
        }
        self.wm.mode = mode;
        self.wm.drag = None;
        self.wm.switcher = None;
        // windows that mapped while the layout was "full" never chose a rectangle: do it now
        for s in self.toplevels.clone() {
            let mut st = surf(&s);
            if !st.xdg.win.placed {
                let (ux, uy, uw, uh) = self.usable_area();
                let (w, h) = st.xdg.geometry.map(|g| (g.2, g.3)).unwrap_or_else(|| st.logical_size());
                let (w, h) = (w.min(uw).max(1), h.min(uh).max(1));
                st.xdg.win.rect = (ux + (uw - w) / 2, uy + TITLE_H + (uh - h - TITLE_H).max(0) / 2, w, h);
                st.xdg.win.placed = true;
            }
        }
        for s in self.toplevels.clone() {
            self.configure_window(&s, true);
        }
        self.dirty = true;
    }

    pub fn switch_workspace(&mut self, n: u8) {
        if n >= WORKSPACES || n == self.wm.workspace {
            return;
        }
        self.wm.workspace = n;
        let top = self.visible_windows().last().cloned();
        if !self.has_exclusive_layer() {
            crate::seat::set_keyboard_focus(self, top);
        }
        self.configure_all();
        self.dirty = true;
    }

    fn send_to_workspace(&mut self, surface: &WlSurface, n: u8) {
        if n >= WORKSPACES {
            return;
        }
        surf(surface).xdg.win.workspace = n;
        if n != self.wm.workspace && self.seat.keyboard_focus() == Some(surface) {
            let top = self.visible_windows().last().cloned();
            crate::seat::set_keyboard_focus(self, top);
        }
        self.configure_all();
        self.dirty = true;
    }

    // ---- the switcher -------------------------------------------------------------------------------------------------------------------

    fn open_switcher(&mut self, forward: bool) {
        // most recently used first: the stacking order, topmost first
        let order: Vec<WlSurface> = self.toplevels.iter().rev().cloned().collect();
        if order.len() < 2 {
            return;
        }
        let idx = if forward { 1 } else { order.len() - 1 };
        self.wm.switcher = Some(Switcher { order, idx });
        self.dirty = true;
    }

    fn advance_switcher(&mut self, forward: bool) {
        if let Some(sw) = self.wm.switcher.as_mut() {
            let n = sw.order.len();
            sw.idx = if forward { (sw.idx + 1) % n } else { (sw.idx + n - 1) % n };
            self.dirty = true;
        }
    }

    fn close_switcher(&mut self, commit: bool) {
        let Some(sw) = self.wm.switcher.take() else { return };
        self.dirty = true;
        if commit {
            if let Some(w) = sw.order.get(sw.idx).cloned() {
                self.focus_window(&w);
            }
        }
    }

    // ---- keyboard ----------------------------------------------------------------------------------------------------------------------

    /// Compositor shortcuts. Returns true when the key event belongs to the compositor (not passed to the client).
    pub fn wm_key(&mut self, key: u32, pressed: bool) -> bool {
        if self.session_locked() {
            return false; // no shortcuts over a lock screen
        }
        const KEY_ESC: u32 = 1;
        const KEY_TAB: u32 = 15;
        let m = self.seat.mods.depressed;
        let sup = m & crate::keymap::SUPER != 0;
        let alt = m & crate::keymap::ALT != 0;
        let shift = m & crate::keymap::SHIFT != 0;
        let ctrl = m & crate::keymap::CTRL != 0;
        let is_mod = matches!(key, 42 | 54 | 29 | 97 | 56 | 100 | 125 | 126);
        if !pressed {
            if let Some(i) = self.wm.swallowed.iter().position(|k| *k == key) {
                self.wm.swallowed.remove(i);
                return true;
            }
            // letting go of Alt/Super ends the switcher
            if self.wm.switcher.is_some() && is_mod && !sup && !alt {
                self.close_switcher(true);
            }
            return false;
        }
        if self.wm.switcher.is_some() && !is_mod {
            match key {
                KEY_TAB => self.advance_switcher(!shift),
                KEY_ESC => self.close_switcher(false),
                _ => {}
            }
            self.wm.swallowed.push(key);
            return true;
        }
        let handled = match key {
            KEY_TAB if sup || alt => {
                self.open_switcher(!shift);
                true
            }
            _ if !sup => false,
            16 => { // Q
                if let Some(w) = self.focused_window() { self.close_window(&w); }
                true
            }
            33 => { // F
                if let Some(w) = self.focused_window() { self.toggle_fullscreen(&w); }
                true
            }
            20 => { // T
                let next = match self.wm.mode { Mode::Full => Mode::Floating, Mode::Floating => Mode::Tiling, Mode::Tiling => Mode::Full };
                self.set_mode(next);
                true
            }
            103 if !shift && !ctrl => { // up
                if let Some(w) = self.focused_window() { self.toggle_maximize(&w); }
                true
            }
            108 if !shift && !ctrl => { // down
                if let Some(w) = self.focused_window() { self.minimize_window(&w); }
                true
            }
            105 | 106 => { // left / right
                let right = key == 106;
                match (shift, ctrl, self.focused_window()) {
                    (true, false, Some(w)) => self.nudge(&w, if right { STEP } else { -STEP }, 0, false),
                    (false, true, Some(w)) => self.nudge(&w, if right { STEP } else { -STEP }, 0, true),
                    (false, false, Some(w)) if self.wm.mode == Mode::Floating => self.snap(&w, right),
                    (false, false, _) => self.cycle_focus(right),
                    _ => {}
                }
                true
            }
            103 | 108 => { // shift/ctrl + up/down
                let down = key == 108;
                if let Some(w) = self.focused_window() {
                    self.nudge(&w, 0, if down { STEP } else { -STEP }, ctrl);
                }
                true
            }
            2..=5 => { // 1..4
                let n = (key - 2) as u8;
                if shift {
                    if let Some(w) = self.focused_window() { self.send_to_workspace(&w, n); }
                } else {
                    self.switch_workspace(n);
                }
                true
            }
            _ => false,
        };
        if handled {
            self.wm.swallowed.push(key);
        }
        handled
    }

    /// Commands from outside the keyboard (Android buttons, gestures, tests): "mode:floating", "window:next", "workspace:2" ...
    pub fn wm_command(&mut self, cmd: &str) {
        let (name, arg) = cmd.split_once(':').unwrap_or((cmd, ""));
        // the way out of a lock whose locker died (nothing else may change the windows while locked)
        if (name, arg) == ("session", "unlock") {
            return self.unlock_session();
        }
        if self.session_locked() {
            return;
        }
        let win = self.focused_window();
        match (name, arg) {
            ("wallpaper", spec) => self.set_wallpaper(spec),
            ("mode", "full") => self.set_mode(Mode::Full),
            ("mode", "floating") => self.set_mode(Mode::Floating),
            ("mode", "tiling") => self.set_mode(Mode::Tiling),
            ("mode", "next") => {
                let next = match self.wm.mode { Mode::Full => Mode::Floating, Mode::Floating => Mode::Tiling, Mode::Tiling => Mode::Full };
                self.set_mode(next);
            }
            ("window", "next") => self.cycle_focus(true),
            ("window", "prev") => self.cycle_focus(false),
            ("window", "close") => if let Some(w) = win { self.close_window(&w) },
            ("window", "maximize") => if let Some(w) = win { self.toggle_maximize(&w) },
            ("window", "minimize") => if let Some(w) = win { self.minimize_window(&w) },
            ("window", "fullscreen") => if let Some(w) = win { self.toggle_fullscreen(&w) },
            ("window", "snap-left") => if let Some(w) = win { self.snap(&w, false) },
            ("window", "snap-right") => if let Some(w) = win { self.snap(&w, true) },
            ("switcher", "open") => self.open_switcher(true),
            ("switcher", "next") => self.advance_switcher(true),
            ("switcher", "commit") => self.close_switcher(true),
            ("switcher", "cancel") => self.close_switcher(false),
            ("workspace", n) => if let Ok(n) = n.parse::<u8>() { self.switch_workspace(n.saturating_sub(1)) },
            ("send", n) => if let (Ok(n), Some(w)) = (n.parse::<u8>(), win) { self.send_to_workspace(&w, n.saturating_sub(1)) },
            _ => {}
        }
    }

    // ---- pointer -----------------------------------------------------------------------------------------------------------------------

    /// Tiling: two windows trade places (their creation order decides who is master and who is where in the stack).
    pub fn swap_tiles(&mut self, a: &WlSurface, b: &WlSurface) {
        let (sa, sb) = (surf(a).xdg.win.seq, surf(b).xdg.win.seq);
        surf(a).xdg.win.seq = sb;
        surf(b).xdg.win.seq = sa;
        self.configure_all();
        self.dirty = true;
    }

    fn start_drag(&mut self, win: &WlSurface, edges: u32) {
        if self.wm.mode == Mode::Tiling && edges == 0 {
            // tiling: dragging by the bar picks the window up; releasing over another tile swaps the two
            let rect = surf(win).xdg.win.rect;
            self.focus_window(win);
            self.wm.drag = Some(Drag { win: win.clone(), edges: SWAP, start: self.seat.pos, rect });
            return;
        }
        if self.wm.mode != Mode::Floating {
            return;
        }
        let rect = {
            let s = surf(win);
            if s.xdg.win.maximized || s.xdg.fullscreen {
                return;
            }
            s.xdg.win.rect
        };
        self.focus_window(win);
        self.wm.drag = Some(Drag { win: win.clone(), edges, start: self.seat.pos, rect });
    }

    /// `xdg_toplevel.move` / `.resize`: the client asks for a grab while a button is down.
    pub fn begin_client_grab(&mut self, win: &WlSurface, edges: u32) {
        log::info!("client move/resize request: edges {edges}, buttons down {}, mode {:?}, maximized {}", self.seat.buttons_down, self.wm.mode as u8, surf(win).xdg.win.maximized);
        if self.seat.buttons_down > 0 {
            self.start_drag(win, edges);
            log::info!("grab started: {}", self.wm.drag.is_some());
            return;
        }
        // no button: a finger on the window asks for the same grab (a GTK header bar dragged by touch)
        if self.seat_wm_touch_busy() {
            return;
        }
        if let Some((id, pos)) = self.seat_touch_of_client(win) {
            self.seat.pos = pos;
            self.start_drag(win, edges);
            if self.wm.drag.is_some() {
                self.seat_set_wm_touch(id, pos);
                self.seat_cancel_touch(id);
            }
        }
    }

    /// A button press/release for the window manager. Returns true when it was consumed (not delivered to a client).
    pub fn wm_pointer_button(&mut self, button: u32, pressed: bool) -> bool {
        const BTN_LEFT: u32 = 0x110;
        const BTN_RIGHT: u32 = 0x111;
        if !pressed {
            let Some(d) = self.wm.drag.take() else { return false };
            if d.edges == SWAP {
                let (x, y) = self.seat.pos;
                let target = self.hit_test(x, y).and_then(|h| match h {
                    Hit::Deco(w, _) => Some(w),
                    Hit::Surface(s, _, _) => self.window_of(&s),
                });
                if let Some(t) = target.filter(|t| *t != d.win && self.toplevels.contains(t)) {
                    self.swap_tiles(&d.win, &t);
                }
            }
            return true;
        }
        let (x, y) = self.seat.pos;
        if self.wm.switcher.is_some() {
            self.close_switcher(false);
            return true;
        }
        let sup = self.seat.mods.depressed & crate::keymap::SUPER != 0;
        let hit = self.hit_test(x, y);
        let win_of = |h: &Hit, s: &State| -> Option<WlSurface> {
            match h {
                Hit::Deco(w, _) => Some(w.clone()),
                Hit::Surface(w, _, _) => s.window_of(w),
            }
        };
        // Super + drag: left moves, right resizes (from the nearest corner)
        if sup && matches!(button, BTN_LEFT | BTN_RIGHT) {
            if let Some(w) = hit.as_ref().and_then(|h| win_of(h, self)) {
                let edges = if button == BTN_LEFT {
                    0
                } else {
                    let (r, _) = self.content_rect(&w).unwrap_or(((0, 0, 1, 1), false));
                    (if x < (r.0 + r.2 / 2) as f64 { EDGE_L } else { EDGE_R }) | (if y < (r.1 + r.3 / 2) as f64 { EDGE_T } else { EDGE_B })
                };
                self.start_drag(&w, edges);
                return self.wm.drag.is_some();
            }
        }
        match hit {
            Some(Hit::Deco(w, part)) if button == BTN_LEFT => {
                self.focus_window(&w);
                match part {
                    Part::Close => self.close_window(&w),
                    Part::Maximize => self.toggle_maximize(&w),
                    Part::Minimize => self.minimize_window(&w),
                    Part::Edge(e) => self.start_drag(&w, e),
                    Part::Bar => {
                        let double = self.wm.last_click.as_ref().is_some_and(|(t, s)| s == &w && t.elapsed() < Duration::from_millis(400));
                        self.wm.last_click = Some((Instant::now(), w.clone()));
                        if double && self.wm.mode == Mode::Floating {
                            self.toggle_maximize(&w);
                        } else {
                            self.start_drag(&w, 0);
                        }
                    }
                }
                true
            }
            Some(Hit::Deco(..)) => true,
            Some(Hit::Surface(s, _, _)) => {
                // clicking a window focuses and raises it; the click still reaches the client
                if let Some(w) = self.window_of(&s) {
                    self.focus_window(&w);
                }
                false
            }
            None => false,
        }
    }

    /// The toplevel a surface belongs to (itself, or the parent window of a subsurface), None for popups and layers.
    pub fn window_of(&self, s: &WlSurface) -> Option<WlSurface> {
        let mut cur = s.clone();
        for _ in 0..16 {
            if self.toplevels.contains(&cur) {
                return Some(cur);
            }
            let parent = surf(&cur).sub.as_ref().map(|i| i.parent.clone());
            match parent {
                Some(p) => cur = p,
                None => return None,
            }
        }
        None
    }

    /// Pointer motion for the window manager: drags and the resize cursor. Returns true while a drag owns the pointer.
    pub fn wm_pointer_motion(&mut self, x: f64, y: f64) -> bool {
        if self.wm.drag.as_ref().is_some_and(|d| d.edges == SWAP) {
            return true; // the picked-up window follows nothing: the pointer is only choosing a target
        }
        if let Some(d) = &self.wm.drag {
            let (dx, dy) = ((x - d.start.0).round() as i32, (y - d.start.1).round() as i32);
            let (win, edges, r0) = (d.win.clone(), d.edges, d.rect);
            let (ux, uy, _, _) = self.usable_area();
            let mut r = r0;
            if edges == 0 {
                r.0 += dx;
                r.1 = (r.1 + dy).max(uy + TITLE_H);
                r.0 = r.0.max(ux - r.2 + 40);
            } else {
                if edges & EDGE_L != 0 {
                    let w = (r0.2 - dx).max(MIN_W);
                    r.0 = r0.0 + r0.2 - w;
                    r.2 = w;
                }
                if edges & EDGE_R != 0 {
                    r.2 = (r0.2 + dx).max(MIN_W);
                }
                if edges & EDGE_T != 0 {
                    let h = (r0.3 - dy).max(MIN_H);
                    r.1 = r0.1 + r0.3 - h;
                    r.3 = h;
                }
                if edges & EDGE_B != 0 {
                    r.3 = (r0.3 + dy).max(MIN_H);
                }
            }
            surf(&win).xdg.win.rect = r;
            // a pure move changes nothing the client must know (xdg: size and states are the same), so no configure per mouse event: that made
            // dragging stutter. A resize does need one, and an X11 window is told its new position.
            if edges != 0 || self.x11_window_of(&win).is_some() {
                self.configure_window(&win, true);
            }
            self.dirty = true;
            return true;
        }
        // over a resize zone: the matching resize cursor (a client's surface is not under the pointer there)
        if let Some(Hit::Deco(_, Part::Edge(e))) = self.hit_test(x, y) {
            let shape = match e {
                e if e == EDGE_L | EDGE_T || e == EDGE_R | EDGE_B => 29,
                e if e == EDGE_R | EDGE_T || e == EDGE_L | EDGE_B => 28,
                e if e & (EDGE_L | EDGE_R) != 0 => 26,
                _ => 27,
            };
            self.seat.cursor = crate::cursor::Cursor::Shape(shape);
        }
        false
    }
}

impl crate::xdg::XdgState {
    /// A clone of the role handle (the toplevel proxy), so the surface can be borrowed while it is used.
    pub fn role_clone(&self) -> Role {
        match &self.role {
            Role::Toplevel(t) => Role::Toplevel(t.clone()),
            Role::None => Role::None,
            Role::Popup(_) => Role::None,
        }
    }
}
