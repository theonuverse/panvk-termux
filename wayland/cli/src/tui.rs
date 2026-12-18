//! The text UI (`pave` with no arguments, on a terminal): the display, the desktop, the settings and the health of the setup.
//!
//! Nothing here blocks the screen: the status comes from a poller thread, and every slow action (opening the Pave app, stopping a desktop,
//! the doctor's probes) runs on a thread of its own with a live line (spinner, stage, time). Nothing here opens the Pave app unless
//! the user chose "Start display".

use crate::compositor;
use crate::config::Config;
use crate::ctl::Status;
use crate::debug;
use crate::doctor::{self, Check};
use crate::paths::Paths;
use crate::session::{self, installed};
use crate::stop;
use crate::ui::{self, Look, Tone};
use ratatui::crossterm::event::{self, DisableMouseCapture, EnableMouseCapture, Event, KeyCode, KeyEventKind, KeyModifiers, MouseButton, MouseEventKind};
use ratatui::crossterm::execute;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;
use ratatui::Frame;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::{Duration, Instant};

/// What the poller thread reads once or twice a second.
struct Polled {
    status: Status,
    session: Option<session::State>,
    log: Vec<String>,
}

/// A message from a task thread.
enum Msg {
    /// what it is doing now
    Step(String),
    Done(Result<String, String>),
}

