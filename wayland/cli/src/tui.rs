//! The text UI (`pave` with no arguments): what is running, the GPU, the windows, and the few options.

use crate::compositor;
use crate::config::Config;
use crate::ctl::Status;
use crate::paths::Paths;
use crate::session::{self, installed};
use ratatui::crossterm::event::{self, DisableMouseCapture, EnableMouseCapture, Event, KeyCode, KeyEventKind, KeyModifiers, MouseButton, MouseEventKind};
use ratatui::crossterm::execute;
use ratatui::layout::{Constraint, Layout, Position, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Borders, Paragraph, Sparkline};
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
    /// the highlighted menu row
    pub selected: usize,
    pending: Option<Receiver<Result<(), String>>>,
}

impl App {
    pub fn new(paths: Paths, cfg: Config) -> App {
        let mut a = App { paths, cfg, status: Status::default(), session: None, fps_history: vec![], note: String::new(), log: vec![], quit: false, selected: 0, pending: None };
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
            // no desktop: this starts the display alone, which is a complete setup (programs are run with `pave run`)
            let have: Vec<String> = installed().iter().map(|d| d.name.to_string()).collect();
            let hint = if have.is_empty() { "run programs with `pave run <program>`".to_string() } else { format!("press d to pick a desktop ({}), then s", have.join(", ")) };
            if self.status.running {
                self.note = format!("the display is running; {hint}");
                return;
            }
            let paths = self.paths.clone();
            let (tx, rx) = channel();
            self.pending = Some(rx);
            self.note = "starting the display ...".into();
            std::thread::spawn(move || {
                let _ = tx.send(compositor::ensure(&paths, Duration::from_secs(20)));
            });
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

    fn activate(&mut self) {
        let key = MENU[self.selected].key;
        self.key(KeyCode::Char(key));
    }

    /// A tap or click: on a menu row it selects and runs it. False when it hit no row.
    pub fn click(&mut self, area: Rect, column: u16, row: u16) -> bool {
        let menu = areas(area).menu;
        let inner = Block::default().borders(Borders::ALL).inner(menu);
        if !inner.contains(Position { x: column, y: row }) {
            return false;
        }
        let i = first_row(self.selected, inner.height) + (row - inner.y) as usize;
        if i < MENU.len() {
            self.selected = i;
            self.activate();
            return true;
        }
        false
    }

    pub fn key(&mut self, code: KeyCode) {
        match code {
            KeyCode::Up | KeyCode::Char('k') => self.selected = (self.selected + MENU.len() - 1) % MENU.len(),
            KeyCode::Down | KeyCode::Char('j') | KeyCode::Tab => self.selected = (self.selected + 1) % MENU.len(),
            KeyCode::Enter | KeyCode::Char(' ') | KeyCode::Right => self.activate(),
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

struct Item {
    /// the shortcut key, also what selecting the row does
    key: char,
    help: &'static str,
}

const MENU: &[Item] = &[
    Item { key: 's', help: "Start or stop the desktop session" },
    Item { key: 'r', help: "Stop the session and start it again" },
    Item { key: 'd', help: "Which desktop to start (next start)" },
    Item { key: 'c', help: "The display app: open it or stop it" },
    Item { key: 'a', help: "Start the desktop when the app opens" },
    Item { key: 'g', help: "GPU for newly started programs" },
    Item { key: 't', help: "How touch moves the pointer" },
    Item { key: 'q', help: "Leave this menu (the desktop keeps running)" },
];

/// A menu row: what it does and the current value.
fn row(app: &App, key: char) -> (&'static str, String) {
    let on_off = |b: bool| if b { "on".to_string() } else { "off".to_string() };
    match key {
        's' => (if app.session.is_some() { "Stop desktop" } else if app.cfg.session == "none" { "Start display" } else { "Start desktop" }, String::new()),
        'r' => ("Restart desktop", String::new()),
        'd' => ("Desktop", app.cfg.session.clone()),
        'c' => (if app.status.running { "Stop display app" } else { "Open display app" }, String::new()),
        'a' => ("Autostart", on_off(app.cfg.autostart)),
        'g' => ("GPU acceleration", on_off(app.cfg.gpu)),
        't' => ("Touch mode", app.cfg.touch.clone()),
        _ => ("Quit", String::new()),
    }
}

struct Areas {
    head: Rect,
    status: Rect,
    menu: Rect,
    windows: Rect,
    log: Rect,
    foot: Rect,
}

fn areas(area: Rect) -> Areas {
    // on a short screen the log goes first, then the window list; the menu stays usable
    let log = if area.height >= 32 { 5 } else { 0 };
    let status = if area.height >= 20 { 6 } else { 0 };
    let menu = (MENU.len() as u16 + 2).min(area.height.saturating_sub(3 + status + log));
    let [head, status, menu, windows, log, foot] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Length(status),
        Constraint::Length(menu),
        Constraint::Min(0),
        Constraint::Length(log),
        Constraint::Length(2),
    ])
    .areas(area);
    Areas { head, status, menu, windows, log, foot }
}

/// The first menu row shown when not all fit: the selected one stays visible.
fn first_row(selected: usize, height: u16) -> usize {
    (selected + 1).saturating_sub((height as usize).max(1))
}

const DIM: Color = Color::DarkGray;
const ACCENT: Color = Color::Cyan;
// Termux themes draw the ANSI "black" as grey, unreadable on the accent colour: ask for real black.
const ON_ACCENT: Color = Color::Rgb(0, 0, 0);

fn card(title: &str) -> Block<'_> {
    Block::default().borders(Borders::ALL).border_type(BorderType::Rounded).border_style(Style::default().fg(DIM)).title(Span::styled(format!(" {title} "), Style::default().add_modifier(Modifier::BOLD).fg(ACCENT)))
}

fn kv(k: &str, v: String, colour: Color) -> Line<'static> {
    Line::from(vec![Span::styled(format!(" {k:<9}"), Style::default().fg(DIM)), Span::styled(v, Style::default().fg(colour))])
}

