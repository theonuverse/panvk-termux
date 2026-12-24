//! Stopping a session: its process group, in waves.
//!
//! Measured on the phone (docs/LESSONS.md, "Stopping a Plasma session"): SIGTERM to a whole Plasma group at once left `kwin_wayland`,
//! `plasma-keyboard` and `plasmashell` running for more than 10 s, although each of them exits within 0.6 s when it is told alone while the
//! rest of the session is up, and the rest then exits in 0.2 s. So the first wave asks everything except the compositor, its wrapper and
//! the session bus to end (the clients), the second wave asks the rest, and only what is still there after a short cap is killed.
//!
//! Waiting looks at the processes we know (`kill(pid, 0)`: one cheap call each) and rescans `/proc` only now and then, because `/proc` is
//! slow to walk under proot.
//!
//! Measured next (docs/LESSONS.md): with only two waves `plasmashell` and `plasma-keyboard` still hung, because the services they talk to
//! (`kded6`, `ksmserver`, `kactivitymanagerd`, the portals) died at the same moment. Asked first, with everything else still up, the two
//! exit in 0.5 s. So there are three: the shell, then the other clients, then the compositor, its wrapper and the bus.

use std::time::{Duration, Instant};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Proc {
    pub pid: i32,
    pub comm: String,
}

#[derive(Clone, Debug)]
pub struct Opts {
    /// SIGKILL the whole group at once
    pub force: bool,
    /// how long the shell gets to end (it is asked first)
    pub shell: Duration,
    /// how long the clients get to end
    pub wave1: Duration,
    /// how long the rest gets, before SIGKILL
    pub wave2: Duration,
    /// how long to wait for the dead after SIGKILL
    pub after_kill: Duration,
    pub poll: Duration,
}

