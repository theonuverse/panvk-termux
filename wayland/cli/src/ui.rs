//! How `pave` looks: one palette and one set of glyphs for the text UI and for every command that prints.
//!
//! Colour is only used when the output is a terminal, `NO_COLOR` is unset (or empty) and `TERM` is not `dumb`; it is 24-bit when `COLORTERM`
//! says so and 256-colour otherwise. The glyphs (`●` `○` `✓` `✗` `▸` `─`) fall back to ASCII unless the locale is UTF-8. The font is the terminal's:
//! `pave` only chooses colours and symbols.

use crate::config::Config;
use crate::ctl::Status;
use crate::doctor::Check;
use crate::paths::Paths;
use crate::session;
use ratatui::style::{Color, Modifier, Style};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tone {
    /// healthy, running, done
    Ok,
    /// changing, or worth a look
    Warn,
    /// failed
    Bad,
    /// selection and headings
    Accent,
    /// labels and everything of second rank
    Dim,
    Plain,
}

#[derive(Clone, Copy, Debug)]
pub struct Look {
    pub color: bool,
    pub truecolor: bool,
    pub unicode: bool,
}

impl Look {
    /// The look for a stream; `tty` says whether it is a terminal.
    pub fn detect(tty: bool) -> Look {
        Look::from_env(tty, |k| std::env::var(k).ok())
    }

    pub fn from_env(tty: bool, get: impl Fn(&str) -> Option<String>) -> Look {
        let set = |k: &str| get(k).filter(|v| !v.is_empty());
        let color = tty && set("NO_COLOR").is_none() && set("TERM").as_deref() != Some("dumb");
        let truecolor = set("COLORTERM").is_some_and(|v| v.contains("truecolor") || v.contains("24bit"));
        // the first locale variable that is set decides, as in setlocale
        let locale = ["LC_ALL", "LC_CTYPE", "LANG"].iter().find_map(|k| set(k)).unwrap_or_default().to_ascii_lowercase();
        Look { color, truecolor, unicode: locale.contains("utf-8") || locale.contains("utf8") }
    }

    pub fn stdout() -> Look {
        Look::detect(is_tty(1))
    }

    pub fn dot(&self, on: bool) -> &'static str {
        match (self.unicode, on) {
            (true, true) => "●",
            (true, false) => "○",
            (false, true) => "*",
            (false, false) => "o",
        }
    }
    pub fn tick(&self) -> &'static str {
        if self.unicode { "✓" } else { "+" }
    }
    pub fn cross(&self) -> &'static str {
        if self.unicode { "✗" } else { "x" }
    }
    pub fn warn(&self) -> &'static str {
        "!"
    }
    pub fn arrow(&self) -> &'static str {
        if self.unicode { "▸" } else { ">" }
    }
    pub fn rule(&self, width: usize) -> String {
        (if self.unicode { "─" } else { "-" }).repeat(width)
    }
    pub fn middot(&self) -> &'static str {
        if self.unicode { "·" } else { "-" }
    }
    pub fn times(&self) -> &'static str {
        if self.unicode { "×" } else { "x" }
    }
    pub fn spinner(&self, tick: usize) -> &'static str {
        const U: [&str; 10] = ["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"];
        const A: [&str; 4] = ["|", "/", "-", "\\"];
        if self.unicode { U[tick % U.len()] } else { A[tick % A.len()] }
    }

    fn rgb(tone: Tone) -> Option<(u8, u8, u8, u8)> {
        // (r, g, b, 256-colour index): slate, sage, amber, muted red, calm cyan
        Some(match tone {
            Tone::Dim => (124, 135, 152, 244),
            Tone::Ok => (143, 191, 159, 108),
            Tone::Warn => (224, 176, 96, 179),
            Tone::Bad => (209, 112, 112, 167),
            Tone::Accent => (108, 182, 217, 74),
            Tone::Plain => return None,
        })
    }

    pub fn color(&self, tone: Tone) -> Option<Color> {
        if !self.color {
            return None;
        }
        Self::rgb(tone).map(|(r, g, b, i)| if self.truecolor { Color::Rgb(r, g, b) } else { Color::Indexed(i) })
    }

    /// A ratatui style: the tone's colour, plus `bold`. Without colour only the attribute remains.
    pub fn style(&self, tone: Tone, bold: bool) -> Style {
        let mut s = Style::default();
        if let Some(c) = self.color(tone) {
            s = s.fg(c);
        }
        if bold {
            s = s.add_modifier(Modifier::BOLD);
        }
        s
    }

    /// Text in a tone, as an escape sequence string for a plain stream.
    pub fn paint(&self, tone: Tone, text: &str) -> String {
        match (self.color, Self::rgb(tone)) {
            (true, Some((r, g, b, i))) => {
                if self.truecolor { format!("\x1b[38;2;{r};{g};{b}m{text}\x1b[0m") } else { format!("\x1b[38;5;{i}m{text}\x1b[0m") }
            }
            _ => text.to_string(),
        }
    }

    pub fn bold(&self, text: &str) -> String {
        if self.color { format!("\x1b[1m{text}\x1b[0m") } else { text.to_string() }
    }
}

