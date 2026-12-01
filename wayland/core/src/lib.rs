//! Wayland compositor core. `run()` serves one socket until `State::quit` is set.
//! Protocols live one group per module; see wayland/README.md for the list.

#[cfg(target_os = "android")]
mod android;
pub mod activation;
pub mod alpha_modifier;
pub mod compositor;
pub mod cursor;
pub mod cursor_theme;
pub mod data;
pub mod data_control;
pub mod decoration;
pub mod dmabuf;
pub mod keymap;
pub mod layer;
pub mod font;
pub mod fractional;
pub mod gestures;
pub mod idle;
pub mod image_copy;
pub mod ime;
pub mod memfd;
pub mod output;
pub mod output_mgmt;
pub mod pointer;
pub mod presentation;
pub mod primary_selection;
pub mod render;
pub mod screencopy;
pub mod seat;
pub mod session_lock;
pub mod shell_hints;
pub mod single_pixel;
pub mod shortcuts_inhibit;
pub mod shm;
pub mod state;
pub mod subsurface;
pub mod tablet;
pub mod tearing;
pub mod toplevel_mgmt;
pub mod text_input;
pub mod viewporter;
pub mod virtual_input;
pub mod windows;
pub mod workspaces;
pub mod xdg_output;
pub mod xdg;
pub mod ctl;
pub mod xwayland_shell;
pub mod xwm;
pub mod xconn;
pub mod xwayland_wm;

pub use seat::Input;
pub use state::State;

pub use calloop::channel::{channel, Channel, Sender};

use calloop::{generic::Generic, EventLoop, Interest, Mode, PostAction};
use std::sync::Arc;
use wayland_server::{Display, ListeningSocket};

/// Serve the Wayland socket at `socket` (absolute path) until `State::quit` is set.
pub fn run(socket: &std::path::Path, state: State, mut display: Display<State>, input: Channel<Input>) -> std::io::Result<()> {
    let io = |e: &dyn std::fmt::Display| std::io::Error::other(e.to_string());
    let socket = ListeningSocket::bind_absolute(socket.to_path_buf()).map_err(|e| io(&e))?;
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

    handle
        .insert_source(input, |ev, _, (state, _)| {
            if let calloop::channel::Event::Msg(ev) = ev {
                state.input(ev);
            }
        })
        .map_err(|e| io(&e))?;

    let fd = display.backend().poll_fd().try_clone_to_owned()?;
    handle
        .insert_source(Generic::new(fd, Interest::READ, Mode::Level), |_, _, (state, display)| {
            let t = std::time::Instant::now();
            display.dispatch_clients(state).map_err(|e| io(&e))?;
            compositor::slow("client dispatch (protocol requests, commits, uploads)", t);
            Ok(PostAction::Continue)
        })
        .map_err(|e| io(&e))?;

    let mut data = (state, display);
    while !data.0.quit {
        // poll every millisecond only while a frame is waiting for the GPU; idle = no wakeups
        // poll every millisecond only while a frame waits for the GPU; every 16 ms while window-less clients wait for callbacks
        let timeout = if data.0.background_waiting() {
            Some(std::time::Duration::from_millis(16))
        } else {
            data.0.busy().then_some(std::time::Duration::from_millis(1))
        };
        // an idle notification that comes due wakes the loop up exactly then (no polling)
        let timeout = match (timeout, data.0.idle_deadline()) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        };
        ev.dispatch(timeout, &mut data)?;
        let t_loop = std::time::Instant::now();
        // releases of replaced buffers go out before any (slow) rendering work
        data.1.flush_clients()?;
        data.0.tick();
        data.0.sync_toplevels();
        data.0.sync_workspaces();
        data.0.apply_lock_focus();
        data.0.process_screencopies();
        data.0.sync_output_mgmt();
        compositor::slow("loop after the event dispatch (tick and protocol bookkeeping)", t_loop);
        data.1.flush_clients()?;
    }
    Ok(())
}
