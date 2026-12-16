mod compositor;
mod config;
mod ctl;
mod doctor;
mod env;
mod identity;
mod install;
mod ime_bridge;
mod paths;
mod session;
mod tui;
mod x11;

use clap::{Parser, Subcommand};
use config::Config;
use paths::Paths;
use std::time::Duration;

/// Start, stop and watch the Pave desktop. Without a command: the live text UI.
#[derive(Parser)]
#[command(name = "pave", version, about)]
struct Cli {
    #[command(subcommand)]
    cmd: Option<Cmd>,
}

#[derive(Subcommand)]
enum Cmd {
    /// Start the compositor (the app) and the configured desktop session
    Start {
        /// a session name instead of the configured one (xfce, sway, lxqt, custom:<command>)
        session: Option<String>,
        /// only the compositor, no session
        #[arg(long)]
        no_session: bool,
    },
    /// Stop the session and the compositor
    Stop {
        /// only the session
        #[arg(long)]
        session_only: bool,
    },
    /// What is running (--json for scripts)
    Status {
        #[arg(long)]
        json: bool,
    },
    /// Run a program on the compositor with Wayland, the GPU and the X11 fallback set up
    Run {
        #[arg(required = true, trailing_var_arg = true, allow_hyphen_values = true)]
        cmd: Vec<String>,
    },
    /// X11 programs: start the X server (and run a program on it)
    X11 {
        /// one window holding a whole X screen instead of ordinary windows
        #[arg(long)]
        window: bool,
        /// stop the X server
        #[arg(long)]
        stop: bool,
        #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
        cmd: Vec<String>,
    },
    /// (used by a Plasma session) tell the compositor when a text field in the nested KWin has the focus
    #[command(hide = true)]
    ImeBridge,
    /// (used by sessions) send a window-manager command to the compositor, for example `window:fullscreen`
    #[command(hide = true)]
    Wm {
        cmd: String,
    },
    /// Check the setup and say what is missing
    Doctor,
    /// Show or change the options (keys: session, autostart, gpu, touch, scale, menu)
    Config {
        /// `get <key>`, `set <key> <value>` or nothing to show all
        args: Vec<String>,
    },
    /// List the desktop sessions that can be started here
    Sessions,
    /// Print the environment for graphical programs (use: eval "$(pave env)"). Safe for every shell: the GPU variables (library preload,
    /// Zink, driver) are only printed with --gpu, which `run` and the sessions use
    Env {
        #[arg(long)]
        gpu: bool,
    },
    /// Install what a desktop needs that Termux does not carry: `pave install plasma` (KWin with Wayland, from this project's release)
    Install {
        /// plasma
        what: String,
        /// a folder that already holds the release's files instead of downloading them
        #[arg(long)]
        from: Option<std::path::PathBuf>,
        /// print the commands instead of running them
        #[arg(long)]
        dry_run: bool,
    },
    /// (used by the app) start the session if autostart is on and none runs
    #[command(hide = true)]
    Autostart,
}

fn shell_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}

fn start(paths: &Paths, cfg: &Config, name: Option<String>, no_session: bool, front: bool) -> Result<(), String> {
    compositor::ensure(paths, Duration::from_secs(25))?;
    println!("compositor: running");
    if no_session {
        return Ok(());
    }
    let name = name.unwrap_or_else(|| cfg.session.clone());
    if name == "none" {
        return Ok(());
    }
    let st = session::start(paths, cfg, &name)?;
    println!("session: {} started (pid {}); log: {}", st.name, st.pid, paths.session_log().display());
    if paths.starts_app() && front {
        let _ = compositor::front(paths);
    }
    Ok(())
}

