//! ext_session_lock_v1: only the lock surface is shown and gets input while the session is locked.
mod common;
use twl_core::Input;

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

const GREEN: [u8; 4] = [0x00, 0xFF, 0x00, 0xFF];
const BLUE: [u8; 4] = [0xFF, 0x00, 0x00, 0xFF];

#[test]
fn gpu_a_locked_session_shows_only_the_lock_surface_and_unlocks() {
    let server = common::spawn_server("twl-lock", (200, 100), true);
    let mut app = common::Client::connect(&server, false);
    app.toplevel_filling(200, 100, 0xFF00FF00); // a green window fills the output
    app.wait("focus", |a| a.has("kb.enter"));
    wait_pixel(&server, 100, 50, GREEN);

    let mut locker = common::Client::connect(&server, false);
    let (lock, _ls, _surface) = locker.lock_session(0xFF0000FF); // blue
    locker.wait("locked", |a| a.has("lock.locked"));
    wait_pixel(&server, 100, 50, BLUE);
    // the window lost the keyboard to the lock surface
    app.wait("window loses the keyboard", |a| a.has("kb.leave"));
    locker.wait("locker has the keyboard", |a| a.has("kb.enter"));
    // shortcuts do nothing: Super+Q would close the window
    for (k, down) in [(125, true), (16, true), (16, false), (125, false)] {
        server.tx.send(Input::Key { time: 1, key: k, pressed: down }).unwrap();
    }
    server.inspect(|_| ());
    app.pump();
    assert!(!app.app.has("tl.close"), "no compositor shortcut while locked");

    // a second locker is refused while the first one is alive
    let mut second = common::Client::connect(&server, false);
    let _l2 = second.lock_mgr.clone().unwrap().lock(&second.qh(), ());
    second.wait("finished", |a| a.has("lock.finished"));

    lock.unlock_and_destroy();
    locker.pump();
    wait_pixel(&server, 100, 50, GREEN);
    app.wait("window has the keyboard again", |a| a.count("kb.enter") >= 2);
    server.alive();
}

#[test]
fn unlocking_before_the_session_is_locked_is_an_error() {
    let server = common::spawn_server("twl-lock-early", (200, 100), false);
    let mut c = common::Client::connect(&server, false);
    let lock = c.lock_mgr.clone().unwrap().lock(&c.qh(), ());
    c.pump();
    lock.unlock_and_destroy();
    assert!(c.queue.roundtrip(&mut c.app).is_err(), "invalid_unlock");
    server.alive();
}

#[test]
fn gpu_a_locker_that_dies_leaves_the_screen_locked_until_the_emergency_unlock() {
    let server = common::spawn_server("twl-lock-dead", (200, 100), true);
    let mut app = common::Client::connect(&server, false);
    app.toplevel_filling(200, 100, 0xFF00FF00);
    app.wait("focus", |a| a.has("kb.enter"));
    let mut locker = common::Client::connect(&server, false);
    let (_lock, _ls, _s) = locker.lock_session(0xFF0000FF);
    locker.wait("locked", |a| a.has("lock.locked"));
    wait_pixel(&server, 100, 50, BLUE);
    locker.disconnect();
    std::thread::sleep(std::time::Duration::from_millis(200));
    assert!(server.inspect(|s| s.session_locked()), "the session stays locked");
    // the screen is black now: no lock surface, no windows
    wait_pixel(&server, 100, 50, [0, 0, 0, 0xFF]);
    server.tx.send(Input::Wm("session:unlock".into())).unwrap();
    wait_pixel(&server, 100, 50, GREEN);
    server.alive();
}