struct Task {
    label: String,
    step: String,
    started: Instant,
    rx: Receiver<Msg>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum View {
    Main,
    Doctor,
    Logs,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Act {
    Display,
    Desktop,
    Restart,
    Pick,
    Gpu,
    Autostart,
    Touch,
    Doctor,
    Debug,
    Logs,
    Quit,
}

struct Row {
    act: Act,
    key: char,
    /// the heading drawn above this row
    section: Option<&'static str>,
}

const ROWS: &[Row] = &[
    Row { act: Act::Display, key: 'c', section: Some("Display") },
    Row { act: Act::Desktop, key: 's', section: Some("Desktop") },
    Row { act: Act::Restart, key: 'r', section: None },
    Row { act: Act::Pick, key: 'd', section: None },
    Row { act: Act::Gpu, key: 'g', section: Some("Settings") },
    Row { act: Act::Autostart, key: 'a', section: None },
    Row { act: Act::Touch, key: 't', section: None },
    Row { act: Act::Doctor, key: 'h', section: Some("Health") },
    Row { act: Act::Debug, key: 'b', section: None },
    Row { act: Act::Logs, key: 'l', section: None },
    Row { act: Act::Quit, key: 'q', section: None },
];

struct Note {
    text: String,
    tone: Tone,
    at: Instant,
}

pub struct App {
    pub paths: Paths,
    pub cfg: Config,
    pub look: Look,
    pub status: Status,
    /// false until the poller has answered once
    pub known: bool,
    pub session: Option<session::State>,
    pub log: Vec<String>,
    pub view: View,
    pub selected: usize,
    pub quit: bool,
    pub debug: bool,
    note: Option<Note>,
    task: Option<Task>,
    tick: usize,
    poll_rx: Option<Receiver<Polled>>,
    kick: Option<Sender<()>>,
    doctor_rx: Option<Receiver<Vec<Check>>>,
    pub checks: Option<Vec<Check>>,
    pub log_file: usize,
    pub log_lines: Vec<String>,
    pub scroll: usize,
}

fn spawn_poller(paths: Paths) -> (Receiver<Polled>, Sender<()>) {
    let (tx, rx) = channel();
    let (kick_tx, kick_rx) = channel::<()>();
    let _ = std::thread::Builder::new().name("pave-poll".into()).spawn(move || loop {
        let polled = Polled { status: Status::fetch(&paths.ctl_socket()), session: session::running(&paths), log: tail(&paths.session_log(), 40) };
        if tx.send(polled).is_err() {
            return;
        }
        match kick_rx.recv_timeout(Duration::from_millis(800)) {
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => return,
            _ => {}
        }
    });
    (rx, kick_tx)
}

impl App {
    /// Ready at once: nothing is read here (the poller answers a moment later).
    pub fn new(paths: Paths, cfg: Config) -> App {
        let debug = debug::on(&paths);
        App {
            paths, cfg, look: Look::stdout(), status: Status::default(), known: false, session: None, log: vec![], view: View::Main, selected: 0, quit: false, debug,
            note: None, task: None, tick: 0, poll_rx: None, kick: None, doctor_rx: None, checks: None, log_file: 0, log_lines: vec![], scroll: 0,
        }
    }

    fn start_poller(&mut self) {
        let (rx, kick) = spawn_poller(self.paths.clone());
        self.poll_rx = Some(rx);
        self.kick = Some(kick);
    }

    /// Takes in whatever the threads have said since the last call.
    pub fn refresh(&mut self) {
        self.tick += 1;
        if let Some(rx) = &self.poll_rx {
            let mut last = None;
            while let Ok(p) = rx.try_recv() {
                last = Some(p);
            }
            if let Some(p) = last {
                self.status = p.status;
                self.session = p.session;
                self.log = p.log;
                self.known = true;
            }
        }
        let mut done = None;
        if let Some(t) = &mut self.task {
            while let Ok(m) = t.rx.try_recv() {
                match m {
                    Msg::Step(s) => t.step = s,
                    Msg::Done(r) => done = Some(r),
                }
            }
        }
        if let Some(r) = done {
            self.task = None;
            self.note = Some(match r {
                Ok(t) => Note { text: t, tone: Tone::Ok, at: Instant::now() },
                Err(e) => Note { text: e, tone: Tone::Bad, at: Instant::now() },
            });
            if let Some(k) = &self.kick {
                let _ = k.send(());
            }
        }
        if let Some(rx) = &self.doctor_rx {
            if let Ok(c) = rx.try_recv() {
                self.checks = Some(c);
                self.doctor_rx = None;
            }
        }
        if self.note.as_ref().is_some_and(|n| n.at.elapsed() > Duration::from_secs(10)) {
            self.note = None;
        }
    }

    fn say(&mut self, tone: Tone, text: impl Into<String>) {
        self.note = Some(Note { text: text.into(), tone, at: Instant::now() });
    }

    fn busy(&self) -> bool {
        self.task.is_some()
    }

    /// Runs `work` on a thread; its progress and result come back through `refresh`.
    fn spawn(&mut self, label: &str, work: impl FnOnce(&Sender<Msg>) -> Result<String, String> + Send + 'static) {
        let (tx, rx) = channel();
        self.note = None;
        self.task = Some(Task { label: label.into(), step: String::new(), started: Instant::now(), rx });
        let _ = std::thread::Builder::new().name("pave-task".into()).spawn(move || {
            let r = work(&tx);
            let _ = tx.send(Msg::Done(r));
        });
    }

    fn save(&mut self) {
        if let Err(e) = self.cfg.save() {
            self.say(Tone::Bad, format!("cannot save the config: {e}"));
        }
    }

    /// Stops the desktop in two waves, reporting each phase as a step.
    fn stop_desktop(paths: &Paths, tx: &Sender<Msg>) -> Result<String, String> {
        let name = session::read_state(paths).map(|s| s.name).unwrap_or_default();
        let t0 = Instant::now();
        let r = session::stop(paths, false, &mut |p| {
            let what = match p.phase {
                stop::Phase::Shell => "closing the shell",
                stop::Phase::Apps => "closing apps",
                stop::Phase::Session => "ending the session",
                stop::Phase::Kill => "killing what is left",
            };
            let _ = tx.send(Msg::Step(format!("{what} {} {} left {} {}", ui_dot(), p.left, ui_dot(), ui::secs(p.elapsed))));
        });
        match r {
            Some(r) if r.killed.is_empty() => Ok(format!("{name} stopped in {}", ui::secs(t0.elapsed()))),
            Some(r) => Ok(format!("{name} stopped in {}; killed: {}", ui::secs(t0.elapsed()), r.killed.join(", "))),
            None => Ok("no desktop was running".into()),
        }
    }

    fn toggle_display(&mut self) {
        if self.busy() {
            return self.say(Tone::Warn, "busy: wait for the current action");
        }
        let paths = self.paths.clone();
        if self.status.running {
            let had_session = self.session.is_some();
            self.spawn("stopping the display", move |tx| {
                if had_session {
                    Self::stop_desktop(&paths, tx)?;
                }
                let _ = tx.send(Msg::Step("stopping the app".into()));
                let t = Instant::now();
                match compositor::stop(&paths)? {
                    compositor::Stopped::NotRunning => Ok("the display was not running".into()),
                    compositor::Stopped::Socket => Ok(format!("display stopped in {}", ui::secs(t.elapsed()))),
                    compositor::Stopped::Am => Ok(format!("display stopped in {} (through am)", ui::secs(t.elapsed()))),
                }
            });
        } else {
            self.spawn("starting the display", move |tx| {
                let _ = tx.send(Msg::Step("opening the Pave app".into()));
                let t = Instant::now();
                compositor::start_display(&paths, Duration::from_secs(5), &mut |w| {
                    let _ = tx.send(Msg::Step(format!("waiting for the app {} {}", ui_dot(), ui::secs(w))));
                })?;
                Ok(format!("display running ({})", ui::secs(t.elapsed())))
            });
        }
    }

    fn need_display(&mut self) -> bool {
        if self.status.running {
            return true;
        }
        self.say(Tone::Warn, "the display is off: Start display first (c)");
        false
    }

    fn desktop_name(&mut self) -> Option<String> {
        if self.cfg.session == "none" {
            let have: Vec<String> = installed().iter().map(|d| d.name.to_string()).collect();
            let hint = if have.is_empty() { "no desktop is installed here".to_string() } else { format!("choose one with d ({})", have.join(", ")) };
            self.say(Tone::Warn, format!("no desktop chosen: {hint}"));
            return None;
        }
        Some(self.cfg.session.clone())
    }

    fn toggle_desktop(&mut self) {
        if self.busy() {
            return self.say(Tone::Warn, "busy: wait for the current action");
        }
        let paths = self.paths.clone();
        if self.session.is_some() {
            let name = self.session.as_ref().map(|s| s.name.clone()).unwrap_or_default();
            self.spawn(&format!("stopping {name}"), move |tx| Self::stop_desktop(&paths, tx));
            return;
        }
        if !self.need_display() {
            return;
        }
        let Some(name) = self.desktop_name() else { return };
        let cfg = self.cfg.clone();
        self.spawn(&format!("starting {name}"), move |_| {
            session::start(&paths, &cfg, &name).map(|s| format!("{} started (pid {})", s.name, s.pid))
        });
    }

    fn restart_desktop(&mut self) {
        if self.busy() {
            return self.say(Tone::Warn, "busy: wait for the current action");
        }
        if !self.need_display() {
            return;
        }
        let Some(name) = self.desktop_name() else { return };
        let (paths, cfg, had) = (self.paths.clone(), self.cfg.clone(), self.session.is_some());
        self.spawn(&format!("restarting {name}"), move |tx| {
            if had {
                Self::stop_desktop(&paths, tx)?;
            }
            let _ = tx.send(Msg::Step(format!("starting {name}")));
            session::start(&paths, &cfg, &name).map(|s| format!("{} restarted (pid {})", s.name, s.pid))
        });
    }

    fn cycle_session(&mut self) {
        let mut names: Vec<String> = installed().iter().map(|d| d.name.to_string()).collect();
        names.push("none".into());
        let i = names.iter().position(|n| *n == self.cfg.session).map(|i| (i + 1) % names.len()).unwrap_or(0);
        self.cfg.session = names[i].clone();
        self.save();
        self.say(Tone::Ok, format!("desktop: {} (used at the next start)", self.cfg.session));
    }

    fn open_doctor(&mut self) {
        self.view = View::Doctor;
        if self.doctor_rx.is_some() {
            return;
        }
        self.checks = None;
        let (tx, rx) = channel();
        self.doctor_rx = Some(rx);
        let (paths, cfg) = (self.paths.clone(), self.cfg.clone());
        let _ = std::thread::Builder::new().name("pave-doctor".into()).spawn(move || {
            let _ = tx.send(doctor::run(&paths, &cfg));
        });
    }

    fn open_logs(&mut self) {
        self.view = View::Logs;
        self.load_log();
    }

    fn load_log(&mut self) {
        let files = debug::log_files(&self.paths);
        self.log_lines = tail(&files[self.log_file % files.len()], 400);
        self.scroll = self.log_lines.len().saturating_sub(1);
    }

    fn activate(&mut self, act: Act) {
        match act {
            Act::Display => self.toggle_display(),
            Act::Desktop => self.toggle_desktop(),
            Act::Restart => self.restart_desktop(),
            Act::Pick => self.cycle_session(),
            Act::Gpu => {
                self.cfg.gpu = !self.cfg.gpu;
                self.save();
                self.say(Tone::Ok, format!("GPU acceleration {} for programs started from now on", on_off(self.cfg.gpu)));
            }
            Act::Autostart => {
                self.cfg.autostart = !self.cfg.autostart;
                self.save();
                self.say(Tone::Ok, format!("autostart {}: the desktop {} when the Pave app opens", on_off(self.cfg.autostart), if self.cfg.autostart { "starts" } else { "stays off" }));
            }
            Act::Touch => {
                self.cfg.touch = match self.cfg.touch.as_str() { "trackpad" => "direct", "direct" => "auto", _ => "trackpad" }.into();
                self.save();
                self.say(Tone::Ok, format!("touch: {}", self.cfg.touch));
            }
            Act::Doctor => self.open_doctor(),
            Act::Debug => {
                let want = !self.debug;
                match debug::set(&self.paths, want) {
                    Ok(()) => {
                        self.debug = want;
                        self.say(Tone::Ok, format!("debug {}: stop times go to stop.log", on_off(want)));
                    }
                    Err(e) => self.say(Tone::Bad, format!("cannot change debug: {e}")),
                }
            }
            Act::Logs => self.open_logs(),
            Act::Quit => self.quit = true,
        }
    }

    fn activate_selected(&mut self) {
        self.activate(ROWS[self.selected].act);
    }

    pub fn key(&mut self, code: KeyCode) {
        match self.view {
            View::Main => self.key_main(code),
            View::Doctor => match code {
                KeyCode::Esc | KeyCode::Char('q') | KeyCode::Left | KeyCode::Char('h') => self.view = View::Main,
                KeyCode::Char('r') | KeyCode::Enter => {
                    if self.doctor_rx.is_none() {
                        self.open_doctor();
                    }
                }
                _ => {}
            },
            View::Logs => match code {
                KeyCode::Esc | KeyCode::Char('q') | KeyCode::Left => self.view = View::Main,
                KeyCode::Up | KeyCode::Char('k') => self.scroll = self.scroll.saturating_sub(1),
                KeyCode::Down | KeyCode::Char('j') => self.scroll = (self.scroll + 1).min(self.log_lines.len().saturating_sub(1)),
                KeyCode::PageUp => self.scroll = self.scroll.saturating_sub(10),
                KeyCode::PageDown => self.scroll = (self.scroll + 10).min(self.log_lines.len().saturating_sub(1)),
                KeyCode::Char('g') | KeyCode::Home => self.scroll = 0,
                KeyCode::Char('G') | KeyCode::End => self.scroll = self.log_lines.len().saturating_sub(1),
                KeyCode::Tab | KeyCode::Right => {
                    self.log_file = (self.log_file + 1) % debug::log_files(&self.paths).len();
                    self.load_log();
                }
                KeyCode::Char('r') => self.load_log(),
                KeyCode::Char('c') => {
                    let n = debug::clear_logs(&self.paths);
                    self.load_log();
                    self.say(Tone::Ok, format!("{n} log file{} cleared", if n == 1 { "" } else { "s" }));
                }
                _ => {}
            },
        }
    }

    fn key_main(&mut self, code: KeyCode) {
        match code {
            KeyCode::Up | KeyCode::Char('k') => self.selected = (self.selected + ROWS.len() - 1) % ROWS.len(),
            KeyCode::Down | KeyCode::Char('j') | KeyCode::Tab => self.selected = (self.selected + 1) % ROWS.len(),
            KeyCode::Enter | KeyCode::Char(' ') | KeyCode::Right => self.activate_selected(),
            KeyCode::Esc => self.quit = true,
            KeyCode::Char(c) => {
                if let Some(i) = ROWS.iter().position(|r| r.key == c) {
                    self.selected = i;
                    self.activate(ROWS[i].act);
                }
            }
            _ => {}
        }
    }

    /// A tap or click on the main menu: on a row it selects and runs it. False when it hit no row.
    pub fn click(&mut self, area: Rect, column: u16, row: u16) -> bool {
        if self.view != View::Main {
            return false;
        }
        let g = geometry(self, area);
        if column >= g.menu.x + g.menu.width || column < g.menu.x || row < g.menu.y || row >= g.menu.y + g.menu.height {
            return false;
        }
        let (_, map) = menu_lines(self, g.menu.width, g.menu.height);
        match map.get((row - g.menu.y) as usize).copied().flatten() {
            Some(i) => {
                self.selected = i;
                self.activate_selected();
                true
            }
            None => false,
        }
    }
}

fn ui_dot() -> &'static str {
    "·"
}

fn on_off(b: bool) -> &'static str {
    if b { "on" } else { "off" }
}

