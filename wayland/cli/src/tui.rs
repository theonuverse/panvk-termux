//! The text UI (`termux-wayland` with no arguments): what is running, the GPU, the windows, and the few options.

use crate::compositor;
use crate::config::Config;
use crate::ctl::Status;
use crate::paths::Paths;
use crate::session::{self, installed};
use ratatui::crossterm::event::{self, Event, KeyCode, KeyEventKind, KeyModifiers};
use ratatui::layout::{Constraint, Direction, Layout};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Paragraph, Sparkline};
use ratatui::Frame;
use std::sync::mpsc::{channel, Receiver};
use std::time::{Duration, Instant};

pub struct App {
    pub paths: Paths,
    pub cfg: Config,
    pub status: Status,
    pub session: Option<session::State>,
    pub fps_history: Vec<u64>,
    pub note: String,
    pub log: Vec<String>,
    pub quit: bool,
    pending: Option<Receiver<Result<(), String>>>,
}

impl App {
    pub fn new(paths: Paths, cfg: Config) -> App {
        let mut a = App { paths, cfg, status: Status::default(), session: None, fps_history: vec![], note: String::new(), log: vec![], quit: false, pending: None };
        a.refresh();
        a
    }

    pub fn refresh(&mut self) {
        self.status = Status::fetch(&self.paths.ctl_socket());
        self.session = session::running(&self.paths);
        self.fps_history.push(self.status.fps as u64);
        if self.fps_history.len() > 120 {
            self.fps_history.remove(0);
        }
        self.log = tail(&self.paths.session_log(), 8);
        if let Some(rx) = &self.pending {
            if let Ok(r) = rx.try_recv() {
                self.note = match r {
                    Ok(()) => "done".into(),
                    Err(e) => e,
                };
                self.pending = None;
            }
        }
    }

    fn save(&mut self) {
        if let Err(e) = self.cfg.save() {
            self.note = format!("cannot save the config: {e}");
        }
    }

    /// Starts or stops the session (the compositor first when it is not running).
    pub fn toggle_session(&mut self) {
        if self.session.is_some() {
            session::stop(&self.paths);
            self.note = "session stopped".into();
            return;
        }
        if self.cfg.session == "none" {
            self.note = "session is set to none (press d to choose one)".into();
            return;
        }
        let (paths, cfg) = (self.paths.clone(), self.cfg.clone());
        let (tx, rx) = channel();
        self.pending = Some(rx);
        self.note = format!("starting {} ...", cfg.session);
        std::thread::spawn(move || {
            let r = compositor::ensure(&paths, Duration::from_secs(20)).and_then(|_| session::start(&paths, &cfg, &cfg.session).map(|_| ()));
            let _ = tx.send(r);
        });
    }

    pub fn cycle_session(&mut self) {
        let mut names: Vec<String> = installed().iter().map(|d| d.name.to_string()).collect();
        names.push("none".into());
        let i = names.iter().position(|n| *n == self.cfg.session).map(|i| (i + 1) % names.len()).unwrap_or(0);
        self.cfg.session = names[i].clone();
        self.save();
        self.note = format!("session: {} (takes effect at the next start)", self.cfg.session);
    }

    pub fn toggle_autostart(&mut self) {
        self.cfg.autostart = !self.cfg.autostart;
        self.save();
        self.note = format!("autostart {}", if self.cfg.autostart { "on" } else { "off" });
    }

    pub fn toggle_gpu(&mut self) {
        self.cfg.gpu = !self.cfg.gpu;
        self.save();
        self.note = format!("GPU acceleration {} for newly started programs", if self.cfg.gpu { "on" } else { "off" });
    }

    pub fn cycle_touch(&mut self) {
        self.cfg.touch = match self.cfg.touch.as_str() { "trackpad" => "direct", "direct" => "auto", _ => "trackpad" }.into();
        self.save();
        self.note = format!("touch: {}", self.cfg.touch);
    }

    pub fn key(&mut self, code: KeyCode) {
        match code {
            KeyCode::Char('q') | KeyCode::Esc => self.quit = true,
            KeyCode::Char('s') => self.toggle_session(),
            KeyCode::Char('r') => {
                // restart: stop for real, forget the stale state of the last refresh (toggle would take it for "running" and only stop again)
                session::stop(&self.paths);
                self.session = None;
                self.toggle_session();
                self.note = format!("restarting {} ...", self.cfg.session);
            }
            KeyCode::Char('d') => self.cycle_session(),
            KeyCode::Char('a') => self.toggle_autostart(),
            KeyCode::Char('g') => self.toggle_gpu(),
            KeyCode::Char('t') => self.cycle_touch(),
            KeyCode::Char('c') => {
                self.note = if self.status.running { compositor::stop(&self.paths).map(|_| "compositor stopping".to_string()).unwrap_or_else(|e| e) } else { compositor::front(&self.paths).map(|_| "compositor starting".to_string()).unwrap_or_else(|e| e) };
            }
            _ => {}
        }
    }
}