impl Default for Opts {
    fn default() -> Opts {
        Opts { force: false, shell: Duration::from_millis(1000), wave1: Duration::from_millis(1000), wave2: Duration::from_millis(1500), after_kill: Duration::from_millis(1000), poll: Duration::from_millis(25) }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    /// the desktop shell and its helpers
    Shell,
    /// wave 1: the clients
    Apps,
    /// wave 2: the compositor, its wrapper, the bus, everything left
    Session,
    /// SIGKILL
    Kill,
}

pub struct Progress {
    pub phase: Phase,
    /// processes of this phase still alive
    pub left: usize,
    /// since the stop began
    pub elapsed: Duration,
}

#[derive(Debug, Default)]
pub struct Report {
    pub total: Duration,
    /// processes in the group when the stop began
    pub procs: usize,
    /// how long the shell took; none when it had nothing to do
    pub shell: Option<Duration>,
    /// how long wave 1 took; none when it had nothing to do
    pub apps: Option<Duration>,
    pub session: Duration,
    /// the processes that had to be killed (they did not end after SIGTERM); empty for a forced stop
    pub killed: Vec<String>,
    /// every process was killed at once, as asked
    pub forced: bool,
    /// when each process ended, from the start of the stop
    pub exits: Vec<(String, i32, Duration)>,
}

/// pid, comm, state and process group from the text of `/proc/<pid>/stat` (the name may hold spaces and parentheses).
pub fn parse_stat(s: &str) -> Option<(i32, String, char, i32)> {
    let open = s.find('(')?;
    let close = s.rfind(')')?;
    let pid = s[..open].trim().parse().ok()?;
    let rest: Vec<&str> = s.get(close + 1..)?.split_whitespace().collect();
    Some((pid, s[open + 1..close].to_string(), rest.first()?.chars().next()?, rest.get(2)?.parse().ok()?))
}

fn state_of(pid: i32) -> Option<char> {
    let t = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    parse_stat(&t).map(|p| p.2)
}

/// Whether the process still runs (a zombie has ended).
fn live(pid: i32) -> bool {
    (unsafe { libc::kill(pid, 0) }) == 0 && state_of(pid).is_some_and(|s| s != 'Z' && s != 'X')
}

/// The live processes of a process group, from a scan of `/proc`.
pub fn members(group: i32) -> Vec<Proc> {
    let Ok(dir) = std::fs::read_dir("/proc") else { return vec![] };
    let mut v = vec![];
    for e in dir.flatten() {
        let Some(pid) = e.file_name().to_str().and_then(|n| n.parse::<i32>().ok()) else { continue };
        let Ok(t) = std::fs::read_to_string(format!("/proc/{pid}/stat")) else { continue };
        if let Some((pid, comm, state, pgrp)) = parse_stat(&t) {
            if pgrp == group && state != 'Z' && state != 'X' {
                v.push(Proc { pid, comm });
            }
        }
    }
    v
}

/// `comm` is cut at 15 characters by the kernel, so the names in `last` are cut alike.
fn is_last(comm: &str, last: &[&str]) -> bool {
    last.iter().any(|n| n.chars().take(15).collect::<String>() == comm)
}

/// The clients of wave 1: everything that is neither in `first` nor in `last`.
pub fn wave1_targets(known: &[Proc], first: &[&str], last: &[&str]) -> Vec<Proc> {
    known.iter().filter(|p| !is_last(&p.comm, last) && !is_last(&p.comm, first)).cloned().collect()
}

/// The processes asked before all others.
pub fn shell_targets(known: &[Proc], first: &[&str]) -> Vec<Proc> {
    known.iter().filter(|p| is_last(&p.comm, first)).cloned().collect()
}

struct Tracker {
    t0: Instant,
    group: i32,
    known: Vec<Proc>,
    exits: Vec<(String, i32, Duration)>,
    scanned: Instant,
}

impl Tracker {
    /// Notes who has ended; every 200 ms also who has joined (KWin's wrapper starts a new KWin after a crash).
    fn reap(&mut self) {
        let now = Instant::now();
        if now.duration_since(self.scanned) >= Duration::from_millis(200) {
            for p in members(self.group) {
                if !self.known.iter().any(|k| k.pid == p.pid) {
                    self.known.push(p);
                }
            }
            self.scanned = now;
        }
        let t0 = self.t0;
        let (alive, dead): (Vec<Proc>, Vec<Proc>) = std::mem::take(&mut self.known).into_iter().partition(|p| live(p.pid));
        self.known = alive;
        self.exits.extend(dead.into_iter().map(|p| (p.comm, p.pid, now.duration_since(t0))));
    }

