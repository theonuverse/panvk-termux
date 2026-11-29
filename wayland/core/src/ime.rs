//! Input method text for clients that have no text input: typed as ordinary key events, so foot, xterm-like clients and
//! anything that only knows wl_keyboard work with Android's soft keyboard.
//!
//! - characters of the US layout: the key (with Shift when needed);
//! - Enter, Tab, backspace (`delete_surrounding_text` before the cursor) and Delete (after it): their keys;
//! - any other character: the compositor swaps in a keymap where one spare key is that character, taps it and restores
//!   the original keymap (`keymap::keymap_with_key`);
//! - a composition (preedit) cannot be shown: it is emulated by typing it and, when it changes, backspacing it and
//!   typing the new text, so the client always shows the latest composed text; a commit replaces it the same way.

use crate::keymap;
use crate::state::State;
use wayland_server::protocol::wl_keyboard::KeymapFormat;
use std::os::fd::AsFd;

const MAX_TEXT: usize = 4096;
const MAX_DELETE: u32 = 256;
const KEY_BACKSPACE: u32 = 14;
const KEY_DELETE: u32 = 111;
const KEY_ENTER: u32 = 28;
const KEY_TAB: u32 = 15;
const KEY_LEFTSHIFT: u32 = 42;
const KEY_RIGHTALT: u32 = 100;

impl State {
    fn ime_time(&self) -> u32 {
        self.start.elapsed().as_millis() as u32
    }

    fn tap(&mut self, key: u32) {
        let t = self.ime_time();
        self.key(t, key, true);
        self.key(t, key, false);
    }

    /// Types one character; returns false when it could not be typed.
    fn type_char(&mut self, c: char) -> bool {
        match c {
            '\n' | '\r' => self.tap(KEY_ENTER),
            '\t' => self.tap(KEY_TAB),
            c if c.is_control() => return false,
            c => match self.seat.layout.char_key(c) {
                Some((key, mods)) => {
                    let t = self.ime_time();
                    // Shift and AltGr are held around the key as needed in the current layout
                    let held: Vec<u32> = [(keymap::SHIFT, KEY_LEFTSHIFT), (keymap::LEVEL3, KEY_RIGHTALT)].iter().filter(|(m, _)| mods & m != 0).map(|(_, k)| *k).collect();
                    for k in &held {
                        self.key(t, *k, true);
                    }
                    self.tap(key);
                    for k in held.iter().rev() {
                        self.key(t, *k, false);
                    }
                }
                None => return self.type_unicode(c),
            },
        }
        true
    }

    /// A character the keymap does not have: swap in a keymap with it on the spare key, tap the key, swap back.
    fn type_unicode(&mut self, c: char) -> bool {
        let kbs = self.seat.focused_keyboards();
        if kbs.is_empty() {
            return false;
        }
        let layout = self.seat.layout;
        let Ok((fd, size)) = keymap::fd_for(&layout.keymap_with_key(c)) else { return false };
        for kb in &kbs {
            kb.keymap(KeymapFormat::XkbV1, fd.as_fd(), size);
        }
        self.tap(keymap::UNICODE_EVDEV);
        if let Ok((fd, size)) = keymap::fd_for(layout.keymap) {
            for kb in &kbs {
                kb.keymap(KeymapFormat::XkbV1, fd.as_fd(), size);
            }
        }
        true
    }

    /// Types `text`; returns how many characters were typed.
    fn type_text(&mut self, text: &str) -> usize {
        text.chars().take(MAX_TEXT).filter(|c| self.type_char(*c)).count()
    }

    fn erase_composition(&mut self) {
        for _ in 0..std::mem::take(&mut self.ime_composed) {
            self.tap(KEY_BACKSPACE);
        }
    }

    pub(crate) fn ime_commit_as_keys(&mut self, text: &str) {
        self.erase_composition();
        self.type_text(text);
    }

    pub(crate) fn ime_preedit_as_keys(&mut self, text: &str) {
        self.erase_composition();
        self.ime_composed = self.type_text(text);
    }

    pub(crate) fn ime_delete_as_keys(&mut self, before: u32, after: u32) {
        self.ime_composed = 0;
        for _ in 0..before.min(MAX_DELETE) {
            self.tap(KEY_BACKSPACE);
        }
        for _ in 0..after.min(MAX_DELETE) {
            self.tap(KEY_DELETE);
        }
    }

    /// The composition ends: what was typed stays.
    pub(crate) fn ime_finish_as_keys(&mut self) {
        self.ime_composed = 0;
    }
}