fn tail(path: &std::path::Path, n: usize) -> Vec<String> {
    use std::io::{Read, Seek, SeekFrom};
    let Ok(mut f) = std::fs::File::open(path) else { return vec![] };
    // only the end of a big log
    let len = f.metadata().map(|m| m.len()).unwrap_or(0);
    let _ = f.seek(SeekFrom::Start(len.saturating_sub(64 * 1024)));
    let mut t = String::new();
    let _ = f.read_to_string(&mut t).or_else(|_| {
        let _ = f.seek(SeekFrom::Start(len.saturating_sub(64 * 1024) + 1));
        f.read_to_string(&mut t)
    });
    let lines: Vec<&str> = t.lines().collect();
    lines[lines.len().saturating_sub(n)..].iter().map(|l| l.chars().take(300).collect()).collect()
}

/// (label, value and its tone) of a row, as it looks now.
fn row_text(app: &App, act: Act) -> (String, Option<(String, Tone)>) {
    let flag = |b: bool| (format!("{} {}", app.look.dot(b), on_off(b)), if b { Tone::Ok } else { Tone::Dim });
    match act {
        Act::Display => (if app.status.running { "Stop display" } else { "Start display" }.into(), None),
        Act::Desktop => (if app.session.is_some() { "Stop desktop" } else { "Start desktop" }.into(), None),
        Act::Restart => ("Restart desktop".into(), None),
        Act::Pick => ("Desktop to start".into(), Some((app.cfg.session.clone(), Tone::Plain))),
        Act::Gpu => ("GPU acceleration".into(), Some(flag(app.cfg.gpu))),
        Act::Autostart => ("Autostart".into(), Some(flag(app.cfg.autostart))),
        Act::Touch => ("Touch mode".into(), Some((app.cfg.touch.clone(), Tone::Plain))),
        Act::Doctor => ("Doctor".into(), None),
        Act::Debug => ("Debug logging".into(), Some(flag(app.debug))),
        Act::Logs => ("Logs".into(), None),
        Act::Quit => ("Quit".into(), None),
    }
}