fn status_lines(app: &App) -> Vec<Line<'static>> {
    let st = &app.status;
    let dash = || "-".to_string();
    vec![
        match &app.session {
            Some(s) => kv("desktop", format!("{} running (pid {})", s.name, s.pid), Color::Green),
            None => kv("desktop", format!("{} stopped", app.cfg.session), Color::Yellow),
        },
        kv("screen", if st.running { format!("{}x{} @{:.0} Hz, scale {:.2}x", st.width, st.height, st.refresh_hz, st.scale) } else { dash() }, Color::Reset),
        kv("GPU", if st.gpu.is_empty() { dash() } else { st.gpu.chars().take(30).collect() }, Color::Reset),
        kv("frames/s", if st.running { format!("{}   workspace {}", st.fps, st.workspace) } else { dash() }, Color::Reset),
    ]
}

fn menu_lines(app: &App, width: u16, height: u16) -> Vec<Line<'static>> {
    let width = width as usize;
    MENU.iter()
        .enumerate()
        .skip(first_row(app.selected, height))
        .map(|(i, item)| {
            let (label, value) = row(app, item.key);
            let on = i == app.selected;
            let left = format!("{}{label}", if on { " ▶ " } else { "   " });
            let right = format!("{value}  {} ", item.key);
            let gap = width.saturating_sub(left.chars().count() + right.chars().count()).max(1);
            let style = if on { Style::default().bg(ACCENT).fg(ON_ACCENT).add_modifier(Modifier::BOLD) } else { Style::default() };
            Line::from(vec![Span::raw(left), Span::raw(" ".repeat(gap)), Span::raw(right)]).style(style)
        })
        .collect()
}

fn window_lines(app: &App, width: u16) -> Vec<Line<'static>> {
    let st = &app.status;
    let tw = (width as usize).saturating_sub(14).clamp(10, 40);
    let mut lines: Vec<Line> = st
        .windows
        .iter()
        .map(|w| {
            let mark = if w.focused { " ● " } else { "   " };
            let style = if w.focused { Style::default().fg(Color::Yellow).add_modifier(Modifier::BOLD) } else if w.minimized { Style::default().fg(DIM) } else { Style::default() };
            let title: String = if w.title.is_empty() { "(untitled)" } else { &w.title }.chars().take(tw).collect();
            Line::styled(format!("{mark}{title:<tw$} {}{}", if w.dmabuf { "GPU" } else { "cpu" }, if w.x11 { " X11" } else { "" }), style)
        })
        .collect();
    if lines.is_empty() {
        lines.push(Line::styled(if st.running { " no windows yet" } else { " waiting for the display app" }, Style::default().fg(DIM)));
    }
    lines
}