    fn count(&self, of: Option<&[Proc]>) -> usize {
        match of {
            Some(set) => self.known.iter().filter(|k| set.iter().any(|s| s.pid == k.pid)).count(),
            None => self.known.len(),
        }
    }
}

fn signal_group(group: i32, sig: i32) {
    unsafe { libc::kill(-group, sig) };
}

/// Stops the process group `group`; `first` names the processes that are asked before all others, `last` those that must outlast the clients. `tick` is called every poll.
pub fn stop_group(group: i32, first: &[&str], last: &[&str], o: &Opts, tick: &mut dyn FnMut(&Progress)) -> Report {
    let t0 = Instant::now();
    let known = members(group);
    let mut r = Report { procs: known.len(), ..Default::default() };
    let mut t = Tracker { t0, group, known, exits: vec![], scanned: Instant::now() };
    let mut killed_set: Vec<Proc> = vec![];

    if o.force {
        killed_set = t.known.clone();
        signal_group(group, libc::SIGKILL);
        wait_until(&mut t, o.after_kill, o.poll, None, |left| tick(&Progress { phase: Phase::Kill, left, elapsed: t0.elapsed() }));
    } else {
        let shell = shell_targets(&t.known, first);
        if !shell.is_empty() {
            let w = Instant::now();
            for p in &shell {
                unsafe { libc::kill(p.pid, libc::SIGTERM) };
            }
            wait_until(&mut t, o.shell, o.poll, Some(&shell), |left| tick(&Progress { phase: Phase::Shell, left, elapsed: t0.elapsed() }));
            r.shell = Some(w.elapsed());
        }
        let targets = if last.is_empty() { vec![] } else { wave1_targets(&t.known, first, last) };
        if !targets.is_empty() {
            let w = Instant::now();
            for p in &targets {
                unsafe { libc::kill(p.pid, libc::SIGTERM) };
            }
            wait_until(&mut t, o.wave1, o.poll, Some(&targets), |left| tick(&Progress { phase: Phase::Apps, left, elapsed: t0.elapsed() }));
            r.apps = Some(w.elapsed());
        }
        let w = Instant::now();
        signal_group(group, libc::SIGTERM);
        wait_until(&mut t, o.wave2, o.poll, None, |left| tick(&Progress { phase: Phase::Session, left, elapsed: t0.elapsed() }));
        r.session = w.elapsed();
        if t.count(None) > 0 {
            killed_set = t.known.clone();
            signal_group(group, libc::SIGKILL);
            wait_until(&mut t, o.after_kill, o.poll, None, |left| tick(&Progress { phase: Phase::Kill, left, elapsed: t0.elapsed() }));
        }
    }
    r.forced = o.force;
    r.killed = if o.force { vec![] } else { killed_set.iter().map(|p| p.comm.clone()).collect() };
    r.exits = t.exits;
    r.total = t0.elapsed();
    r
}

/// Polls until the set (or everything known) has ended, or `cap` has passed. `report` gets the number left on every poll.
fn wait_until(t: &mut Tracker, cap: Duration, poll: Duration, set: Option<&[Proc]>, mut report: impl FnMut(usize)) {
    let start = Instant::now();
    loop {
        t.reap();
        let left = t.count(set);
        report(left);
        if left == 0 || start.elapsed() >= cap {
            return;
        }
        std::thread::sleep(poll);
    }
}

/// The lines `stop.log` gets under `PAVE_DEBUG`: when each process ended, and which had to be killed.
pub fn debug_lines(r: &Report) -> Vec<String> {
    let mut v = vec![format!("stop: {} processes, {:.0} ms in all", r.procs, r.total.as_secs_f64() * 1000.0)];
    if let Some(a) = r.shell {
        v.push(format!("wave 0 (the shell): {:.0} ms", a.as_secs_f64() * 1000.0));
    }
    if let Some(a) = r.apps {
        v.push(format!("wave 1 (clients): {:.0} ms", a.as_secs_f64() * 1000.0));
    }
    if !r.forced {
        v.push(format!("wave 2 (the rest): {:.0} ms", r.session.as_secs_f64() * 1000.0));
    }
    for (comm, pid, at) in &r.exits {
        v.push(format!("+{:>5.0} ms  {comm} ({pid}) ended", at.as_secs_f64() * 1000.0));
    }
    if r.forced {
        v.push(format!("forced: SIGKILL to all {} at once", r.procs));
    } else if r.killed.is_empty() {
        v.push("no SIGKILL was needed".into());
    } else {
        v.push(format!("SIGKILL after the cap: {}", r.killed.join(", ")));
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::process::CommandExt;
    use std::process::{Child, Command};

    /// A process group: `sh -c <script>` as its leader, in a session of its own.
    fn group(script: &str) -> Child {
        let mut c = Command::new("sh");
        c.arg("-c").arg(script);
        unsafe {
            c.pre_exec(|| {
                libc::setsid();
                Ok(())
            });
        }
        let child = c.spawn().unwrap();
        // let the shell start its children: until its exec, a new one is still called "sh"
        let sleeps = script.matches("sleep").count();
        let started = |g| members(g).iter().filter(|p| p.comm == "sleep").count();
        let t0 = Instant::now();
        while started(child.id() as i32) < sleeps && t0.elapsed() < Duration::from_secs(3) {
            std::thread::sleep(Duration::from_millis(10));
        }
        child
    }

    #[test]
    fn stat_lines_with_odd_names_parse() {
        let (pid, comm, state, pgrp) = parse_stat("4242 (Web Content (x)) S 1 4200 4200 0 -1 4194560").unwrap();
        assert_eq!((pid, comm.as_str(), state, pgrp), (4242, "Web Content (x)", 'S', 4200));
        assert!(parse_stat("garbage").is_none());
    }

    #[test]
    fn the_clients_go_first_and_names_are_cut_like_the_kernel_does() {
        let known: Vec<Proc> = ["kwin_wayland", "kwin_wayland_wr", "plasmashell", "dbus-daemon", "plasma-keyboard", "kded6"].iter().enumerate().map(|(i, n)| Proc { pid: i as i32 + 10, comm: n.to_string() }).collect();
        let last = ["kwin_wayland", "kwin_wayland_wrapper", "dbus-daemon"];
        let t: Vec<String> = wave1_targets(&known, &["plasmashell"], &last).into_iter().map(|p| p.comm).collect();
        assert_eq!(t, ["plasma-keyboard", "kded6"], "the wrapper's name is cut at 15 characters, the shell is asked before");
        assert_eq!(shell_targets(&known, &["plasmashell"]).len(), 1);
    }

    #[test]
    fn a_group_that_obeys_ends_without_sigkill() {
        let mut child = group("sleep 30 & sleep 30 & wait");
        let g = child.id() as i32;
        let r = stop_group(g, &[], &[], &Opts::default(), &mut |_| {});
        let _ = child.wait();
        assert!(r.procs >= 3 && r.killed.is_empty(), "{r:?}");
        assert!(r.total < Duration::from_secs(1), "{:?}", r.total);
        assert!(members(g).is_empty());
        assert!(r.exits.len() >= 3);
    }

    #[test]
    fn what_ignores_sigterm_is_killed_after_the_cap() {
        let mut child = group("trap '' TERM; sleep 30 & wait");
        let g = child.id() as i32;
        let o = Opts { wave2: Duration::from_millis(300), ..Opts::default() };
        let r = stop_group(g, &[], &[], &o, &mut |_| {});
        let _ = child.wait();
        assert!(!r.killed.is_empty(), "{r:?}");
        assert!(r.total >= Duration::from_millis(300) && r.total < Duration::from_secs(2), "{:?}", r.total);
        assert!(members(g).is_empty());
    }

    #[test]
    fn force_kills_at_once() {
        // forced: nothing is reported as "did not end"
        let mut child = group("trap '' TERM; sleep 30 & wait");
        let g = child.id() as i32;
        let r = stop_group(g, &[], &[], &Opts { force: true, ..Opts::default() }, &mut |_| {});
        let _ = child.wait();
        assert!(r.total < Duration::from_millis(500), "{:?}", r.total);
        assert!(r.forced && r.killed.is_empty());
        assert!(members(g).is_empty());
    }

    #[test]
    fn the_last_ones_are_asked_in_the_second_wave() {
        // the leader (sh) is named in `last`; the sleeps are the clients
        let mut child = group("sleep 30 & sleep 30 & wait");
        let g = child.id() as i32;
        let mut phases = vec![];
        let r = stop_group(g, &[], &["sh"], &Opts::default(), &mut |p| {
            if phases.last() != Some(&p.phase) {
                phases.push(p.phase);
            }
        });
        let _ = child.wait();
        assert_eq!(phases.first(), Some(&Phase::Apps));
        assert!(phases.contains(&Phase::Session));
        assert!(r.apps.is_some() && r.killed.is_empty(), "{r:?}");
        assert!(members(g).is_empty());
    }

    #[test]
    fn an_empty_group_is_nothing_to_do() {
        let r = stop_group(2_000_000_000, &[], &[], &Opts::default(), &mut |_| {});
        assert_eq!(r.procs, 0);
        assert!(r.total < Duration::from_millis(200));
    }
}
