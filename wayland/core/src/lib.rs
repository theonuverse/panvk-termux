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
///
/// The socket file can be deleted from under the compositor: Termux clears its `tmp` directory when it starts, which is where the socket lives, and
/// the compositor often starts first. A directory watch (inotify, no polling) notices the deletion and binds the socket again at once.
pub fn run(socket: &std::path::Path, state: State, mut display: Display<State>, input: Channel<Input>) -> std::io::Result<()> {
    use std::cell::RefCell;
    use std::rc::Rc;
    let io = |e: &dyn std::fmt::Display| std::io::Error::other(e.to_string());
    let mut ev: EventLoop<(State, Display<State>)> = EventLoop::try_new()?;
    let handle = ev.handle();

    type Token = Rc<RefCell<Option<calloop::RegistrationToken>>>;
    let token: Token = Rc::new(RefCell::new(None));
    fn listen<'l>(handle: &calloop::LoopHandle<'l, (State, Display<State>)>, path: &std::path::Path, token: &Token) -> std::io::Result<()> {
        // the old listener goes first: dropping it unlinks the socket path, which must not hit the new socket
        if let Some(old) = token.borrow_mut().take() {
            handle.remove(old);
        }
        let sock = ListeningSocket::bind_absolute(path.to_path_buf()).map_err(|e| std::io::Error::other(e.to_string()))?;
        let t = handle
            .insert_source(Generic::new(sock, Interest::READ, Mode::Level), |_, sock, (_, display)| {
                while let Ok(Some(stream)) = sock.accept() {
                    let _ = display.handle().insert_client(stream, Arc::new(state::Client));
                }
                Ok(PostAction::Continue)
            })
            .map_err(|e| std::io::Error::other(e.to_string()))?;
        *token.borrow_mut() = Some(t);
        Ok(())
    }
    listen(&handle, socket, &token)?;
    // raised by the directory watch when the socket file was deleted; the loop below binds again (outside any callback: no reference cycle)
    let rebind = Rc::new(std::cell::Cell::new(false));

    // watch the socket's directory for the deletion of the socket (or its lock file)
    if let (Some(dir), Some(name)) = (socket.parent(), socket.file_name()) {
        use std::os::fd::{FromRawFd, OwnedFd};
        let fd = unsafe { libc::inotify_init1(libc::IN_NONBLOCK | libc::IN_CLOEXEC) };
        let dirc = std::ffi::CString::new(dir.as_os_str().as_encoded_bytes()).ok();
        if fd >= 0 && dirc.as_ref().is_some_and(|d| unsafe { libc::inotify_add_watch(fd, d.as_ptr(), libc::IN_DELETE | libc::IN_MOVED_FROM) } >= 0) {
            let watch = unsafe { OwnedFd::from_raw_fd(fd) };
            let (path, name, flag2) = (socket.to_path_buf(), name.to_string_lossy().into_owned(), rebind.clone());
            handle
                .insert_source(Generic::new(watch, Interest::READ, Mode::Level), move |_, fd, _| {
                    use std::os::fd::AsRawFd;
                    let mut buf = [0u8; 4096];
                    let mut gone = false;
                    loop {
                        let n = unsafe { libc::read(fd.as_raw_fd(), buf.as_mut_ptr() as *mut _, buf.len()) };
                        if n <= 0 {
                            break;
                        }
                        // inotify_event: wd, mask, cookie, len (4 x u32), then `len` bytes of name
                        let mut off = 0usize;
                        while off + 16 <= n as usize {
                            let len = u32::from_ne_bytes(buf[off + 12..off + 16].try_into().unwrap()) as usize;
                            let nm = &buf[off + 16..(off + 16 + len).min(n as usize)];
                            let nm = nm.split(|b| *b == 0).next().unwrap_or(&[]);
                            if nm == name.as_bytes() || nm == format!("{name}.lock").as_bytes() {
                                gone = true;
                            }
                            off += 16 + len;
                        }
                    }
                    if gone && !path.exists() {
                        flag2.set(true);
                    }
                    Ok(PostAction::Continue)
                })
                .map_err(|e| io(&e))?;
        } else if fd >= 0 {
            unsafe { libc::close(fd) };
        }
    }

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
        // commits waiting for the GPU work on their dma-buf are applied when its fence signals
        for (fence, surface) in std::mem::take(&mut data.0.new_fences) {
            handle
                .insert_source(Generic::new(fence, Interest::READ, Mode::Level), move |_, _, (state, _)| {
                    state.apply_ready(&surface);
                    Ok(PostAction::Remove)
                })
                .map_err(|e| io(&e))?;
        }
        if rebind.replace(false) {
            match listen(&handle, socket, &token) {
                Ok(()) => log::info!("the socket {} was deleted: bound again", socket.display()),
                Err(e) => log::warn!("the socket {} was deleted and cannot be bound again: {e}", socket.display()),
            }
        }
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
