//! Debug mode: `PAVE_DEBUG=1` in the environment, or the switch in the text UI (a file in the state directory, so every `pave` of this
//! user sees it, also the ones the Pave app starts). It adds logs, it changes nothing else: `stop.log` (when each process of a stopped
//! session ended), `watch.log` (what the window watcher sent).

use crate::paths::Paths;
use std::fs;

pub fn on(paths: &Paths) -> bool {
    std::env::var("PAVE_DEBUG").is_ok_and(|v| !v.is_empty() && v != "0") || paths.state.join("debug").exists()
}

pub fn set(paths: &Paths, on: bool) -> std::io::Result<()> {
    let f = paths.state.join("debug");
    if on {
        fs::create_dir_all(&paths.state)?;
        fs::write(f, "")
    } else {
        match fs::remove_file(f) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        }
    }
}

/// Replaces the log `name` in the state directory.
pub fn write(paths: &Paths, name: &str, lines: &[String]) {
    let _ = fs::create_dir_all(&paths.state);
    let _ = fs::write(paths.state.join(name), lines.join("\n") + "\n");
}

/// The logs the UI shows and clears, the session's first.
pub fn log_files(paths: &Paths) -> Vec<std::path::PathBuf> {
    ["session.log", "stop.log", "watch.log"].iter().map(|n| paths.state.join(n)).collect()
}

/// Empties the logs (the session's own log stays a file, a running session keeps writing to it).
pub fn clear_logs(paths: &Paths) -> usize {
    log_files(paths).iter().filter(|f| f.exists() && fs::write(f, "").is_ok()).count()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn paths(dir: &std::path::Path) -> Paths {
        Paths { native: false, guest: false, runtime: "/x".into(), state: dir.to_path_buf() }
    }

    #[test]
    fn the_switch_is_a_file_and_logs_can_be_cleared() {
        let d = std::env::temp_dir().join(format!("pave-debug-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        let p = paths(&d);
        assert!(!on(&p) || std::env::var("PAVE_DEBUG").is_ok());
        set(&p, true).unwrap();
        assert!(on(&p));
        set(&p, false).unwrap();
        set(&p, false).unwrap();
        write(&p, "stop.log", &["a".into(), "b".into()]);
        write(&p, "session.log", &["x".into()]);
        assert_eq!(clear_logs(&p), 2);
        assert_eq!(fs::read_to_string(d.join("stop.log")).unwrap(), "");
        let _ = fs::remove_dir_all(&d);
    }
}
