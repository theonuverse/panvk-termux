//! The control socket: status JSON (what `termux-wayland status` and its text UI show) and window-manager commands.
mod common;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;

fn ask(path: &std::path::Path, req: &str) -> serde_json::Value {
    let mut s = UnixStream::connect(path).expect("control socket");
    writeln!(s, "{req}").unwrap();
    let mut line = String::new();
    BufReader::new(s).read_line(&mut line).unwrap();
    serde_json::from_str(&line).unwrap_or_else(|e| panic!("reply {line:?}: {e}"))
}

#[test]
fn status_reports_the_output_the_windows_and_the_clients() {
    let server = common::spawn_server("twl-ctl", (320, 200), false);
    let path = server.socket.with_file_name("twl-ctl.ctl");
    twl_core::ctl::serve(path.clone(), server.tx.clone());
    assert_eq!(ask(&path, r#"{"cmd":"ping"}"#)["ok"], true);

    let mut c = common::Client::connect(&server, false);
    let win = c.bare_toplevel_filling();
    c.commit_buffer(&win.surface, 100, 80, 0xFF00FF00);
    let st = ask(&path, r#"{"cmd":"status"}"#);
    assert_eq!(st["ok"], true);
    assert_eq!(st["output"]["width"], 320);
    assert_eq!(st["output"]["height"], 200);
    assert!(st["clients"].as_i64().unwrap() >= 1, "{st}");
    assert!(st.get("mode").is_none(), "there are no window modes: {st}");
    let windows = st["windows"].as_array().unwrap();
    assert_eq!(windows.len(), 1, "{st}");
    assert_eq!(windows[0]["x11"], false);
    assert_eq!(windows[0]["focused"], true);
    server.alive();
}

#[test]
fn wm_commands_and_bad_requests() {
    let server = common::spawn_server("twl-ctl-wm", (320, 200), false);
    let path = server.socket.with_file_name("twl-ctl-wm.ctl");
    twl_core::ctl::serve(path.clone(), server.tx.clone());
    assert_eq!(ask(&path, r#"{"cmd":"wm","arg":"workspace:2"}"#)["ok"], true);
    assert_eq!(ask(&path, r#"{"cmd":"status"}"#)["workspace"], 2);
    assert_eq!(ask(&path, r#"{"cmd":"wm"}"#)["ok"], false);
    assert_eq!(ask(&path, r#"{"cmd":"nope"}"#)["ok"], false);
    assert_eq!(ask(&path, "this is not json")["ok"], false);
    server.alive();
}

#[test]
fn the_sessions_window_is_fullscreen() {
    let server = common::spawn_server("twl-ctl-session-window", (320, 200), false);
    let path = server.socket.with_file_name("twl-ctl-session-window.ctl");
    twl_core::ctl::serve(path.clone(), server.tx.clone());
    let comm = std::fs::read_to_string("/proc/self/comm").unwrap();
    let arg = serde_json::json!({"cmd": "wm", "arg": format!("session-window:{}", comm.trim_end())});

    // a window that is there already, and one that comes later
    let mut c = common::Client::connect(&server, false);
    let old = c.toplevel(100, 80, 0xFF00FF00);
    assert_eq!(ask(&path, &arg.to_string())["ok"], true);
    c.wait("the old window is told the whole output", |a| a.count("tl.configure 320 200") > 0);
    let mut other = common::Client::connect(&server, false);
    let new = other.bare_toplevel();
    other.wait("the new window starts with the whole output", |a| a.count("tl.configure 320 200") > 0);
    drop((old, new));
    server.alive();
}

/// Android hides other users' /proc from the compositor, so the CLI names the window manager by pid.
#[test]
fn the_sessions_window_is_found_by_pid() {
    let server = common::spawn_server("twl-ctl-session-pid", (320, 200), false);
    let path = server.socket.with_file_name("twl-ctl-session-pid.ctl");
    twl_core::ctl::serve(path.clone(), server.tx.clone());
    let arg = serde_json::json!({"cmd": "wm", "arg": format!("session-pid:{}", std::process::id())});

    let mut c = common::Client::connect(&server, false);
    let old = c.toplevel(100, 80, 0xFF00FF00);
    assert_eq!(ask(&path, &arg.to_string())["ok"], true);
    c.wait("the old window is told the whole output", |a| a.count("tl.configure 320 200") > 0);
    let mut other = common::Client::connect(&server, false);
    let new = other.bare_toplevel();
    other.wait("the new window starts with the whole output", |a| a.count("tl.configure 320 200") > 0);
    drop((old, new));
    server.alive();
}

/// KWin's wrapper starts a new KWin after a crash: the watcher sends the new pid, which replaces the old one.
#[test]
fn a_new_session_pid_replaces_the_old_one() {
    let server = common::spawn_server("twl-ctl-session-pid2", (320, 200), false);
    let path = server.socket.with_file_name("twl-ctl-session-pid2.ctl");
    twl_core::ctl::serve(path.clone(), server.tx.clone());
    let wm = |pid: u32| serde_json::json!({"cmd": "wm", "arg": format!("session-pid:{pid}")}).to_string();

    // the first pid belongs to a KWin that has crashed; this test's process stands for the new one
    assert_eq!(ask(&path, &wm(u32::MAX >> 1))["ok"], true);
    let mut c = common::Client::connect(&server, false);
    let win = c.toplevel(100, 80, 0xFF00FF00);
    assert_eq!(ask(&path, &wm(std::process::id()))["ok"], true);
    c.wait("the window of the new pid is told the whole output", |a| a.count("tl.configure 320 200") > 0);
    drop(win);
    server.alive();
}

/// `pave stop` asks the compositor to end through the socket (no `am` start of a JVM tool): it answers, ends, and leaves no socket file.
#[test]
fn quit_answers_ends_the_compositor_and_removes_the_socket() {
    let server = common::spawn_server("twl-ctl-quit", (320, 200), false);
    let path = server.socket.with_file_name("twl-ctl-quit.ctl");
    twl_core::ctl::serve(path.clone(), server.tx.clone());
    assert_eq!(ask(&path, r#"{"cmd":"ping"}"#)["ok"], true);
    assert_eq!(ask(&path, r#"{"cmd":"quit"}"#)["ok"], true);
    let t0 = std::time::Instant::now();
    while path.exists() && t0.elapsed() < std::time::Duration::from_secs(3) {
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert!(!path.exists(), "the control socket file is gone");
    assert!(UnixStream::connect(&path).is_err(), "nothing listens any more");
}