fn main() {
    let paths = Paths::detect();
    let cfg = Config::load();
    // `startxfce` style aliases (symlinks to this binary)
    if let Some(alias) = std::env::args().next().and_then(|a| std::path::Path::new(&a).file_name().map(|s| s.to_string_lossy().into_owned())) {
        if let Some(name) = alias.strip_prefix("start").filter(|n| session::find(n).is_some()) {
            exit(start(&paths, &cfg, Some(name.to_string()), false, true));
        }
    }
    match Cli::parse().cmd {
        None => std::process::exit(tui::run(paths, cfg)),
        Some(Cmd::Start { session, no_session }) => exit(start(&paths, &cfg, session, no_session, true)),
        Some(Cmd::Stop { session_only }) => {
            println!("{}", if session::stop(&paths) { "session stopped" } else { "no session was running" });
            if !session_only {
                exit(compositor::stop(&paths));
            }
        }
        Some(Cmd::Status { json }) => {
            let reply = ctl::request(&paths.ctl_socket(), &serde_json::json!({"cmd": "status"}));
            if json {
                println!("{}", reply.clone().unwrap_or_else(|e| serde_json::json!({"ok": false, "error": e})));
            } else {
                let s = ctl::Status::from_json(&reply.unwrap_or_default());
                if !s.running {
                    println!("compositor: not running");
                    std::process::exit(1);
                }
                println!("compositor: running, up {}s, {}x{} @{:.0} Hz, scale {:.2}, {} fps", s.uptime_s, s.width, s.height, s.refresh_hz, s.scale, s.fps);
                println!("gpu:        {}", s.gpu);
                println!("session:    {}", session::running(&paths).map(|x| format!("{} (pid {})", x.name, x.pid)).unwrap_or_else(|| "none".into()));
                println!("windows:    {}", s.windows.len());
                for w in &s.windows {
                    println!("  {} {}  [{}]{}", if w.focused { "*" } else { " " }, w.title, w.app_id, if w.x11 { " X11" } else { "" });
                }
            }
        }
        Some(Cmd::Run { cmd }) => {
            // the display is all a program needs: it is started when it is not running (no desktop required)
            if let Err(e) = compositor::ensure(&paths, Duration::from_secs(25)) {
                if paths.starts_app() {
                    eprintln!("pave: {e}");
                    std::process::exit(1);
                }
            }
            let e = session::run_program(&paths, &cfg, &cmd);
            eprintln!("pave: cannot run {}: {e}", cmd[0]);
            std::process::exit(127);
        }
        Some(Cmd::ImeBridge) => std::process::exit(ime_bridge::run(paths)),
        Some(Cmd::Wm { cmd }) => match ctl::wm(&paths.ctl_socket(), &cmd) {
            Ok(()) => {}
            Err(e) => {
                eprintln!("{e}");
                std::process::exit(1);
            }
        },
        Some(Cmd::Doctor) => std::process::exit(if doctor::print(&doctor::run(&paths, &cfg)) { 0 } else { 1 }),
        Some(Cmd::Config { args }) => match args.as_slice() {
            [] => print!("{}", cfg.to_text()),
            [k] if k == "path" => println!("{}", Config::path().display()),
            [g, k] if g == "get" => match cfg.get(k) {
                Some(v) => println!("{v}"),
                None => {
                    eprintln!("unknown key {k:?}");
                    std::process::exit(2);
                }
            },
            [s, k, v] if s == "set" => {
                let mut c = cfg;
                if let Err(e) = c.set(k, v).map(|_| c.save().map_err(|e| e.to_string())).and_then(|r| r) {
                    eprintln!("{e}");
                    std::process::exit(2);
                }
                println!("{k}={v}");
            }
            _ => {
                eprintln!("usage: pave config [get <key> | set <key> <value> | path]");
                std::process::exit(2);
            }
        },
        Some(Cmd::Sessions) => {
            for d in session::offered() {
                println!("{} {:<8} {}{}", if session::available(d) { "*" } else { " " }, d.name, d.title, if session::available(d) { String::new() } else { format!("   (install: {})", d.install_hint) });
            }
        }
        Some(Cmd::Env { gpu }) => {
            let mut e = env::client_env(&paths, &cfg, &env::helper_dirs(), None);
            if !gpu {
                e = e.without_gpu();
            }
            for k in &e.unset {
                println!("unset {k}");
            }
            for (k, v) in &e.set {
                println!("export {k}={}", shell_quote(v));
            }
        }
        Some(Cmd::X11 { window, stop, cmd }) => {
            if stop {
                println!("{}", if x11::stop() { "X server stopped" } else { "no X server was running" });
                return;
            }
            exit(compositor::ensure(&paths, Duration::from_secs(25)).and_then(|_| x11::start(&paths, &cfg, window)).and_then(|d| {
                println!("X server on DISPLAY={d}");
                if cmd.is_empty() { Ok(()) } else { Err(format!("{}: {}", cmd[0], x11::run(&paths, &cfg, &d, &cmd))) }
            }));
        }
        Some(Cmd::Install { what, from, dry_run }) => std::process::exit(install::run(&what, from.as_deref(), dry_run)),
        Some(Cmd::Autostart) => {
            if cfg.autostart && cfg.session != "none" && session::running(&paths).is_none() {
                exit(start(&paths, &cfg, None, false, false));
            }
        }
    }
}

fn exit(r: Result<(), String>) -> ! {
    match r {
        Ok(()) => std::process::exit(0),
        Err(e) => {
            eprintln!("pave: {e}");
            std::process::exit(1);
        }
    }
}
