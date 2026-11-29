//! xdg_activation_v1: a client asks to bring a window forward with a token it got from the client that was focused (or from the
//! compositor); tokens are single use and expire quickly.

use crate::state::State;
use std::sync::Mutex;
use std::time::{Duration, Instant};
use wayland_protocols::xdg::activation::v1::server::{
    xdg_activation_token_v1::{self, XdgActivationTokenV1},
    xdg_activation_v1::{self, XdgActivationV1},
};
use wayland_server::protocol::wl_surface::WlSurface;
use wayland_server::{Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New, Resource};

const TOKEN_LIFETIME: Duration = Duration::from_secs(10);

pub fn init(dh: &DisplayHandle) {
    dh.create_global::<State, XdgActivationV1, ()>(1, ());
}

#[derive(Default)]
pub struct Token {
    committed: bool,
}

fn random_token() -> String {
    use std::io::Read;
    let mut b = [0u8; 16];
    if std::fs::File::open("/dev/urandom").and_then(|mut f| f.read_exact(&mut b)).is_err() {
        // never fatal: fall back to the clock (tokens are not secrets between a user's own clients)
        b = (std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0)).to_le_bytes();
    }
    b.iter().map(|x| format!("{x:02x}")).collect()
}

impl GlobalDispatch<XdgActivationV1, ()> for State {
    fn bind(_: &mut Self, _: &DisplayHandle, _: &Client, res: New<XdgActivationV1>, _: &(), init: &mut DataInit<'_, Self>) {
        init.init(res, ());
    }
}

impl Dispatch<XdgActivationV1, ()> for State {
    fn request(state: &mut Self, _: &Client, _: &XdgActivationV1, req: xdg_activation_v1::Request, _: &(), _: &DisplayHandle, init: &mut DataInit<'_, Self>) {
        match req {
            xdg_activation_v1::Request::GetActivationToken { id } => {
                init.init(id, Mutex::new(Token::default()));
            }
            xdg_activation_v1::Request::Activate { token, surface } => state.activate(&token, &surface),
            _ => {}
        }
    }
}

impl Dispatch<XdgActivationTokenV1, Mutex<Token>> for State {
    fn request(state: &mut Self, _: &Client, tok: &XdgActivationTokenV1, req: xdg_activation_token_v1::Request, data: &Mutex<Token>, _: &DisplayHandle, _: &mut DataInit<'_, Self>) {
        if let xdg_activation_token_v1::Request::Commit = req {
            let mut t = data.lock().unwrap();
            if t.committed {
                return tok.post_error(xdg_activation_token_v1::Error::AlreadyUsed, "the token was already committed");
            }
            t.committed = true;
            let s = random_token();
            state.activation_tokens.push((s.clone(), Instant::now()));
            tok.done(s);
        }
        // serial, app id and surface are accepted: this compositor does not restrict who may activate
    }
}

impl State {
    /// `xdg_activation_v1.activate`: with a valid token, the window comes to the front and gets the keyboard focus.
    fn activate(&mut self, token: &str, surface: &WlSurface) {
        self.activation_tokens.retain(|(_, t)| t.elapsed() < TOKEN_LIFETIME);
        let Some(i) = self.activation_tokens.iter().position(|(t, _)| t == token) else { return };
        self.activation_tokens.remove(i);
        self.raise_toplevel(surface);
    }
}
