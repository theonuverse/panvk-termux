//! Wayland compositor core. `run()` serves one socket until `State::quit` is set.
//! Protocols live one group per module; see wayland/README.md for the list.

pub mod compositor;
pub mod output;
pub mod render;
pub mod seat;
pub mod shm;
pub mod state;

pub use state::State;

use calloop::{generic::Generic, EventLoop, Interest, Mode, PostAction};
use std::sync::Arc;
use wayland_server::{Display, ListeningSocket};

/// Serve `socket_name` (inside `$XDG_RUNTIME_DIR`) until `State::quit` is set.
pub fn run(socket_name: &str, state: State, mut display: Display<State>) -> std::io::Result<()> {
    let io = |e: &dyn std::fmt::Display| std::io::Error::new(std::io::ErrorKind::Other, e.to_string());
    let socket = ListeningSocket::bind(socket_name).map_err(|e| io(&e))?;
    let mut ev: EventLoop<(State, Display<State>)> = EventLoop::try_new()?;
    let handle = ev.handle();

    handle
        .insert_source(Generic::new(socket, Interest::READ, Mode::Level), |_, sock, (_, display)| {
            while let Ok(Some(stream)) = sock.accept() {
                let _ = display.handle().insert_client(stream, Arc::new(state::Client));
            }
            Ok(PostAction::Continue)
        })
        .map_err(|e| io(&e))?;

    let fd = display.backend().poll_fd().try_clone_to_owned()?;
    handle
        .insert_source(Generic::new(fd, Interest::READ, Mode::Level), |_, _, (state, display)| {
            display.dispatch_clients(state).map_err(|e| io(&e))?;
            Ok(PostAction::Continue)
        })
        .map_err(|e| io(&e))?;

    let mut data = (state, display);
    while !data.0.quit {
        // poll every millisecond only while a frame is waiting for the GPU; idle = no wakeups
        let timeout = data.0.dirty.then_some(std::time::Duration::from_millis(1));
        ev.dispatch(timeout, &mut data)?;
        data.0.tick();
        data.1.flush_clients()?;
    }
    Ok(())
}
