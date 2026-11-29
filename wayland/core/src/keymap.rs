//! Keyboard support that needs nothing from the device: the keymap is embedded (generated once with
//! `xkbcomp` from "pc+us", fully expanded, no `include` lines) and handed to clients through a sealed memfd.
//! Clients compile it with their own libxkbcommon, so no /usr/share/X11/xkb is read on either side.

use std::fs::File;
use std::io::Write;
use std::os::fd::{FromRawFd, OwnedFd};

pub const KEYMAP: &str = include_str!("../data/us.xkb");

// modifier bit positions in this keymap (checked with libxkbcommon: Shift 0, Lock 1, Control 2, Mod1/Alt 3, Mod2/NumLock 4, Mod4/Super 6)
pub const SHIFT: u32 = 1 << 0;
pub const CAPS: u32 = 1 << 1;
pub const CTRL: u32 = 1 << 2;
pub const ALT: u32 = 1 << 3;
pub const NUM: u32 = 1 << 4;
pub const SUPER: u32 = 1 << 6;

/// A read-only memfd holding the NUL-terminated keymap. Returns the fd and the size to announce (with the NUL).
pub fn keymap_fd() -> std::io::Result<(OwnedFd, u32)> {
    fd_for(KEYMAP)
}

/// Like `keymap_fd` for any keymap text.
pub fn fd_for(text: &str) -> std::io::Result<(OwnedFd, u32)> {
    // syscall instead of libc::memfd_create: the bionic wrapper only exists from API 30
    const MFD_CLOEXEC: u32 = 1;
    const MFD_ALLOW_SEALING: u32 = 2;
    let raw = unsafe { libc::syscall(libc::SYS_memfd_create, c"twl-keymap".as_ptr(), MFD_CLOEXEC | MFD_ALLOW_SEALING) };
    if raw < 0 {
        return Err(std::io::Error::last_os_error());
    }
    let fd = unsafe { OwnedFd::from_raw_fd(raw as i32) };
    let mut file = File::from(fd);
    file.write_all(text.as_bytes())?;
    file.write_all(&[0])?;
    let size = text.len() as u32 + 1;
    let seals = libc::F_SEAL_WRITE | libc::F_SEAL_SHRINK | libc::F_SEAL_GROW | libc::F_SEAL_SEAL;
    if unsafe { libc::fcntl(std::os::fd::AsRawFd::as_raw_fd(&file), libc::F_ADD_SEALS, seals) } < 0 {
        return Err(std::io::Error::last_os_error());
    }
    Ok((OwnedFd::from(file), size))
}

/// Every xkb keycode of the embedded keymap is taken, so typing a character the US layout does not have repurposes one key
/// nobody presses: `<I255>`, evdev code 247. The compositor sends a keymap where that key is the character, taps it, and
/// sends the original keymap again (what `wtype` does).
pub const UNICODE_EVDEV: u32 = 247;

/// The embedded keymap with `<I255>` bound to the Unicode character `c`.
pub fn keymap_with_key(c: char) -> String {
    // the symbols block ends with "};\n\n};" (symbols, then the keymap)
    let at = KEYMAP.rfind("\n};\n\n};").expect("end of the symbols block");
    format!("{}\n    key <I255> {{ [ U{:04X} ] }};{}", &KEYMAP[..at], c as u32, &KEYMAP[at..])
}

/// US layout: the evdev key and whether Shift is needed to type `c`, for the characters the layout has.
pub fn char_key(c: char) -> Option<(u32, bool)> {
    const LETTERS: [u32; 26] = [30, 48, 46, 32, 18, 33, 34, 35, 23, 36, 37, 38, 50, 49, 24, 25, 16, 19, 31, 20, 22, 47, 17, 45, 21, 44];
    const DIGITS: [u32; 10] = [11, 2, 3, 4, 5, 6, 7, 8, 9, 10]; // 0..9
    Some(match c {
        'a'..='z' => (LETTERS[(c as u8 - b'a') as usize], false),
        'A'..='Z' => (LETTERS[(c as u8 - b'A') as usize], true),
        '0'..='9' => (DIGITS[(c as u8 - b'0') as usize], false),
        ' ' => (57, false),
        '-' => (12, false), '_' => (12, true),
        '=' => (13, false), '+' => (13, true),
        '[' => (26, false), '{' => (26, true),
        ']' => (27, false), '}' => (27, true),
        '\\' => (43, false), '|' => (43, true),
        ';' => (39, false), ':' => (39, true),
        '\'' => (40, false), '"' => (40, true),
        '`' => (41, false), '~' => (41, true),
        ',' => (51, false), '<' => (51, true),
        '.' => (52, false), '>' => (52, true),
        '/' => (53, false), '?' => (53, true),
        '!' => (2, true), '@' => (3, true), '#' => (4, true), '$' => (5, true), '%' => (6, true),
        '^' => (7, true), '&' => (8, true), '*' => (9, true), '(' => (10, true), ')' => (11, true),
        _ => return None,
    })
}

