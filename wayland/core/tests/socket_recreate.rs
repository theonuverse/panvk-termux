//! Termux clears its `tmp` directory when it starts, which deletes the compositor's sockets when the compositor started first: they come back.
mod common;
use std::os::unix::net::UnixStream;
use std::time::Duration;

fn wait_connect(path: &std::path::Path) -> bool {
    for _ in 0..40 {
        if UnixStream::connect(path).is_ok() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    false
}

#[test]
fn a_deleted_wayland_socket_is_bound_again() {
    let server = common::spawn_server("twl-sock-recreate", (200, 100), false);
    assert!(wait_connect(&server.socket), "the socket works first");
    std::fs::remove_file(&server.socket).unwrap();
    let _ = std::fs::remove_file(format!("{}.lock", server.socket.display()));
    assert!(wait_connect(&server.socket), "the socket is back after its file was deleted");
    // and a real client can use it
    match UnixStream::connect(&server.socket) { Ok(_) => {}, Err(e) => panic!("second connect: {e} (exists: {})", server.socket.exists()) }
    let mut c = common::Client::connect(&server, false);
    c.pump();
    server.alive();
}

#[test]
fn a_deleted_control_socket_is_bound_again() {
    let server = common::spawn_server("twl-ctl-recreate", (200, 100), false);
    let path = server.socket.with_file_name("twl-ctl-recreate.ctl");
    twl_core::ctl::serve(path.clone(), server.tx.clone());
    assert!(wait_connect(&path));
    std::fs::remove_file(&path).unwrap();
    assert!(wait_connect(&path), "the control socket is back");
    server.alive();
}