/// What the selected row does, for the footer.
fn help(app: &App, act: Act) -> String {
    match act {
        Act::Display => if app.status.running {
            "Closes the desktop first, then the Pave app. The next start finds nothing left over".into()
        } else {
            "Opens the Pave app. Android starts it only while Termux or Pave is in front".into()
        },
        Act::Desktop => if app.session.is_some() { "Asks the apps to end, then the session: about a second".into() } else { "Starts the chosen desktop on the running display".into() },
        Act::Restart => "Stops the desktop and starts it again".into(),
        Act::Pick => "Which desktop Start uses: the next one that is installed".into(),
        Act::Gpu => "Vulkan, Zink and zero-copy for programs started from now on".into(),
        Act::Autostart => "Start the desktop when the Pave app opens. Opening this menu never does".into(),
        Act::Touch => "How touch moves the pointer: trackpad, direct or auto".into(),
        Act::Doctor => "Checks the display, the GPU driver, KWin and the sockets".into(),
        Act::Debug => "Writes when each process of a stopped desktop ended (stop.log)".into(),
        Act::Logs => "The desktop's log and the debug logs. They can be cleared there".into(),
        Act::Quit => "Leave this menu. The display and the desktop keep running".into(),
    }
}

struct Geometry {
    head: Rect,
    status: Rect,
    menu: Rect,
    activity: Rect,
    foot: Rect,
    /// beside the menu on a wide screen
    side: Option<Rect>,
}

fn geometry(app: &App, area: Rect) -> Geometry {
    let wide = area.width >= 100;
    let (main, side) = if wide {
        let [m, s] = Layout::horizontal([Constraint::Length(54), Constraint::Min(30)]).areas(area);
        (m, Some(Rect { x: s.x + 2, width: s.width.saturating_sub(2), ..s }))
    } else {
        (area, None)
    };
    let status = if main.height >= 24 { 5 } else if main.height >= 14 { 4 } else { 0 };
    let _ = app;
    let [head, status, menu, activity, foot] =
        Layout::vertical([Constraint::Length(2), Constraint::Length(status), Constraint::Min(3), Constraint::Length(1), Constraint::Length(3)]).areas(main);
    Geometry { head, status, menu, activity, foot, side }
}