pub fn is_tty(fd: i32) -> bool {
    unsafe { libc::isatty(fd) == 1 }
}

/// `1m05s`, `45s`, `2h03m`.
pub fn uptime(s: u64) -> String {
    if s >= 3600 {
        format!("{}h{:02}m", s / 3600, s % 3600 / 60)
    } else if s >= 60 {
        format!("{}m{:02}s", s / 60, s % 60)
    } else {
        format!("{s}s")
    }
}

/// `0.4 s`
pub fn secs(d: std::time::Duration) -> String {
    format!("{:.1} s", d.as_secs_f64())
}

/// One line: a dot in a tone, a dim label, a value.
fn state_line(l: &Look, on: bool, tone: Tone, label: &str, value: &str) -> String {
    format!(" {} {}{}\n", l.paint(tone, l.dot(on)), l.paint(Tone::Dim, &format!("{label:<8} ")), value)
}

fn plain_line(l: &Look, label: &str, value: &str) -> String {
    format!("   {}{}\n", l.paint(Tone::Dim, &format!("{label:<8} ")), value)
}

/// What is running: the same text for `pave status` and for bare `pave` without a terminal.
pub fn overview(l: &Look, paths: &Paths, cfg: &Config, st: &Status, session: Option<&session::State>) -> String {
    let mut o = format!(" {} {}\n", l.bold("Pave"), l.paint(Tone::Dim, env!("CARGO_PKG_VERSION")));
    if st.running {
        let mode = format!("{}{}{} @{:.0} Hz {} up {}", st.width, l.times(), st.height, st.refresh_hz, l.middot(), uptime(st.uptime_s));
        o.push_str(&state_line(l, true, Tone::Ok, "Display", &format!("running {} {mode}", l.middot())));
    } else {
        o.push_str(&state_line(l, false, Tone::Dim, "Display", "not running"));
    }
    match session {
        Some(s) => o.push_str(&state_line(l, true, Tone::Ok, "Desktop", &format!("{} {} pid {}", s.name, l.middot(), s.pid))),
        None => o.push_str(&state_line(l, false, Tone::Dim, "Desktop", &format!("{} stopped", cfg.session))),
    }
    if st.running {
        let gpu = if st.gpu.is_empty() { "-".to_string() } else if st.vulkan.is_empty() { st.gpu.clone() } else { format!("{} {} Vulkan {}", st.gpu, l.middot(), st.vulkan) };
        o.push_str(&plain_line(l, "GPU", &gpu));
        o.push_str(&plain_line(l, "Windows", &st.windows.len().to_string()));
        for w in &st.windows {
            let title: String = if w.title.is_empty() { "(untitled)".into() } else { w.title.chars().take(40).collect() };
            o.push_str(&format!("   {}{} {}\n", " ".repeat(9), l.paint(if w.focused { Tone::Accent } else { Tone::Dim }, l.arrow()), title));
        }
    } else if paths.starts_app() {
        o.push_str(&format!("   {}\n", l.paint(Tone::Dim, "start the display with `pave start --no-session`")));
    }
    o
}

/// `pave doctor`: one row per check; returns the text and whether nothing required is missing.
pub fn doctor_report(l: &Look, checks: &[Check]) -> (String, bool) {
    let mut o = String::new();
    let mut all = true;
    let width = checks.iter().map(|c| c.what.chars().count()).max().unwrap_or(0);
    for k in checks {
        let (mark, tone) = if k.ok { (l.tick(), Tone::Ok) } else if k.optional { (l.warn(), Tone::Warn) } else { (l.cross(), Tone::Bad) };
        all &= k.ok || k.optional;
        o.push_str(&format!(" {} {}  {}\n", l.paint(tone, mark), l.paint(Tone::Dim, &format!("{:<width$}", k.what)), k.detail));
    }
    (o, all)
}

/// `pave sessions`
pub fn sessions_report(l: &Look) -> String {
    let mut o = String::new();
    for d in session::offered() {
        let ok = session::available(d);
        let hint = if ok { String::new() } else { format!("  {}", l.paint(Tone::Dim, &format!("(install: {})", d.install_hint))) };
        o.push_str(&format!(" {} {:<8} {}{}\n", l.paint(if ok { Tone::Ok } else { Tone::Dim }, l.dot(ok)), d.name, d.title, hint));
    }
    o
}