/// Modifier mask owned by the compositor (no xkbcommon on the server side).
#[derive(Default, Clone, Copy, PartialEq, Eq, Debug)]
pub struct Mods {
    pub depressed: u32,
    pub locked: u32,
}

impl Mods {
    /// Updates for an evdev key event; returns true when the mask changed.
    pub fn update(&mut self, key: u32, pressed: bool) -> bool {
        let before = *self;
        let bit = match key {
            42 | 54 => SHIFT,
            29 | 97 => CTRL,
            56 | 100 => ALT,
            125 | 126 => SUPER,
            58 if pressed => {
                self.locked ^= CAPS;
                0
            }
            69 if pressed => {
                self.locked ^= NUM;
                0
            }
            _ => 0,
        };
        if bit != 0 {
            // two physical keys share a bit: keep it while either is down is handled by the caller's pressed list
            if pressed { self.depressed |= bit } else { self.depressed &= !bit }
        }
        *self != before
    }
}

/// Android `KeyEvent` key code to Linux evdev code (0 = unmapped).
pub fn android_to_evdev(code: i32) -> u32 {
    const LETTERS: [u32; 26] = [30, 48, 46, 32, 18, 33, 34, 35, 23, 36, 37, 38, 50, 49, 24, 25, 16, 19, 31, 20, 22, 47, 17, 45, 21, 44];
    match code {
        29..=54 => LETTERS[(code - 29) as usize],
        7 => 11,
        8..=16 => (code - 8 + 2) as u32,
        131..=140 => (code - 131 + 59) as u32, // F1-F10
        141 => 87,
        142 => 88,
        66 => 28,
        67 => 14,
        61 => 15,
        62 => 57,
        111 => 1,
        112 => 111,
        19 => 103,
        20 => 108,
        21 => 105,
        22 => 106,
        122 => 102,
        123 => 107,
        92 => 104,
        93 => 109,
        124 => 110,
        59 => 42,
        60 => 54,
        113 => 29,
        114 => 97,
        57 => 56,
        58 => 100,
        117 => 125,
        118 => 126,
        115 => 58,
        143 => 69,
        69 => 12,
        70 => 13,
        71 => 26,
        72 => 27,
        73 => 43,
        74 => 39,
        75 => 40,
        76 => 53,
        68 => 41,
        55 => 51,
        56 => 52,
        _ => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Seek};

    #[test]
    fn embedded_keymap_is_self_contained() {
        assert!(!KEYMAP.contains("include"));
        for part in ["xkb_keycodes", "xkb_types", "xkb_compat", "xkb_symbols"] {
            assert!(KEYMAP.contains(part), "{part}");
        }
    }

    #[test]
    fn memfd_holds_the_keymap_with_nul_and_is_sealed() {
        let (fd, size) = keymap_fd().unwrap();
        let mut f = File::from(fd);
        let mut s = String::new();
        f.rewind().unwrap();
        f.read_to_string(&mut s).unwrap();
        assert_eq!(s.len() as u32, size);
        assert!(s.ends_with('\0') && s.starts_with("xkb_keymap"));
        assert!(f.write_all(b"x").is_err(), "write seal");
    }

    #[test]
    fn android_keys() {
        assert_eq!(android_to_evdev(29), 30); // A
        assert_eq!(android_to_evdev(7), 11); // 0
        assert_eq!(android_to_evdev(66), 28); // Enter
        assert_eq!(android_to_evdev(117), 125); // left meta = super
        assert_eq!(android_to_evdev(9999), 0);
    }
}
