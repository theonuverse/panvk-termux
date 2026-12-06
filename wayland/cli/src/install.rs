//! `pave install <what>`: packages that Termux does not carry and that a release of this project ships.
//! Plasma needs KWin with its Wayland session (Termux only has the X11 one), plus libinput and libudev for it.
use std::path::Path;
use std::process::Command;

const DEFAULT_URL: &str = "https://github.com/theonuverse/panvk-termux/releases/latest/download";

pub struct Bundle {
    pub name: &'static str,
    /// files of the release, in install order (each is listed in SHA256SUMS)
    pub debs: &'static [&'static str],
    /// packages from Termux's own repositories
    pub apt: &'static [&'static str],
}

pub const BUNDLES: &[Bundle] = &[Bundle {
    name: "plasma",
    debs: &["libudev-zero.deb", "libinput.deb", "kwin.deb"],
    apt: &["plasma-workspace", "plasma-desktop", "kscreen", "breeze", "dbus"],
}];

pub fn find(name: &str) -> Option<&'static Bundle> {
    BUNDLES.iter().find(|b| b.name == name)
}

/// The shell script that does the installation (kept as text so that it is easy to read and to test with `--dry-run`).
pub fn script(b: &Bundle, url: &str, from: Option<&Path>) -> String {
    let debs = b.debs.join(" ");
    let apt = b.apt.join(" ");
    let fetch = match from {
        Some(d) => format!("dir='{}'", d.display()),
        None => format!(
            "dir=$(mktemp -d); trap 'rm -rf \"$dir\"' EXIT\n\
             for f in {debs} SHA256SUMS; do echo \"downloading $f\"; curl -fsSL --retry 3 -o \"$dir/$f\" '{url}'/\"$f\" || {{ echo \"cannot download $f\" >&2; exit 1; }}; done"
        ),
    };
    format!(
        "set -eu\n{fetch}\n\
         for f in {debs}; do grep -q \"  $f\\$\" \"$dir/SHA256SUMS\" || {{ echo \"$f has no checksum in SHA256SUMS\" >&2; exit 1; }}; done\n\
         (cd \"$dir\" && for f in {debs}; do grep \"  $f\\$\" SHA256SUMS; done | sha256sum -c >/dev/null) || {{ echo 'a checksum does not match: download again' >&2; exit 1; }}\n\
         apt update >/dev/null 2>&1 || true\n\
         args=; for f in {debs}; do args=\"$args $dir/$f\"; done\n\
         apt install -y $args {apt}\n"
    )
}

pub fn run(what: &str, from: Option<&Path>, dry_run: bool) -> i32 {
    let Some(b) = find(what) else {
        eprintln!("pave install: unknown name '{what}' (known: {})", BUNDLES.iter().map(|b| b.name).collect::<Vec<_>>().join(", "));
        return 2;
    };
    if std::env::var_os("PREFIX").is_none() {
        eprintln!("pave install: this is not Termux (PREFIX is not set)");
        return 1;
    }
    let url = std::env::var("TWL_RELEASE_URL").unwrap_or_else(|_| DEFAULT_URL.to_string());
    let s = script(b, &url, from);
    if dry_run {
        print!("{s}");
        return 0;
    }
    match Command::new("sh").arg("-c").arg(&s).status() {
        Ok(st) if st.success() => {
            println!("installed: {}. Start it with: pave start {}", b.name, b.name);
            0
        }
        Ok(st) => st.code().unwrap_or(1),
        Err(e) => {
            eprintln!("pave install: cannot run sh: {e}");
            1
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plasma_script_checks_sums_before_apt() {
        let s = script(find("plasma").unwrap(), "https://x/y", None);
        let sum = s.find("sha256sum -c").unwrap();
        let apt = s.find("apt install").unwrap();
        assert!(sum < apt);
        assert!(s.contains("kwin.deb") && s.contains("plasma-workspace"));
        assert!(find("nope").is_none());
    }
}