pub fn draw(f: &mut Frame, app: &App) {
    let a = areas(f.area());
    let st = &app.status;
    let state = if st.running { Span::styled(format!("● running, up {}", uptime(st.uptime_s)), Style::default().fg(Color::Green)) } else { Span::styled("○ not running", Style::default().fg(Color::Red)) };
    let head = Line::from(vec![Span::styled(" Pave ", Style::default().add_modifier(Modifier::BOLD).bg(ACCENT).fg(ON_ACCENT)), Span::raw("  "), state]);
    f.render_widget(Paragraph::new(head), a.head);

    if a.status.height > 0 {
        let block = card("Status");
        let inner = block.inner(a.status);
        f.render_widget(block, a.status);
        // a wide screen has room for the frame rate over time
        let [text, graph] = Layout::horizontal([Constraint::Min(0), Constraint::Length(if inner.width >= 80 { 32 } else { 0 })]).areas(inner);
        f.render_widget(Paragraph::new(status_lines(app)), text);
        f.render_widget(Sparkline::default().data(&app.fps_history).style(Style::default().fg(Color::Magenta)), graph);
    }

    let menu = card("Menu");
    let inner = menu.inner(a.menu);
    f.render_widget(Paragraph::new(menu_lines(app, inner.width, inner.height)).block(menu), a.menu);
    if a.windows.height >= 3 {
        f.render_widget(Paragraph::new(window_lines(app, a.windows.width)).block(card("Windows")), a.windows);
    }
    if a.log.height > 0 {
        let log: Vec<Line> = app.log.iter().rev().take(a.log.height.saturating_sub(2) as usize).rev().map(|l| Line::styled(l.clone(), Style::default().fg(DIM))).collect();
        f.render_widget(Paragraph::new(log).block(card("Session log")), a.log);
    }

    // the last message, else what the selected row does
    let message = if app.note.is_empty() { Line::styled(format!(" {}", MENU[app.selected].help), Style::default().fg(Color::Gray)) } else { Line::styled(format!(" {}", app.note), Style::default().fg(Color::Yellow)) };
    f.render_widget(Paragraph::new(vec![message, Line::styled(" ↑↓ choose · Enter or tap · q quit", Style::default().fg(DIM))]), a.foot);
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
    let _ = execute!(std::io::stdout(), EnableMouseCapture); // taps in Termux arrive as mouse clicks
    let mut last = Instant::now();
    // While the program takes the taps, Termux cannot open its keyboard for one. A tap beside the menu hands the screen
    // back for a moment, so the next tap does.
    let mut released: Option<Instant> = None;
    while !app.quit && !hung_up(0) {
        if released.is_some_and(|t| t.elapsed() >= Duration::from_secs(5)) {
            let _ = execute!(std::io::stdout(), EnableMouseCapture);
            released = None;
            app.note.clear();
        }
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
                    if released.take().is_some() {
                        let _ = execute!(std::io::stdout(), EnableMouseCapture);
                    }
                    app.note.clear();
                    app.key(k.code);
                }
                Ok(Event::Mouse(m)) if m.kind == MouseEventKind::Down(MouseButton::Left) => {
                    if let Ok(size) = terminal.size() {
                        app.note.clear();
                        if !app.click(Rect::new(0, 0, size.width, size.height), m.column, m.row) {
                            let _ = execute!(std::io::stdout(), DisableMouseCapture);
                            released = Some(Instant::now());
                        }
                    }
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
    let _ = execute!(std::io::stdout(), DisableMouseCapture);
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
        let paths = Paths { native: false, guest: false, runtime: "/nonexistent".into(), state: "/nonexistent".into() };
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
        for want in ["running", "1280x2772", "2.00x", "workspace", "Mali-G1 Ultra", "118", "foot", "xterm", "X11", "Start display", "Autostart", "q quit"] {
            assert!(s.contains(want), "missing {want:?} in\n{s}");
        }
    }

    #[test]
    fn a_phone_sized_screen_gets_one_readable_column() {
        let mut a = app();
        a.status = Status { running: true, width: 1280, height: 2772, scale: 2.0, refresh_hz: 120.0, gpu: "Mali-G1".into(), fps: 60, workspace: 1, clients: 1,
            windows: vec![Window { title: "Terminal".into(), focused: true, workspace: 1, ..Default::default() }], ..Default::default() };
        let s = render(&a, 46, 36);
        for want in ["running", "1280x2772", "Mali-G1", "Terminal", "Start display", "Quit", "Autostart", "q quit"] {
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
        assert!(s.contains("not running") && s.contains("Open display app"), "{s}");
    }

    #[test]
    fn arrows_choose_and_a_tap_runs_the_row() {
        let mut a = app();
        a.key(KeyCode::Up);
        assert_eq!(a.selected, MENU.len() - 1, "wraps around");
        a.key(KeyCode::Enter);
        assert!(a.quit, "Enter runs the highlighted row");
        let mut a = app();
        let area = Rect::new(0, 0, 46, 36);
        let screen = render(&a, area.width, area.height);
        let y = screen.lines().position(|l| l.contains("Quit")).expect("the Quit row") as u16;
        a.click(area, 5, 0);
        assert!(!a.quit, "a tap outside the menu does nothing");
        a.click(area, 5, y);
        assert!(a.quit && a.selected == MENU.len() - 1);
    }

    #[test]
    fn a_short_screen_still_shows_the_selected_row() {
        let mut a = app();
        a.selected = MENU.len() - 1;
        let s = render(&a, 40, 10);
        assert!(s.contains("▶ Quit"), "{s}");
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
        // no desktop chosen: s starts the display alone (here there is no app to start, so it is only under way)
        a.key(KeyCode::Char('s'));
        assert!(a.note.contains("starting the display"), "{}", a.note);
        a.pending = None;
        a.status.running = true;
        a.key(KeyCode::Char('s'));
        assert!(a.note.contains("display is running"), "{}", a.note);
        a.key(KeyCode::Char('q'));
        assert!(a.quit);
        assert!(Config::load().autostart == false, "the change was written to the config file");
        std::fs::remove_dir_all(home).ok();
    }
}