fn tail(path: &std::path::Path, n: usize) -> Vec<String> {
    let Ok(t) = std::fs::read_to_string(path) else { return vec![] };
    let lines: Vec<&str> = t.lines().collect();
    lines[lines.len().saturating_sub(n)..].iter().map(|l| l.chars().take(200).collect()).collect()
}

fn uptime(s: u64) -> String {
    if s >= 3600 { format!("{}h{:02}m", s / 3600, s % 3600 / 60) } else { format!("{}m{:02}s", s / 60, s % 60) }
}

fn card(title: &str) -> Block<'_> {
    Block::default().borders(Borders::ALL).title(Span::styled(format!(" {title} "), Style::default().add_modifier(Modifier::BOLD).fg(Color::Cyan)))
}

fn kv(k: &str, v: String, good: Option<bool>) -> Line<'static> {
    let colour = match good {
        Some(true) => Color::Green,
        Some(false) => Color::Red,
        None => Color::White,
    };
    Line::from(vec![Span::styled(format!("{k:<11}"), Style::default().fg(Color::DarkGray)), Span::styled(v, Style::default().fg(colour))])
}

fn display_lines(app: &App) -> Vec<Line<'static>> {
    let st = &app.status;
    vec![
        kv("output", if st.running { format!("{}x{} @{:.0} Hz", st.width, st.height, st.refresh_hz) } else { "-".into() }, None),
        kv("scale", if st.running { format!("{:.2}x", st.scale) } else { "-".into() }, None),
        kv("workspace", if st.running { format!("{}", st.workspace) } else { "-".into() }, None),
        kv("clients", st.clients.to_string(), None),
    ]
}

fn gpu_lines(app: &App) -> Vec<Line<'static>> {
    let st = &app.status;
    vec![
        kv("device", if st.gpu.is_empty() { "-".into() } else { st.gpu.chars().take(24).collect() }, None),
        kv("frames/s", st.fps.to_string(), Some(st.fps > 0 || !st.running)),
        kv("gpu mode", if app.cfg.gpu { "accelerated".into() } else { "off (software)".into() }, Some(app.cfg.gpu)),
    ]
}

fn session_lines(app: &App) -> Vec<Line<'static>> {
    vec![
        kv("session", app.session.as_ref().map(|s| format!("{} (pid {})", s.name, s.pid)).unwrap_or_else(|| format!("{} (stopped)", app.cfg.session)), Some(app.session.is_some())),
        kv("autostart", if app.cfg.autostart { "on".into() } else { "off".into() }, None),
        kv("touch", app.cfg.touch.clone(), None),
        kv("installed", { let n: Vec<_> = installed().iter().map(|d| d.name).collect(); if n.is_empty() { "none".into() } else { n.join(" ") } }, None),
    ]
}

fn window_lines(app: &App, width: u16) -> Vec<Line<'static>> {
    let st = &app.status;
    let mut lines: Vec<Line> = vec![];
    let tw = (width as usize).saturating_sub(24).clamp(10, 34);
    for w in &st.windows {
        let mark = if w.focused { "▶ " } else { "  " };
        let style = if w.focused { Style::default().fg(Color::Yellow).add_modifier(Modifier::BOLD) } else if w.minimized { Style::default().fg(Color::DarkGray) } else { Style::default() };
        let title = if w.title.is_empty() { "(untitled)" } else { &w.title };
        let wide = width >= 80;
        let text = if wide {
            format!("{mark}{:<tw$} {:<18} {:>5}x{:<5} ws{} {} {}", title.chars().take(tw).collect::<String>(), w.app_id.chars().take(18).collect::<String>(), w.width, w.height, w.workspace, if w.dmabuf { "GPU" } else { "cpu" }, if w.x11 { "X11" } else { "" }, tw = tw)
        } else {
            format!("{mark}{:<tw$} {}{}", title.chars().take(tw).collect::<String>(), if w.dmabuf { "GPU" } else { "cpu" }, if w.x11 { " X11" } else { "" }, tw = tw)
        };
        lines.push(Line::from(Span::styled(text, style)));
    }
    if lines.is_empty() {
        lines.push(Line::styled(if st.running { "  no windows yet: press s to start the session" } else { "  waiting for the compositor" }, Style::default().fg(Color::DarkGray)));
    }
    lines
}