/// The menu: section headings and rows, scrolled so the selected row shows. The second value maps each visible line to its row.
fn menu_lines(app: &App, width: u16, height: u16) -> (Vec<Line<'static>>, Vec<Option<usize>>) {
    let l = &app.look;
    let w = width as usize;
    let mut all: Vec<(Line<'static>, Option<usize>)> = vec![];
    let mut selected_line = 0;
    let mut selected_top = 0;
    for (i, r) in ROWS.iter().enumerate() {
        if let Some(sec) = r.section {
            if !all.is_empty() {
                all.push((Line::raw(""), None));
            }
            all.push((Line::styled(format!(" {}", sec.to_uppercase()), l.style(Tone::Dim, false)), None));
            if i == app.selected {
                selected_top = all.len() - 1;
            }
        }
        let on = i == app.selected;
        let (label, value) = row_text(app, r.act);
        let left = format!(" {} {label}", if on { l.arrow() } else { " " });
        let (vtext, vtone) = value.unwrap_or((String::new(), Tone::Plain));
        let key = format!("{} ", r.key);
        let right_len = if vtext.is_empty() { key.chars().count() } else { vtext.chars().count() + 2 + key.chars().count() };
        let gap = w.saturating_sub(left.chars().count() + right_len).max(1);
        let base = if on { l.style(Tone::Accent, true) } else { l.style(Tone::Plain, false) };
        let mut spans = vec![Span::styled(left, base), Span::raw(" ".repeat(gap))];
        if !vtext.is_empty() {
            spans.push(Span::styled(vtext, if on { base } else { l.style(vtone, false) }));
            spans.push(Span::raw("  "));
        }
        spans.push(Span::styled(key, l.style(Tone::Dim, false)));
        if on {
            selected_line = all.len();
            if r.section.is_none() {
                selected_top = selected_top.min(selected_line);
            } else {
                selected_top = selected_line - 1;
            }
        }
        all.push((Line::from(spans), Some(i)));
    }
    let h = (height as usize).max(1);
    // show the selected row; when it opens a section, its heading too
    let start = if selected_line < h { 0 } else { (selected_line + 1).saturating_sub(h) };
    let start = if selected_line - start + 1 >= h && selected_top < selected_line && selected_line - selected_top < h { start.min(selected_top).max(start.saturating_sub(0)) } else { start };
    let slice: Vec<(Line<'static>, Option<usize>)> = all.into_iter().skip(start).take(h).collect();
    let map = slice.iter().map(|(_, m)| *m).collect();
    (slice.into_iter().map(|(l, _)| l).collect(), map)
}

fn status_lines(app: &App) -> Vec<Line<'static>> {
    let l = &app.look;
    let st = &app.status;
    let label = |t: &str| Span::styled(format!(" {t:<8} "), l.style(Tone::Dim, false));
    let display = if !app.known {
        vec![label("Display"), Span::styled("checking…".to_string(), l.style(Tone::Dim, false))]
    } else if st.running {
        vec![
            label("Display"),
            Span::styled(l.dot(true).to_string(), l.style(Tone::Ok, false)),
            Span::raw(format!(" {}{}{} @{:.0} Hz", st.width, l.times(), st.height, st.refresh_hz)),
        ]
    } else {
        vec![label("Display"), Span::styled(l.dot(false).to_string(), l.style(Tone::Dim, false)), Span::styled(" not running".to_string(), l.style(Tone::Dim, false))]
    };
    let desktop = match &app.session {
        Some(s) => vec![label("Desktop"), Span::styled(l.dot(true).to_string(), l.style(Tone::Ok, false)), Span::raw(format!(" {} {} pid {}", s.name, l.middot(), s.pid))],
        None => vec![label("Desktop"), Span::styled(l.dot(false).to_string(), l.style(Tone::Dim, false)), Span::styled(format!(" {} stopped", app.cfg.session), l.style(Tone::Dim, false))],
    };
    let gpu = vec![
        label("GPU"),
        Span::raw(if !st.running || st.gpu.is_empty() { "-".to_string() } else if st.vulkan.is_empty() { st.gpu.clone() } else { format!("{} {} Vulkan {}", st.gpu, l.middot(), st.vulkan) }),
    ];
    let mut v = vec![Line::from(display), Line::from(desktop), Line::from(gpu)];
    v.push(Line::from(vec![label("Windows"), Span::raw(if st.running { st.windows.len().to_string() } else { "-".into() })]));
    v
}

fn header(app: &App, width: u16) -> Vec<Line<'static>> {
    let l = &app.look;
    let state = if !app.known {
        ("checking".to_string(), Tone::Dim)
    } else if app.status.running {
        (format!("{} display up {}", l.dot(true), ui::uptime(app.status.uptime_s)), Tone::Ok)
    } else {
        (format!("{} display off", l.dot(false)), Tone::Dim)
    };
    let left = " Pave";
    let right = format!("{} ", state.0);
    let gap = (width as usize).saturating_sub(left.chars().count() + right.chars().count()).max(1);
    vec![
        Line::from(vec![Span::styled(left, l.style(Tone::Accent, true)), Span::raw(" ".repeat(gap)), Span::styled(right, l.style(state.1, false))]),
        Line::styled(l.rule(width as usize), l.style(Tone::Dim, false)),
    ]
}

fn activity(app: &App, width: u16) -> Line<'static> {
    let l = &app.look;
    let clip = |s: String| -> String { s.chars().take(width as usize - 1).collect() };
    if let Some(t) = &app.task {
        let text = format!(" {} {}{}{}", l.spinner(app.tick), t.label, if t.step.is_empty() { String::new() } else { format!(" {} {}", l.middot(), t.step) }, format!(" {} {}", l.middot(), ui::secs(t.started.elapsed())));
        return Line::styled(clip(text), l.style(Tone::Warn, false));
    }
    if let Some(n) = &app.note {
        let mark = match n.tone {
            Tone::Bad => l.cross(),
            Tone::Warn => l.warn(),
            _ => l.tick(),
        };
        return Line::styled(clip(format!(" {mark} {}", n.text)), l.style(n.tone, false));
    }
    Line::raw("")
}

fn footer(app: &App, width: u16) -> Vec<Line<'static>> {
    let l = &app.look;
    let w = width as usize;
    let help_text = format!(" {}", help(app, ROWS[app.selected].act));
    let _ = w;
    let keys = if w >= 60 { " j/k move · Enter run · letters jump · q quit" } else { " j/k move · Enter · q quit" };
    let keys = if l.unicode { keys.to_string() } else { keys.replace('·', "-") };
    vec![Line::styled(help_text, l.style(Tone::Plain, false)), Line::styled(keys, l.style(Tone::Dim, false))]
}

fn side_lines(app: &App, width: u16, height: u16) -> Vec<Line<'static>> {
    let l = &app.look;
    let w = width as usize;
    let mut v = vec![Line::styled(" WINDOWS".to_string(), l.style(Tone::Dim, false))];
    if app.status.windows.is_empty() {
        v.push(Line::styled(if app.status.running { " none yet" } else { " the display is not running" }.to_string(), l.style(Tone::Dim, false)));
    }
    for win in app.status.windows.iter().take(6) {
        let title: String = if win.title.is_empty() { "(untitled)".into() } else { win.title.clone() };
        let tag = format!(" {}{}", if win.dmabuf { "GPU" } else { "cpu" }, if win.x11 { " X11" } else { "" });
        let room = w.saturating_sub(4 + tag.chars().count());
        let title: String = title.chars().take(room).collect();
        v.push(Line::from(vec![
            Span::styled(format!(" {} ", if win.focused { l.arrow() } else { " " }), l.style(Tone::Accent, false)),
            Span::raw(title),
            Span::styled(tag, l.style(Tone::Dim, false)),
        ]));
    }
    v.push(Line::raw(""));
    v.push(Line::styled(" SESSION LOG".to_string(), l.style(Tone::Dim, false)));
    let room = (height as usize).saturating_sub(v.len());
    let take = room.min(app.log.len());
    for line in &app.log[app.log.len() - take..] {
        v.push(Line::styled(format!(" {}", line.chars().take(w.saturating_sub(2)).collect::<String>()), l.style(Tone::Dim, false)));
    }
    v
}

