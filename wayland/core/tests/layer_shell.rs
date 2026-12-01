//! zwlr_layer_shell_v1: anchoring, sizes, margins, exclusive zones (windows lose the space), keyboard interactivity, drawing order,
//! popups and protocol errors.
mod common;
use common::small::{Anchor, KeyboardInteractivity as Kb, Layer};
use common::LayerOpts;
use twl_core::Input;

const BAR: u32 = 0xFF2040C0;

fn tl_size(c: &common::Client) -> Option<(i32, i32)> {
    c.app.log.iter().rev().find_map(|l| {
        let mut p = l.strip_prefix("tl.configure ")?.split(' ');
        Some((p.next()?.parse().ok()?, p.next()?.parse().ok()?))
    })
}

fn bar(layer: Layer, anchor: Anchor, size: (u32, u32), zone: i32) -> LayerOpts {
    let mut o = LayerOpts::new(layer, anchor, size, BAR);
    o.exclusive = zone;
    o
}

fn at(server: &common::Server, x: usize, y: usize) -> [u8; 4] {
    let (w, _, px) = server.snapshot.lock().unwrap().clone().expect("a frame");
    let i = (y * w as usize + x) * 4;
    px[i..i + 4].try_into().unwrap()
}

fn wait_pixel(server: &common::Server, x: usize, y: usize, want: [u8; 4]) {
    for _ in 0..300 {
        if server.snapshot.lock().unwrap().is_some() && at(server, x, y) == want {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    let have = server.snapshot.lock().unwrap().is_some();
    panic!("pixel ({x}, {y}) is {:?}, wanted {want:?}", have.then(|| at(server, x, y)));
}

#[test]
fn a_top_panel_is_stretched_and_takes_its_exclusive_zone_from_the_window() {
    let server = common::spawn_server("twl-ls-top", (200, 100), false);
    let mut w = common::Client::connect(&server, false);
    let _win = w.toplevel_maximized(100, 50, 0xFF202020);
    assert_eq!(tl_size(&w), Some((200, 100)), "the window fills the output");
    let mut p = common::Client::connect(&server, false);
    let panel = p.layer_surface(bar(Layer::Top, Anchor::Top | Anchor::Left | Anchor::Right, (0, 30), 30));
    assert_eq!(panel.size, (200, 30), "width 0 = stretched between the anchored edges");
    w.wait("the window is smaller", |a| a.log.iter().any(|l| l.starts_with("tl.configure 200 70")));
    server.alive();
}

#[test]
fn exclusive_zones_of_several_panels_add_up_and_a_destroyed_panel_gives_the_space_back() {
    let server = common::spawn_server("twl-ls-zones", (200, 100), false);
    let mut w = common::Client::connect(&server, false);
    let _win = w.toplevel_maximized(100, 50, 0xFF202020);
    let mut a = common::Client::connect(&server, false);
    let top = a.layer_surface(bar(Layer::Top, Anchor::Top | Anchor::Left | Anchor::Right, (0, 20), 20));
    let mut b = common::Client::connect(&server, false);
    let left = b.layer_surface(bar(Layer::Top, Anchor::Left | Anchor::Top | Anchor::Bottom, (40, 0), 40));
    // the left panel starts below the top one: the zones are applied in turn
    assert_eq!(left.size, (40, 80), "the left panel is stretched over what the top panel left");
    w.wait("window = output minus both", |x| x.log.iter().any(|l| l.starts_with("tl.configure 160 80")));
    let mut c3 = common::Client::connect(&server, false);
    let bottom = c3.layer_surface(bar(Layer::Top, Anchor::Bottom | Anchor::Left | Anchor::Right, (0, 10), 10));
    w.wait("and the bottom one", |x| x.log.iter().any(|l| l.starts_with("tl.configure 160 70")));
    top.layer.destroy();
    a.pump();
    w.wait("the top zone is back", |x| x.log.iter().any(|l| l.starts_with("tl.configure 160 90")));
    let _ = (&left, &bottom);
    server.alive();
}

#[test]
fn a_zone_of_minus_one_ignores_other_panels_and_zero_does_not_reserve() {
    let server = common::spawn_server("twl-ls-minus1", (200, 100), false);
    let mut p = common::Client::connect(&server, false);
    let _panel = p.layer_surface(bar(Layer::Top, Anchor::Top | Anchor::Left | Anchor::Right, (0, 30), 30));
    let mut wp = common::Client::connect(&server, false);
    let all = Anchor::Top | Anchor::Bottom | Anchor::Left | Anchor::Right;
    let wallpaper = wp.layer_surface(bar(Layer::Background, all, (0, 0), -1));
    assert_eq!(wallpaper.size, (200, 100), "the whole output, under the panel");
    let mut d = common::Client::connect(&server, false);
    let dock = d.layer_surface(bar(Layer::Top, Anchor::Bottom, (50, 20), 0));
    assert_eq!(dock.size, (50, 20));
    let mut w = common::Client::connect(&server, false);
    let _win = w.toplevel_maximized(100, 50, 0xFF202020);
    assert_eq!(tl_size(&w), Some((200, 70)), "only the panel with a zone reserves space");
    server.alive();
}

#[test]
fn margins_and_edge_anchors_place_the_surface() {
    let server = common::spawn_server("twl-ls-anchor", (128, 128), true);
    let mut c = common::Client::connect(&server, false);
    let mut o = LayerOpts::new(Layer::Top, Anchor::Bottom | Anchor::Right, (20, 20), 0xFFFF0000);
    o.margin = (0, 5, 5, 0); // right 5, bottom 5
    let _corner = c.layer_surface(o);
    // 128x128: the 20x20 surface covers x 103..122, y 103..122
    wait_pixel(&server, 110, 110, [0x00, 0x00, 0xFF, 0xFF]);
    assert_eq!(at(&server, 102, 110), [0, 0, 0, 0xFF], "left of it");
    assert_eq!(at(&server, 123, 110), [0, 0, 0, 0xFF], "the margin to the right");
    assert_eq!(at(&server, 110, 123), [0, 0, 0, 0xFF], "the margin below");
    // no anchor: centred
    let mut m = common::Client::connect(&server, false);
    let _mid = m.layer_surface(LayerOpts::new(Layer::Overlay, Anchor::empty(), (16, 16), 0xFF00FF00));
    wait_pixel(&server, 64, 64, [0x00, 0xFF, 0x00, 0xFF]);
    server.alive();
}

#[test]
fn layers_are_drawn_background_window_top_overlay() {
    let server = common::spawn_server("twl-ls-order", (128, 128), true);
    let all = Anchor::Top | Anchor::Bottom | Anchor::Left | Anchor::Right;
    let mut bg = common::Client::connect(&server, false);
    let mut o = LayerOpts::new(Layer::Background, all, (0, 0), 0xFFFF0000); // red wallpaper
    o.exclusive = -1;
    let _bg = bg.layer_surface(o);
    let mut w = common::Client::connect(&server, false);
    let _win = w.toplevel_filling(64, 64, 0xFF00FF00); // green window, centred (32..96)
    let mut top = common::Client::connect(&server, false);
    let _t = top.layer_surface(LayerOpts::new(Layer::Top, Anchor::empty(), (32, 32), 0xFF0000FF)); // blue, centred (48..80): over the window
    wait_pixel(&server, 64, 64, [0xFF, 0x00, 0x00, 0xFF]);
    assert_eq!(at(&server, 40, 40), [0x00, 0xFF, 0x00, 0xFF], "the window is over the wallpaper");
    assert_eq!(at(&server, 5, 5), [0x00, 0x00, 0xFF, 0xFF], "the wallpaper at the edge (BGRA: red = 00 00 FF)");
    server.alive();
}

#[test]
fn a_size_of_zero_without_both_anchors_is_an_error() {
    let server = common::spawn_server("twl-ls-size", (200, 100), false);
    let mut c = common::Client::connect(&server, false);
    let surface = c.plain_surface();
    let l = c.layer_mgr.clone().unwrap().get_layer_surface(&surface, None, Layer::Top, "x".into(), &c.qh(), ());
    l.set_anchor(Anchor::Top | Anchor::Left); // not both horizontal edges
    l.set_size(0, 20);
    surface.commit();
    assert!(c.queue.roundtrip(&mut c.app).is_err(), "invalid_size");
    server.alive();
}

#[test]
fn a_layer_role_cannot_be_given_to_a_surface_with_another_role_or_a_buffer() {
    let server = common::spawn_server("twl-ls-role", (200, 100), false);
    let mut c = common::Client::connect(&server, false);
    let win = c.toplevel_maximized(100, 50, 0xFF202020);
    c.layer_mgr.clone().unwrap().get_layer_surface(&win.surface, None, Layer::Top, "x".into(), &c.qh(), ());
    assert!(c.queue.roundtrip(&mut c.app).is_err(), "role");
    let mut d = common::Client::connect(&server, false);
    let s = d.plain_surface();
    d.commit_buffer(&s, 10, 10, 0xFF000000);
    d.layer_mgr.clone().unwrap().get_layer_surface(&s, None, Layer::Top, "x".into(), &d.qh(), ());
    assert!(d.queue.roundtrip(&mut d.app).is_err(), "already_constructed");
    server.alive();
}

#[test]
fn an_exclusive_layer_takes_the_keyboard_and_gives_it_back() {
    let server = common::spawn_server("twl-ls-kb", (200, 100), false);
    let mut w = common::Client::connect(&server, false);
    let _win = w.toplevel_maximized(100, 50, 0xFF202020);
    w.wait("window focus", |a| a.has("kb.enter"));
    let mut l = common::Client::connect(&server, false);
    let mut o = bar(Layer::Overlay, Anchor::empty(), (50, 20), 0);
    o.kb = Kb::Exclusive;
    let lock = l.layer_surface(o);
    l.wait("the layer has the keyboard", |a| a.has("kb.enter"));
    w.wait("the window lost it", |a| a.has("kb.leave"));
    // a window that maps now does not take the keyboard from an exclusive layer
    let mut w2 = common::Client::connect(&server, false);
    let _win2 = w2.toplevel_maximized(100, 50, 0xFF303030);
    w2.wait_absent("a second window took the focus", 200, |a| a.has("kb.enter"));
    lock.layer.destroy();
    l.pump();
    w2.wait("the top window gets it back", |a| a.has("kb.enter"));
    server.alive();
}

#[test]
fn an_on_demand_layer_gets_the_keyboard_when_clicked_and_a_none_layer_never() {
    let server = common::spawn_server("twl-ls-demand", (200, 100), false);
    let mut w = common::Client::connect(&server, false);
    let _win = w.toplevel_maximized(100, 50, 0xFF202020);
    w.wait("focus", |a| a.has("kb.enter"));
    let mut p = common::Client::connect(&server, false);
    let mut o = bar(Layer::Top, Anchor::Top | Anchor::Left | Anchor::Right, (0, 20), 20);
    o.kb = Kb::OnDemand;
    let _panel = p.layer_surface(o);
    p.wait_absent("a panel took the keyboard without a click", 100, |a| a.has("kb.enter"));
    server.tx.send(Input::PointerMotion { time: 1, x: 100.0, y: 10.0 }).unwrap();
    p.wait("pointer enter on the panel", |a| a.has("ptr.enter"));
    server.tx.send(Input::PointerButton { time: 2, button: 0x110, pressed: true }).unwrap();
    server.tx.send(Input::PointerButton { time: 3, button: 0x110, pressed: false }).unwrap();
    p.wait("keyboard after the click", |a| a.has("kb.enter"));
    w.wait("the window lost it", |a| a.has("kb.leave"));
    server.alive();
}

#[test]
fn a_popup_of_a_layer_surface_is_placed_relative_to_it() {
    use wayland_protocols::xdg::shell::client::xdg_positioner::{Anchor as PAnchor, Gravity};
    let server = common::spawn_server("twl-ls-popup", (200, 100), false);
    let mut c = common::Client::connect(&server, false);
    let panel = c.layer_surface(bar(Layer::Top, Anchor::Top | Anchor::Left | Anchor::Right, (0, 20), 20));
    let ps = c.plain_surface();
    let xdg = c.xdg_surface_for(&ps);
    let pos = c.positioner(common::PopupOpts { size: (60, 30), anchor_rect: (10, 0, 30, 20), anchor: PAnchor::BottomLeft, gravity: Gravity::BottomRight, adjust: 0, grab: false });
    let popup = xdg.get_popup(None, &pos, &c.qh(), ());
    panel.layer.get_popup(&popup);
    ps.commit(); // the initial commit asks for the configure
    c.pump();
    // the popup hangs below the anchor rectangle (10, 0, 30, 20): bottom left = (10, 20)
    c.wait("popup configure", |a| a.log.iter().any(|l| l.contains("popup.configure") && l.ends_with(" 10 20 60 30")));
    server.alive();
}