pub fn draw(f: &mut Frame, app: &App) {
    let narrow = f.area().width < 80;
    let st = &app.status;
    let (keys1, keys2) = (" s session  r restart  d desktop  a autostart", " g gpu  t touch  c app  q quit");
    let rows = Layout::default()
        .direction(Direction::Vertical)
        .constraints(if narrow {
            [Constraint::Length(1), Constraint::Length(13), Constraint::Min(3), Constraint::Length(4), Constraint::Length(3)]
        } else {
            [Constraint::Length(1), Constraint::Length(6), Constraint::Min(4), Constraint::Length(6), Constraint::Length(3)]
        })
        .split(f.area());
    // header
    let head = Line::from(vec![
        Span::styled(" termux-wayland ", Style::default().add_modifier(Modifier::BOLD).bg(Color::Blue).fg(Color::White)),
        Span::raw(" "),
        if st.running { Span::styled(format!("● running  up {}", uptime(st.uptime_s)), Style::default().fg(Color::Green)) } else { Span::styled("○ compositor not running (press c)", Style::default().fg(Color::Red)) },
    ]);
    f.render_widget(Paragraph::new(head), rows[0]);

    if narrow {
        // one column: the three cards stacked as short blocks
        let mut all = display_lines(app);
        all.extend(gpu_lines(app));
        all.extend(session_lines(app));
        let inner = card("Status");
        let area = rows[1];
        f.render_widget(Paragraph::new(all).block(inner), area);
    } else {
        let cols = Layout::default().direction(Direction::Horizontal).constraints([Constraint::Percentage(34), Constraint::Percentage(33), Constraint::Percentage(33)]).split(rows[1]);
        f.render_widget(Paragraph::new(display_lines(app)).block(card("Display")), cols[0]);
        let inner = cols[1].inner(ratatui::layout::Margin { horizontal: 1, vertical: 1 });
        let gpu_cols = Layout::default().direction(Direction::Vertical).constraints([Constraint::Length(3), Constraint::Min(1)]).split(inner);
        f.render_widget(card("GPU"), cols[1]);
        f.render_widget(Paragraph::new(gpu_lines(app)), gpu_cols[0]);
        f.render_widget(Sparkline::default().data(&app.fps_history).style(Style::default().fg(Color::Magenta)), gpu_cols[1]);
        f.render_widget(Paragraph::new(session_lines(app)).block(card("Session")), cols[2]);
    }

    f.render_widget(Paragraph::new(window_lines(app, f.area().width)).block(card("Windows")), rows[2]);
    let log: Vec<Line> = app.log.iter().rev().take(rows[3].height.saturating_sub(2) as usize).rev().map(|l| Line::styled(l.clone(), Style::default().fg(Color::DarkGray))).collect();
    f.render_widget(Paragraph::new(log).block(card("Session log")), rows[3]);
    f.render_widget(Paragraph::new(vec![Line::styled(format!(" {}", app.note), Style::default().fg(Color::Yellow)), Line::styled(keys1, Style::default().fg(Color::Gray)), Line::styled(keys2, Style::default().fg(Color::Gray))]), rows[4]);
}

/// True when the other side of the terminal on `fd` is gone (the window was closed, the ssh session dropped).
fn hung_up(fd: i32) -> bool {
    let mut p = libc::pollfd { fd, events: libc::POLLIN, revents: 0 };
    // SAFETY: one valid pollfd, no wait
    unsafe { libc::poll(&mut p, 1, 0) > 0 && p.revents & (libc::POLLHUP | libc::POLLERR | libc::POLLNVAL) != 0 }
}