fn draw_doctor(f: &mut Frame, app: &App) {
    let l = &app.look;
    let area = f.area();
    let mut lines = vec![
        Line::from(vec![Span::styled(" Doctor".to_string(), l.style(Tone::Accent, true))]),
        Line::styled(l.rule(area.width as usize), l.style(Tone::Dim, false)),
    ];
    match &app.checks {
        None => lines.push(Line::styled(format!(" {} checking: the driver probes take a few seconds", l.spinner(app.tick)), l.style(Tone::Warn, false))),
        Some(checks) => {
            let width = checks.iter().map(|c| c.what.chars().count()).max().unwrap_or(0);
            let room = (area.width as usize).saturating_sub(width + 5);
            let mut bad = 0;
            let narrow = area.width < 70;
            for k in checks {
                let (mark, tone) = if k.ok { (l.tick(), Tone::Ok) } else if k.optional { (l.warn(), Tone::Warn) } else { bad += 1; (l.cross(), Tone::Bad) };
                let detail_style = l.style(if k.ok { Tone::Plain } else { tone }, false);
                if narrow {
                    // what on one line, its detail under it, wrapped by the widget
                    lines.push(Line::from(vec![Span::styled(format!(" {mark} "), l.style(tone, false)), Span::styled(k.what.clone(), l.style(Tone::Dim, false))]));
                    lines.push(Line::styled(format!("   {}", k.detail), detail_style));
                } else {
                    lines.push(Line::from(vec![
                        Span::styled(format!(" {mark} "), l.style(tone, false)),
                        Span::styled(format!("{:<width$}  ", k.what), l.style(Tone::Dim, false)),
                        Span::styled(k.detail.chars().take(room.max(10)).collect::<String>(), detail_style),
                    ]));
                }
            }
            lines.push(Line::raw(""));
            lines.push(if bad == 0 { Line::styled(" nothing required is missing".to_string(), l.style(Tone::Ok, false)) } else { Line::styled(format!(" {bad} required check{} failed", if bad == 1 { "" } else { "s" }), l.style(Tone::Bad, false)) });
        }
    }
    let [body, foot] = Layout::vertical([Constraint::Min(1), Constraint::Length(1)]).areas(area);
    f.render_widget(Paragraph::new(lines).wrap(ratatui::widgets::Wrap { trim: false }), body);
    f.render_widget(Paragraph::new(Line::styled(" r run again · Esc back".replace('·', if l.unicode { "·" } else { "-" }), l.style(Tone::Dim, false))), foot);
}

fn draw_logs(f: &mut Frame, app: &App) {
    let l = &app.look;
    let area = f.area();
    let files = debug::log_files(&app.paths);
    let name = files[app.log_file % files.len()].file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let [head, body, foot] = Layout::vertical([Constraint::Length(2), Constraint::Min(1), Constraint::Length(1)]).areas(area);
    f.render_widget(
        Paragraph::new(vec![
            Line::from(vec![Span::styled(" Logs".to_string(), l.style(Tone::Accent, true)), Span::styled(format!("  {name}"), l.style(Tone::Dim, false))]),
            Line::styled(l.rule(area.width as usize), l.style(Tone::Dim, false)),
        ]),
        head,
    );
    let h = body.height as usize;
    let end = (app.scroll + 1).min(app.log_lines.len());
    let start = end.saturating_sub(h);
    let mut lines: Vec<Line> = app.log_lines[start..end].iter().map(|t| Line::styled(format!(" {}", t.chars().take((area.width as usize).saturating_sub(2)).collect::<String>()), l.style(Tone::Plain, false))).collect();
    if lines.is_empty() {
        lines.push(Line::styled(" empty".to_string(), l.style(Tone::Dim, false)));
    }
    f.render_widget(Paragraph::new(lines), body);
    let note = app.note.as_ref().map(|n| format!(" {} {}", l.tick(), n.text));
    let keys = if l.unicode { " j/k scroll · Tab next log · c clear · Esc back" } else { " j/k scroll - Tab next log - c clear - Esc back" };
    f.render_widget(Paragraph::new(Line::styled(note.unwrap_or_else(|| keys.to_string()), l.style(Tone::Dim, false))), foot);
}

pub fn draw(f: &mut Frame, app: &App) {
    match app.view {
        View::Doctor => return draw_doctor(f, app),
        View::Logs => return draw_logs(f, app),
        View::Main => {}
    }
    let g = geometry(app, f.area());
    f.render_widget(Paragraph::new(header(app, g.head.width)), g.head);
    if g.status.height > 0 {
        let lines: Vec<Line> = status_lines(app).into_iter().take(g.status.height as usize).collect();
        f.render_widget(Paragraph::new(lines), g.status);
    }
    let (lines, _) = menu_lines(app, g.menu.width, g.menu.height);
    f.render_widget(Paragraph::new(lines), g.menu);
    f.render_widget(Paragraph::new(activity(app, g.activity.width)), g.activity);
    {
        let mut lines = footer(app, g.foot.width);
        let keys = lines.pop().unwrap_or_default();
        // the help may wrap onto a second line; the keys stay on the last
        let [h, k] = Layout::vertical([Constraint::Min(1), Constraint::Length(1)]).areas(g.foot);
        f.render_widget(Paragraph::new(lines).wrap(ratatui::widgets::Wrap { trim: false }), h);
        f.render_widget(Paragraph::new(keys), k);
    }
    if let Some(side) = g.side {
        f.render_widget(Paragraph::new(side_lines(app, side.width, side.height)), side);
    }
}