/// `pave config` without arguments.
pub fn config_report(l: &Look, cfg: &Config) -> String {
    let mut o = format!(" {}\n", l.paint(Tone::Dim, &Config::path().display().to_string()));
    for k in crate::config::KEYS {
        o.push_str(&format!("   {}{}\n", l.paint(Tone::Dim, &format!("{k:<10} ")), cfg.get(k).unwrap_or_default()));
    }
    o
}

/// Why the display did not come up, in words.
pub fn display_hint(paths: &Paths) -> String {
    if paths.starts_app() {
        "the Pave app did not start: Android starts it only while Termux or Pave is in front. Open Termux and try again".into()
    } else {
        "no display here: open the Pave app".into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn env<'a>(pairs: &'a [(&'a str, &'a str)]) -> impl Fn(&str) -> Option<String> + 'a {
        move |k| pairs.iter().find(|(n, _)| *n == k).map(|(_, v)| v.to_string())
    }

    #[test]
    fn colour_needs_a_terminal_and_respects_no_color_and_dumb() {
        assert!(Look::from_env(true, env(&[("TERM", "xterm-256color")])).color);
        assert!(!Look::from_env(false, env(&[("TERM", "xterm")])).color, "no terminal, no colour");
        assert!(!Look::from_env(true, env(&[("NO_COLOR", "1")])).color);
        assert!(Look::from_env(true, env(&[("NO_COLOR", "")])).color, "an empty NO_COLOR does not count");
        assert!(!Look::from_env(true, env(&[("TERM", "dumb")])).color);
    }

    #[test]
    fn truecolor_when_the_terminal_says_so() {
        let l = Look::from_env(true, env(&[("COLORTERM", "truecolor")]));
        assert_eq!(l.color(Tone::Ok), Some(Color::Rgb(143, 191, 159)));
        let l = Look::from_env(true, env(&[]));
        assert_eq!(l.color(Tone::Ok), Some(Color::Indexed(108)));
        assert!(l.paint(Tone::Ok, "x").starts_with("\x1b[38;5;108m"));
    }

    #[test]
    fn glyphs_fall_back_to_ascii_outside_utf8() {
        let u = Look::from_env(false, env(&[("LANG", "en_US.UTF-8")]));
        assert_eq!((u.dot(true), u.dot(false), u.tick(), u.cross(), u.arrow()), ("●", "○", "✓", "✗", "▸"));
        let a = Look::from_env(false, env(&[("LANG", "C")]));
        assert_eq!((a.dot(true), a.dot(false), a.tick(), a.cross(), a.arrow(), a.rule(3).as_str()), ("*", "o", "+", "x", ">", "---"));
        // LC_ALL wins over LANG
        assert!(!Look::from_env(false, env(&[("LC_ALL", "C"), ("LANG", "en_US.UTF-8")])).unicode);
        assert!(Look::from_env(false, env(&[("LC_ALL", "C.utf8")])).unicode);
    }

    #[test]
    fn without_colour_nothing_is_painted() {
        let l = Look { color: false, truecolor: false, unicode: false };
        assert_eq!(l.paint(Tone::Bad, "text"), "text");
        assert_eq!(l.bold("text"), "text");
        assert_eq!(l.style(Tone::Ok, false), Style::default());
    }

    #[test]
    fn times_read_the_way_people_say_them() {
        assert_eq!(uptime(5), "5s");
        assert_eq!(uptime(125), "2m05s");
        assert_eq!(uptime(7380), "2h03m");
        assert_eq!(secs(std::time::Duration::from_millis(1234)), "1.2 s");
    }

    #[test]
    fn the_overview_tells_display_and_desktop_apart() {
        let l = Look { color: false, truecolor: false, unicode: true };
        let paths = Paths { native: false, guest: true, runtime: "/x".into(), state: "/s".into() };
        let cfg = Config::default();
        let out = overview(&l, &paths, &cfg, &Status::default(), None);
        assert!(out.contains("○ Display") && out.contains("not running") && out.contains("pave start --no-session"), "{out}");
        let st = Status { running: true, width: 1280, height: 2456, refresh_hz: 120.0, uptime_s: 125, gpu: "Mali".into(), vulkan: "1.4".into(), ..Default::default() };
        let s = session::State { pid: 7, name: "plasma".into() };
        let out = overview(&l, &paths, &cfg, &st, Some(&s));
        assert!(out.contains("● Display") && out.contains("1280×2456 @120 Hz") && out.contains("up 2m05s") && out.contains("● Desktop") && out.contains("plasma · pid 7"), "{out}");
        assert!(!out.contains('\x1b'), "no escape codes without colour");
    }
}