/// The interactive loop. Returns the exit code.
pub fn run(paths: Paths, cfg: Config) -> i32 {
    let mut app = App::new(paths, cfg);
    let mut terminal = ratatui::init();
    let mut last = Instant::now();
    while !app.quit && !hung_up(0) {
        if terminal.draw(|f| draw(f, &app)).is_err() {
            break;
        }
        match event::poll(Duration::from_millis(250)) {
            // checked again here: on a terminal that has gone away, reading would never return
            Ok(true) if !hung_up(0) => match event::read() {
                Ok(Event::Key(k)) if k.kind == KeyEventKind::Press => {
                    if k.code == KeyCode::Char('c') && k.modifiers.contains(KeyModifiers::CONTROL) {
                        break;
                    }
                    app.key(k.code);
                }
                Ok(_) => {}
                Err(_) => break,
            },
            Ok(_) => {}
            Err(_) => break,
        }
        if last.elapsed() >= Duration::from_secs(1) {
            app.refresh();
            last = Instant::now();
        }
    }
    ratatui::restore();
    0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ctl::Window;
    use ratatui::backend::TestBackend;

    #[test]
    fn a_closed_terminal_is_noticed() {
        let mut fds = [0i32; 2];
        assert_eq!(unsafe { libc::pipe(fds.as_mut_ptr()) }, 0);
        assert!(!hung_up(fds[0]));
        unsafe { libc::close(fds[1]) };
        assert!(hung_up(fds[0]));
        unsafe { libc::close(fds[0]) };
    }
    use ratatui::Terminal;

    fn render(app: &App, w: u16, h: u16) -> String {
        let mut t = Terminal::new(TestBackend::new(w, h)).unwrap();
        t.draw(|f| draw(f, app)).unwrap();
        let buf = t.backend().buffer().clone();
        (0..h).map(|y| (0..w).map(|x| buf[(x, y)].symbol().to_string()).collect::<String>()).collect::<Vec<_>>().join("\n")
    }

    fn app() -> App {
        let paths = Paths { native: false, runtime: "/nonexistent".into(), state: "/nonexistent".into() };
        App::new(paths, Config::default())
    }

    #[test]
    fn the_screen_shows_the_state_the_windows_and_the_keys() {
        let mut a = app();
        a.status = Status {
            running: true, version: "0.1".into(), uptime_s: 125, width: 1280, height: 2772, scale: 2.0, refresh_hz: 120.0, gpu: "Mali-G1 Ultra".into(), vulkan: "1.4".into(), fps: 118,
            workspace: 1, clients: 2,
            windows: vec![Window { title: "foot".into(), app_id: "foot".into(), focused: true, workspace: 1, width: 640, height: 1386, ..Default::default() }, Window { title: "xterm".into(), x11: true, ..Default::default() }],
        };
        a.fps_history = vec![100, 118, 120];
        let s = render(&a, 110, 28);
        for want in ["running", "1280x2772", "2.00x", "workspace", "Mali-G1 Ultra", "118", "foot", "xterm", "X11", "s session", "q quit", "autostart"] {
            assert!(s.contains(want), "missing {want:?} in\n{s}");
        }
    }

    #[test]
    fn a_phone_sized_screen_gets_one_readable_column() {
        let mut a = app();
        a.status = Status { running: true, width: 1280, height: 2772, scale: 2.0, refresh_hz: 120.0, gpu: "Mali-G1".into(), fps: 60, workspace: 1, clients: 1,
            windows: vec![Window { title: "Terminal".into(), focused: true, workspace: 1, ..Default::default() }], ..Default::default() };
        let s = render(&a, 46, 36);
        for want in ["running", "1280x2772", "Mali-G1", "Terminal", "s session", "q quit", "autostart"] {
            assert!(s.contains(want), "missing {want:?} in\n{s}");
        }
    }

    #[test]
    fn restart_does_not_just_stop() {
        let mut a = app();
        a.cfg.session = "none".into();
        // a stale "running" state from the last refresh must not turn the restart into a plain stop
        a.session = Some(session::State { pid: 1, name: "xfce".into() });
        a.key(KeyCode::Char('r'));
        assert!(a.session.is_none(), "the old state is dropped");
        assert!(!a.note.contains("stopped"), "{}", a.note);
    }

    #[test]
    fn a_stopped_compositor_says_how_to_start_it() {
        let s = render(&app(), 100, 24);
        assert!(s.contains("not running") && s.contains("press c"), "{s}");
    }

    #[test]
    fn keys_change_the_options() {
        let mut a = app();
        a.cfg = Config::default();
        a.cfg.session = "none".into();
        // not saving to the real config in a test: point HOME at a temp dir
        let home = std::env::temp_dir().join(format!("twl-tui-test-{}", std::process::id()));
        std::env::set_var("XDG_CONFIG_HOME", &home);
        a.key(KeyCode::Char('a'));
        assert!(!a.cfg.autostart);
        a.key(KeyCode::Char('g'));
        assert!(!a.cfg.gpu);
        a.key(KeyCode::Char('t'));
        assert_eq!(a.cfg.touch, "direct");
        a.key(KeyCode::Char('s'));
        assert!(a.note.contains("none"), "{}", a.note);
        a.key(KeyCode::Char('q'));
        assert!(a.quit);
        assert!(Config::load().autostart == false, "the change was written to the config file");
        std::fs::remove_dir_all(home).ok();
    }
}
