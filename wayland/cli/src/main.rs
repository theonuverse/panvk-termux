mod compositor;
mod config;
mod ctl;
mod debug;
mod doctor;
mod env;
mod identity;
mod install;
mod ime_bridge;
mod paths;
mod services;
mod session;
mod stop;
mod tui;
mod ui;
mod x11;

use clap::{Parser, Subcommand};
use config::Config;
use paths::Paths;
use std::time::Duration;

/// Start, stop and watch the Pave display and desktop. Without a command: the text UI (a status overview when there is no terminal).
#[derive(Parser)]
#[command(name = "pave", version, about)]
struct Cli {
    #[command(subcommand)]
    cmd: Option<Cmd>,
}

#[derive(Subcommand)]
enum Cmd {
    /// Start the display (the Pave app) and the configured desktop session
    Start {
        /// a session name instead of the configured one (xfce, sway, lxqt, custom:<command>)
        session: Option<String>,
        /// only the display, no desktop
        #[arg(long)]
        no_session: bool,
    },
    /// Stop the desktop and the display
    Stop {
        /// only the desktop
        #[arg(long)]
        session_only: bool,
        /// kill the desktop's processes at once instead of asking them to end
        #[arg(short, long)]
        force: bool,
    },
    /// What is running (--json for scripts)
    Status {
        #[arg(long)]
        json: bool,
    },
    /// Run a program on the display with Wayland, the GPU and the X11 fallback set up (the display must be running)
    Run {
        #[arg(required = true, trailing_var_arg = true, allow_hyphen_values = true)]
        cmd: Vec<String>,
    },
    /// X11 programs: start the X server (and run a program on it); the display must be running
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

/// `launch`: open the Pave app if the display is not running (an explicit `pave start`). Without it (the app's own autostart) the display is
/// only waited for.
fn start(paths: &Paths, cfg: &Config, name: Option<String>, no_session: bool, front: bool, launch: bool) -> Result<(), String> {
    let l = ui::Look::stdout();
    let t0 = std::time::Instant::now();
    if launch {
        compositor::start_display(paths, Duration::from_secs(5), &mut |_| {})?;
    } else if !compositor::wait_alive(paths, Duration::from_secs(5), &mut |_| {}) {
        return Err("the display is not running".into());
    }
    println!(" {} display running {}", l.paint(ui::Tone::Ok, l.tick()), l.paint(ui::Tone::Dim, &ui::secs(t0.elapsed())));
    if no_session {
        return Ok(());
    }
    let name = name.unwrap_or_else(|| cfg.session.clone());
    if name == "none" {
        return Ok(());
    }
    let st = session::start(paths, cfg, &name)?;
    println!(" {} {} started {}", l.paint(ui::Tone::Ok, l.tick()), st.name, l.paint(ui::Tone::Dim, &format!("pid {}, log {}", st.pid, paths.session_log().display())));
    if paths.starts_app() && front {
        let _ = compositor::front(paths);
    }
    Ok(())
}

/// `pave stop`: the desktop in two waves, then the display. Progress is shown while it goes (a live line on a terminal, plain lines
/// otherwise), and the time of every stage after it.
fn stop(paths: &Paths, session_only: bool, force: bool) -> Result<(), String> {
    use std::io::Write;
    let l = ui::Look::stdout();
    let live = ui::is_tty(1);
    let t0 = std::time::Instant::now();
    let ok = |text: &str, took: Duration| println!(" {} {:<18}{}", l.paint(ui::Tone::Ok, l.tick()), text, l.paint(ui::Tone::Dim, &ui::secs(took)));
    let mut tick_n = 0usize;
    let mut last_draw = std::time::Instant::now() - Duration::from_secs(1);
    if let Some(state) = session::read_state(paths) {
        println!(" {} {}", l.paint(ui::Tone::Warn, l.dot(true)), if force { format!("killing {}", state.name) } else { format!("stopping {}", state.name) });
        let _ = std::io::stdout().flush();
        let report = session::stop(paths, force, &mut |p| {
            if live && last_draw.elapsed() >= Duration::from_millis(80) {
                last_draw = std::time::Instant::now();
                tick_n += 1;
                let what = match p.phase {
                    stop::Phase::Shell => "closing the shell",
                    stop::Phase::Apps => "closing apps",
                    stop::Phase::Session => "ending the session",
                    stop::Phase::Kill => "killing what is left",
                };
                print!("\r\x1b[2K {} {what} {}", l.paint(ui::Tone::Warn, l.spinner(tick_n)), l.paint(ui::Tone::Dim, &format!("{} left, {}", p.left, ui::secs(p.elapsed))));
                let _ = std::io::stdout().flush();
            }
        });
        if live {
            print!("\r\x1b[2K");
        }
        match report {
            Some(r) => {
                if force {
                    ok(&format!("{} killed", r.procs), r.total);
                } else {
                    if let Some(a) = r.shell {
                        ok("shell closed", a);
                    }
                    if let Some(a) = r.apps {
                        ok("apps closed", a);
                    }
                    ok("session ended", r.session);
                }
                if !r.killed.is_empty() {
                    println!(" {} {}", l.paint(ui::Tone::Warn, l.warn()), l.paint(ui::Tone::Warn, &format!("{} did not end and was killed: {}", r.killed.len(), r.killed.join(", "))));
                }
                if debug::on(paths) {
                    for line in stop::debug_lines(&r) {
                        println!("   {}", l.paint(ui::Tone::Dim, &line));
                    }
                }
            }
            None => println!(" {}", l.paint(ui::Tone::Dim, "no desktop was running")),
        }
    } else {
        println!(" {}", l.paint(ui::Tone::Dim, "no desktop was running"));
    }
    if !session_only {
        let w = std::time::Instant::now();
        match compositor::stop(paths)? {
            compositor::Stopped::NotRunning => println!(" {}", l.paint(ui::Tone::Dim, "the display was not running")),
            how => ok(if how == compositor::Stopped::Socket { "display stopped" } else { "display stopped (am)" }, w.elapsed()),
        }
    }
    println!(" {}", l.paint(ui::Tone::Dim, &format!("done in {}", ui::secs(t0.elapsed()))));
    Ok(())
}

fn main() {
    let paths = Paths::detect();
    let cfg = Config::load();
    // `startxfce` style aliases (symlinks to this binary)
    if let Some(alias) = std::env::args().next().and_then(|a| std::path::Path::new(&a).file_name().map(|s| s.to_string_lossy().into_owned())) {
        if let Some(name) = alias.strip_prefix("start").filter(|n| session::find(n).is_some()) {
            exit(start(&paths, &cfg, Some(name.to_string()), false, true, true));
        }
    }
    match Cli::parse().cmd {
        None => {
            // the menu needs a terminal on both ends; without one (a pipe, cron, ssh without -t) a short overview is printed instead
            if ui::is_tty(0) && ui::is_tty(1) {
                std::process::exit(tui::run(paths, cfg));
            }
            let l = ui::Look::stdout();
            let st = ctl::Status::fetch(&paths.ctl_socket());
            print!("{}", ui::overview(&l, &paths, &cfg, &st, session::running(&paths).as_ref()));
            println!("   {}", l.paint(ui::Tone::Dim, "run `pave` in a terminal for the menu, `pave -h` for the commands"));
        }
        Some(Cmd::Start { session, no_session }) => exit(start(&paths, &cfg, session, no_session, true, true)),
        Some(Cmd::Stop { session_only, force }) => exit(stop(&paths, session_only, force)),
        Some(Cmd::Status { json }) => {
            let reply = ctl::request(&paths.ctl_socket(), &serde_json::json!({"cmd": "status"}));
            if json {
                println!("{}", reply.clone().unwrap_or_else(|e| serde_json::json!({"ok": false, "error": e})));
            } else {
                let s = ctl::Status::from_json(&reply.unwrap_or_default());
                print!("{}", ui::overview(&ui::Look::stdout(), &paths, &cfg, &s, session::running(&paths).as_ref()));
                if !s.running {
                    std::process::exit(1);
                }
            }
        }
        Some(Cmd::Run { cmd }) => {
            // a program needs the display, which is the user's to start: `pave run` never opens the app
            if paths.starts_app() && !compositor::alive(&paths) {
                eprintln!("pave: the display is not running: start it with `pave start --no-session`");
                std::process::exit(1);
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
        Some(Cmd::Doctor) => {
            let (text, ok) = ui::doctor_report(&ui::Look::stdout(), &doctor::run(&paths, &cfg));
            print!("{text}");
            std::process::exit(if ok { 0 } else { 1 });
        }
        Some(Cmd::Config { args }) => match args.as_slice() {
            [] => print!("{}", ui::config_report(&ui::Look::stdout(), &cfg)),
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
            print!("{}", ui::sessions_report(&ui::Look::stdout()));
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
            let up = if paths.starts_app() && !compositor::alive(&paths) { Err("the display is not running: start it with `pave start --no-session`".to_string()) } else { Ok(()) };
            exit(up.and_then(|_| x11::start(&paths, &cfg, window)).and_then(|d| {
                println!("X server on DISPLAY={d}");
                if cmd.is_empty() { Ok(()) } else { Err(format!("{}: {}", cmd[0], x11::run(&paths, &cfg, &d, &cmd))) }
            }));
        }
        Some(Cmd::Install { what, from, dry_run }) => std::process::exit(install::run(&what, from.as_deref(), dry_run)),
        Some(Cmd::Autostart) => {
            if cfg.autostart && cfg.session != "none" && session::running(&paths).is_none() {
                // the app is already up (it called us): wait for its socket, never open it
                exit(start(&paths, &cfg, None, false, false, false));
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
