//! zwp_tablet_manager_v2: the stylus as a tablet for clients that ask for it, as a mouse for the others.
mod common;
use twl_core::tablet::{Phase, Stylus};
use twl_core::Input;

fn pen(phase: Phase, x: f64, y: f64, pressure: f64, buttons: u32) -> Input {
    Input::Stylus { time: 7, stylus: Stylus { eraser: false, phase, x, y, pressure, tilt_x: 10.0, tilt_y: -20.0, buttons } }
}

#[test]
fn tablet_client_gets_proximity_motion_pressure_and_buttons() {
    let server = common::spawn_server("twl-tablet", (200, 100), false);
    let mut c = common::Client::connect(&server, false);
    let _win = c.toplevel_filling(100, 50, 0xFF181818); // origin (50, 25)
    c.wait("kb", |a| a.has("kb.enter"));
    let seat = c.tablet_mgr.clone().expect("tablet manager").get_tablet_seat(&c.seat, &c.qh(), ());
    let _ = seat;
    c.wait("tablet and tools announced", |a| a.has("tablet.added") && a.count("tablet.tool_added") == 2);
    c.wait("tool types", |a| a.has("tool.type") && a.has("(Pen)") && a.has("(Eraser)"));

    server.tx.send(pen(Phase::Hover, 70.0, 35.0, 0.0, 0)).unwrap();
    c.wait("proximity in with a position", |a| a.has("tool.in") && a.has("tool.motion 20 10"));
    server.tx.send(pen(Phase::Down, 71.0, 36.0, 0.5, 0)).unwrap();
    c.wait("down, pressure, tilt", |a| a.has("tool.down") && a.has("tool.pressure 32767") && a.has("tool.tilt 10 -20"));
    server.tx.send(pen(Phase::Move, 72.0, 36.0, 1.0, 1)).unwrap();
    c.wait("full pressure and the barrel button", |a| a.has("tool.pressure 65535") && a.has("tool.button 331 down"));
    server.tx.send(pen(Phase::Up, 72.0, 36.0, 0.0, 0)).unwrap();
    c.wait("up and button release", |a| a.has("tool.up") && a.has("tool.button 331 up"));
    server.tx.send(pen(Phase::Out, 72.0, 36.0, 0.0, 0)).unwrap();
    c.wait("out", |a| a.has("tool.out"));
    // a tablet client never sees mouse events from the stylus
    assert_eq!(c.app.count("ptr.button"), 0);
    server.alive();
}

#[test]
fn eraser_is_its_own_tool() {
    let server = common::spawn_server("twl-eraser", (200, 100), false);
    let mut c = common::Client::connect(&server, false);
    let _win = c.toplevel_filling(100, 50, 0xFF181818);
    c.wait("kb", |a| a.has("kb.enter"));
    let _seat = c.tablet_mgr.clone().unwrap().get_tablet_seat(&c.seat, &c.qh(), ());
    c.wait("tools", |a| a.count("tablet.tool_added") == 2);
    server.tx.send(Input::Stylus { time: 1, stylus: Stylus { eraser: true, phase: Phase::Hover, x: 70.0, y: 35.0, pressure: 0.0, tilt_x: 0.0, tilt_y: 0.0, buttons: 0 } }).unwrap();
    c.wait("proximity", |a| a.has("tool.in"));
    // switching to the pen leaves proximity of the eraser first
    server.tx.send(pen(Phase::Hover, 70.0, 35.0, 0.0, 0)).unwrap();
    c.wait("out then in", |a| a.has("tool.out") && a.count("tool.in") == 2);
    server.alive();
}

#[test]
fn client_without_a_tablet_seat_gets_a_mouse() {
    let server = common::spawn_server("twl-stylus-mouse", (200, 100), false);
    let mut c = common::Client::connect(&server, false);
    let _win = c.toplevel_filling(100, 50, 0xFF181818);
    c.wait("kb", |a| a.has("kb.enter"));
    server.tx.send(pen(Phase::Hover, 70.0, 35.0, 0.0, 0)).unwrap();
    c.wait("hover moves the pointer", |a| a.has("ptr.enter 20 10"));
    server.tx.send(pen(Phase::Down, 70.0, 35.0, 0.6, 0)).unwrap();
    c.wait("touch presses the left button", |a| a.has("ptr.button 272 down"));
    server.tx.send(pen(Phase::Move, 75.0, 38.0, 0.6, 1)).unwrap();
    c.wait("drag moves, barrel button is the right button", |a| a.has("ptr.motion 25 13") && a.has("ptr.button 273 down"));
    server.tx.send(pen(Phase::Up, 75.0, 38.0, 0.0, 0)).unwrap();
    c.wait("release", |a| a.has("ptr.button 272 up") && a.has("ptr.button 273 up"));
    server.alive();
}