fn hung_up(fd: i32) -> bool {
    let mut p = libc::pollfd { fd, events: libc::POLLIN, revents: 0 };
    unsafe { libc::poll(&mut p, 1, 0) > 0 && p.revents & (libc::POLLHUP | libc::POLLERR | libc::POLLNVAL) != 0 }
}

pub fn run(paths: Paths, cfg: Config) -> i32 {
    let mut app = App::new(paths, cfg);
    let mut terminal = ratatui::init();
    let _ = execute!(std::io::stdout(), EnableMouseCapture); // taps in Termux arrive as mouse clicks
    // the first frame is drawn before anything is read; the poller fills it in
    let _ = terminal.draw(|f| draw(f, &app));
    app.start_poller();
    let mut released: Option<Instant> = None;
    while !app.quit && !hung_up(0) {
        if released.is_some_and(|t| t.elapsed() >= Duration::from_secs(5)) {
            let _ = execute!(std::io::stdout(), EnableMouseCapture);
            released = None;
        }
        app.refresh();
        if terminal.draw(|f| draw(f, &app)).is_err() {
            break;
        }
        let wait = if app.busy() || app.doctor_rx.is_some() { 80 } else { 200 };
        match event::poll(Duration::from_millis(wait)) {
            Ok(true) if !hung_up(0) => match event::read() {
                Ok(Event::Key(k)) if k.kind == KeyEventKind::Press => {
                    if k.code == KeyCode::Char('c') && k.modifiers.contains(KeyModifiers::CONTROL) {
                        break;
                    }
                    if released.take().is_some() {
                        let _ = execute!(std::io::stdout(), EnableMouseCapture);
                    }
                    app.key(k.code);
                }
                Ok(Event::Mouse(m)) if m.kind == MouseEventKind::Down(MouseButton::Left) => {
                    if let Ok(size) = terminal.size() {
                        if !app.click(Rect::new(0, 0, size.width, size.height), m.column, m.row) {
                            // a tap outside the menu lets the terminal select text for a moment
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
    use ratatui::Terminal;

    fn render(app: &App, w: u16, h: u16) -> String {
        let mut t = Terminal::new(TestBackend::new(w, h)).unwrap();
        t.draw(|f| draw(f, app)).unwrap();
        let buf = t.backend().buffer().clone();
        (0..h).map(|y| (0..w).map(|x| buf[(x, y)].symbol().to_string()).collect::<String>().trim_end().to_string()).collect::<Vec<_>>().join("\n")
    }

    fn app() -> App {
        let paths = Paths { native: false, guest: true, runtime: "/nonexistent".into(), state: "/nonexistent".into() };
        let mut a = App::new(paths, Config::default());
        a.look = Look { color: true, truecolor: true, unicode: true };
        a.known = true;
        a
    }

    fn running(a: &mut App) {
        a.cfg.session = "plasma".into();
        a.status = Status {
            running: true, version: "0.1".into(), uptime_s: 125, width: 1280, height: 2456, scale: 2.1, refresh_hz: 120.0, fps: 120, gpu: "Mali-G1-Ultra MC12".into(), vulkan: "1.4".into(),
            workspace: 1, clients: 2,
            windows: vec![Window { title: "KDE Wayland Compositor WL-0 — Press right control key to grab pointer".into(), focused: true, workspace: 1, width: 640, height: 1386, ..Default::default() }, Window { title: "xterm".into(), x11: true, ..Default::default() }],
        };
        a.session = Some(session::State { pid: 8994, name: "plasma".into() });
        a.log = vec!["kwin_core: udev monitor".into(), "kpipewire_logging: error".into()];
    }

    #[test]
    fn the_first_frame_needs_no_probe() {
        // nothing has been read: the screen says so and every row is there
        let mut a = app();
        a.known = false;
        let s = render(&a, 46, 30);
        assert!(s.contains("checking") && s.contains("Start display") && s.contains("Doctor") && s.contains("Debug logging"), "{s}");
    }

    #[test]
    fn a_phone_sized_screen_is_one_borderless_column() {
        let mut a = app();
        running(&mut a);
        let s = render(&a, 46, 32);
        for want in ["Pave", "display up 2m05s", "1280×2456 @120 Hz", "plasma · pid 8994", "Mali-G1-Ultra MC12 · Vulkan 1.4", "DISPLAY", "Stop display", "DESKTOP", "Stop desktop", "Restart desktop", "SETTINGS", "GPU acceleration", "● on", "HEALTH", "Doctor", "Debug logging", "○ off", "Logs", "Quit"] {
            assert!(s.contains(want), "missing {want:?} in\n{s}");
        }
        assert!(!s.contains('╭') && !s.contains('│'), "no box borders:\n{s}");
        assert!(s.lines().all(|l| l.chars().count() <= 46), "nothing is wider than the screen:\n{s}");
        assert!(!s.contains("kwin_core"), "the log stays out of the main view on a narrow screen:\n{s}");
    }

    #[test]
    fn a_wide_screen_adds_windows_and_the_log() {
        let mut a = app();
        running(&mut a);
        let s = render(&a, 110, 30);
        for want in ["WINDOWS", "xterm", "X11", "SESSION LOG", "kwin_core: udev monitor"] {
            assert!(s.contains(want), "missing {want:?} in\n{s}");
        }
    }

    #[test]
    fn the_footer_describes_the_selected_row() {
        let mut a = app();
        running(&mut a);
        a.key(KeyCode::Down);
        a.key(KeyCode::Down);
        assert_eq!(ROWS[a.selected].act, Act::Restart);
        let s = render(&a, 80, 30);
        assert!(s.contains("Stops the desktop and starts it again"), "{s}");
        a.selected = 0;
        let s = render(&a, 80, 30);
        assert!(s.contains("Closes the desktop first"), "{s}");
        assert!(s.contains("j/k move") && s.contains("q quit"));
    }

    #[test]
    fn without_colour_nothing_is_coloured_but_the_selection_still_shows() {
        let mut a = app();
        a.look = Look { color: false, truecolor: false, unicode: false };
        running(&mut a);
        let mut t = Terminal::new(TestBackend::new(46, 30)).unwrap();
        t.draw(|f| draw(f, &a)).unwrap();
        let buf = t.backend().buffer().clone();
        assert!(buf.content().iter().all(|c| c.fg == ratatui::style::Color::Reset && c.bg == ratatui::style::Color::Reset));
        let s = render(&a, 46, 30);
        assert!(s.contains("> Stop display") && s.contains("* on") && !s.contains('●') && !s.contains('▸'), "ASCII outside UTF-8:\n{s}");
    }

    #[test]
    fn a_stopped_display_says_how_to_start_it_and_does_not_start_anything() {
        let mut a = app();
        a.cfg.session = "plasma".into();
        let s = render(&a, 46, 30);
        assert!(s.contains("display off") && s.contains("Start display") && s.contains("not running"), "{s}");
        // Start desktop without a display: a message, no task
        a.selected = 1;
        a.key(KeyCode::Enter);
        assert!(!a.busy(), "no action was started");
        assert!(a.note.as_ref().is_some_and(|n| n.text.contains("display is off")), "{:?}", a.note.as_ref().map(|n| &n.text));
        // opening the menu, toggling settings, and the doctor never open the app: only the Display row does, and that is a task
        a.selected = 4;
        a.key(KeyCode::Enter);
        assert!(!a.cfg.gpu && !a.busy());
    }

    #[test]
    fn a_task_shows_a_spinner_a_step_and_the_time() {
        let mut a = app();
        running(&mut a);
        let (tx, rx) = channel();
        a.task = Some(Task { label: "stopping plasma".into(), step: "closing apps · 3 left".into(), started: Instant::now(), rx });
        let s = render(&a, 80, 30);
        assert!(s.contains("stopping plasma") && s.contains("closing apps · 3 left") && s.contains(" s"), "{s}");
        // busy: the same action again is refused, not queued
        a.key(KeyCode::Char('s'));
        assert!(a.note.as_ref().is_some_and(|n| n.text.starts_with("busy")));
        tx.send(Msg::Done(Ok("plasma stopped in 0.7 s".into()))).unwrap();
        a.refresh();
        assert!(a.task.is_none());
        assert!(render(&a, 80, 30).contains("plasma stopped in 0.7 s"));
    }

    #[test]
    fn arrows_letters_and_enter_move_and_run() {
        let mut a = app();
        a.key(KeyCode::Up);
        assert_eq!(a.selected, ROWS.len() - 1, "wraps around");
        a.key(KeyCode::Enter);
        assert!(a.quit, "Enter runs the highlighted row");
        let mut a = app();
        a.key(KeyCode::Char('q'));
        assert!(a.quit);
        let mut a = app();
        a.key(KeyCode::Char('b'));
        assert_eq!(ROWS[a.selected].act, Act::Debug, "a letter jumps to its row");
    }

    #[test]
    fn a_tap_on_a_row_runs_it_and_the_selected_row_stays_in_view_on_a_short_screen() {
        let mut a = app();
        a.selected = ROWS.len() - 1;
        let s = render(&a, 46, 12);
        assert!(s.contains("Quit"), "{s}");
        let g = geometry(&a, Rect::new(0, 0, 46, 30));
        let (_, map) = menu_lines(&a, g.menu.width, g.menu.height);
        let line = map.iter().position(|m| *m == Some(4)).unwrap() as u16;
        assert!(a.click(Rect::new(0, 0, 46, 30), 3, g.menu.y + line));
        assert!(!a.cfg.gpu, "the tap on 'GPU acceleration' toggled it");
        assert!(!a.click(Rect::new(0, 0, 46, 30), 3, 0), "the header is no row");
    }

    #[test]
    fn the_doctor_view_shows_rows_and_waits_for_the_probes() {
        let mut a = app();
        a.view = View::Doctor;
        assert!(render(&a, 60, 20).contains("checking"));
        a.checks = Some(vec![
            Check { ok: true, optional: false, what: "/dev/mali0".into(), detail: "opens".into() },
            Check { ok: false, optional: true, what: "driver package".into(), detail: "not installed".into() },
            Check { ok: false, optional: false, what: "Pave sockets".into(), detail: "not reachable".into() },
        ]);
        let s = render(&a, 60, 20);
        assert!(s.contains("✓ /dev/mali0") && s.contains("! driver package") && s.contains("✗ Pave sockets") && s.contains("1 required check failed") && s.contains("Esc back"), "{s}");
        a.key(KeyCode::Esc);
        assert_eq!(a.view, View::Main);
    }

    #[test]
    fn the_log_view_scrolls_and_the_main_view_never_shows_raw_log_lines_when_narrow() {
        let mut a = app();
        a.log_lines = (0..50).map(|i| format!("line {i}")).collect();
        a.scroll = 49;
        a.view = View::Logs;
        let s = render(&a, 50, 12);
        assert!(s.contains("line 49") && s.contains("session.log") && s.contains("c clear"), "{s}");
        a.key(KeyCode::Char('g'));
        assert!(render(&a, 50, 12).contains("line 0"));
    }

    #[test]
    fn show_frames() {
        if std::env::var("PAVE_SHOW").is_err() {
            return;
        }
        let mut a = app();
        running(&mut a);
        a.note = Some(Note { text: "plasma stopped in 0.7 s".into(), tone: Tone::Ok, at: Instant::now() });
        a.selected = 3;
        println!("{}\n", render(&a, 46, 34));
        println!("{}\n", render(&a, 110, 30));
    }
}
