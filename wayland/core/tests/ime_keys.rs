//! Input method text for clients WITHOUT a text input: it must arrive as ordinary key events (foot and friends).
mod common;
use twl_core::{keymap, Input};

fn focused(server: &common::Server) -> common::Client {
    let mut c = common::Client::connect(server, false);
    c.toplevel_filling(100, 50, 0xFF303030);
    c.wait("focused", |a| a.has("kb.enter"));
    c
}

/// Sends `events` and waits until `n` key presses arrived in total.
fn type_and_wait(server: &common::Server, c: &mut common::Client, events: Vec<Input>, n: usize) -> Vec<u32> {
    for e in events {
        server.tx.send(e).unwrap();
    }
    c.wait("the key presses", |a| a.key_downs().len() >= n);
    c.app.key_downs()
}

const SHIFT: u32 = 42;

#[test]
fn ascii_text_becomes_key_events_with_shift_where_needed() {
    let server = common::spawn_server("twl-ik-ascii", (200, 100), false);
    let mut c = focused(&server);
    // H (shift+h) i space 1 ! (shift+1)
    let downs = type_and_wait(&server, &mut c, vec![Input::ImeCommit("Hi 1!".into())], 7);
    assert_eq!(downs, [SHIFT, 35, 23, 57, 2, SHIFT, 2]);
    // shift is released again: the modifier mask ends at 0
    c.wait("shift released", |a| a.log.iter().rev().find(|l| l.starts_with("kb.mods")).is_some_and(|l| l == "kb.mods 0 0"));
    server.alive();
}

#[test]
fn enter_and_tab_are_keys() {
    let server = common::spawn_server("twl-ik-enter", (200, 100), false);
    let mut c = focused(&server);
    assert_eq!(type_and_wait(&server, &mut c, vec![Input::ImeCommit("a\n\tb".into())], 4), [30, 28, 15, 48]);
    server.alive();
}

#[test]
fn delete_surrounding_text_becomes_backspace_and_delete() {
    let server = common::spawn_server("twl-ik-delete", (200, 100), false);
    let mut c = focused(&server);
    assert_eq!(type_and_wait(&server, &mut c, vec![Input::ImeDelete { before: 3, after: 2 }], 5), [14, 14, 14, 111, 111]);
    server.alive();
}

#[test]
fn a_composition_is_emulated_by_retyping_and_a_commit_replaces_it() {
    let server = common::spawn_server("twl-ik-compose", (200, 100), false);
    let mut c = focused(&server);
    // "he", then "hel" (backspace 2, retype), then commit "hello" (backspace 3, type)
    let ev = vec![
        Input::ImePreedit { text: "he".into(), cursor_begin: 2, cursor_end: 2 },
        Input::ImePreedit { text: "hel".into(), cursor_begin: 3, cursor_end: 3 },
        Input::ImeCommit("hello".into()),
        Input::ImeCommit("!".into()), // nothing composed any more: no backspace
    ];
    let want = [35, 18, 14, 14, 35, 18, 38, 14, 14, 14, 35, 18, 38, 38, 24, SHIFT, 2];
    assert_eq!(type_and_wait(&server, &mut c, ev, want.len()), want);
    server.alive();
}

#[test]
fn finishing_a_composition_keeps_the_typed_text() {
    let server = common::spawn_server("twl-ik-finish", (200, 100), false);
    let mut c = focused(&server);
    let ev = vec![Input::ImePreedit { text: "ab".into(), cursor_begin: 2, cursor_end: 2 }, Input::ImeFinish, Input::ImePreedit { text: "c".into(), cursor_begin: 1, cursor_end: 1 }];
    // a b, (finished: stays), c: no backspaces in between
    assert_eq!(type_and_wait(&server, &mut c, ev, 3), [30, 48, 46]);
    server.alive();
}

#[test]
fn other_characters_swap_the_keymap_for_one_key_and_restore_it() {
    let server = common::spawn_server("twl-ik-unicode", (200, 100), false);
    let mut c = focused(&server);
    let downs = type_and_wait(&server, &mut c, vec![Input::ImeCommit("aé b".into())], 4);
    assert_eq!(downs, [30, keymap::UNICODE_EVDEV, 57, 48], "a, the spare key for é, space, b");
    c.wait("the original keymap is back", |a| a.keymaps.len() == 3 && a.keymaps[2] == keymap::default_layout().keymap);
    // the keymap sent for é binds the spare key to U00E9 and is otherwise the embedded one
    assert!(c.app.keymaps[1].contains("key <I255> { [ U00E9 ] };"));
    assert_eq!(c.app.keymaps[0], keymap::default_layout().keymap, "the first keymap is the normal one");
    server.alive();
}

#[test]
fn text_beyond_the_bmp_works_too() {
    let server = common::spawn_server("twl-ik-emoji", (200, 100), false);
    let mut c = focused(&server);
    type_and_wait(&server, &mut c, vec![Input::ImeCommit("€😀".into())], 2);
    assert!(c.app.keymaps.iter().any(|k| k.contains("[ U20AC ]")) && c.app.keymaps.iter().any(|k| k.contains("[ U1F600 ]")));
    server.alive();
}

#[test]
fn only_the_focused_client_gets_the_keys() {
    let server = common::spawn_server("twl-ik-focus", (200, 100), false);
    let mut a = focused(&server);
    let mut b = focused(&server);
    a.wait("a lost focus", |x| x.has("kb.leave"));
    type_and_wait(&server, &mut b, vec![Input::ImeCommit("x".into())], 1);
    a.wait_absent("a key for the client without focus", 150, |x| x.key_downs().len() > 0);
    server.alive();
}

#[test]
fn control_characters_are_dropped_and_huge_text_is_capped() {
    let server = common::spawn_server("twl-ik-limits", (200, 100), false);
    let mut c = focused(&server);
    let downs = type_and_wait(&server, &mut c, vec![Input::ImeCommit("a\u{7}b".into())], 2);
    assert_eq!(downs, [30, 48]);
    server.tx.send(Input::ImeCommit("z".repeat(100_000))).unwrap();
    c.wait("typing", |a| a.key_downs().len() > 100);
    std::thread::sleep(std::time::Duration::from_millis(500));
    c.pump();
    assert!(c.app.key_downs().len() <= 2 + 4096 + 16, "one commit is capped");
    server.alive();
}

/// The generated keymaps must really compile: checked with the system libxkbcommon through Python/ctypes (skipped without them).
#[test]
fn unicode_keymaps_compile_with_libxkbcommon() {
    let script = r#"
import ctypes, sys
try:
    x = ctypes.CDLL("libxkbcommon.so.0")
except OSError:
    print("SKIP"); sys.exit(0)
x.xkb_context_new.restype = ctypes.c_void_p
x.xkb_keymap_new_from_string.restype = ctypes.c_void_p
x.xkb_keymap_new_from_string.argtypes = [ctypes.c_void_p, ctypes.c_char_p, ctypes.c_int, ctypes.c_int]
x.xkb_keymap_key_get_syms_by_level.argtypes = [ctypes.c_void_p, ctypes.c_uint32, ctypes.c_uint32, ctypes.c_uint32, ctypes.POINTER(ctypes.POINTER(ctypes.c_uint32))]
x.xkb_keysym_to_utf32.argtypes = [ctypes.c_uint32]
ctx = x.xkb_context_new(1)  # no default include paths: the keymap must be self contained
for cp in map(int, sys.argv[1:]):
    text = sys.stdin.readline().replace("\0", "\n")
    km = x.xkb_keymap_new_from_string(ctx, text.encode(), 1, 0)
    assert km, f"U+{cp:04X}: the keymap does not compile"
    syms = ctypes.POINTER(ctypes.c_uint32)()
    n = x.xkb_keymap_key_get_syms_by_level(km, 255, 0, 0, ctypes.byref(syms))
    assert n == 1 and x.xkb_keysym_to_utf32(syms[0]) == cp, f"U+{cp:04X}: key 255 gives {syms[0]:#x}"
print("OK")
"#;
    use std::io::Write;
    let cps = ['é', '€', '😀', '中'];
    let mut child = std::process::Command::new("python3").arg("-c").arg(script).args(cps.iter().map(|c| (*c as u32).to_string())).stdin(std::process::Stdio::piped()).stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::piped()).spawn().expect("python3");
    {
        let stdin = child.stdin.as_mut().unwrap();
        for c in cps {
            // one keymap per line: newlines escaped as NUL for the line protocol
            let _ = writeln!(stdin, "{}", keymap::default_layout().keymap_with_key(c).replace('\n', "\0")); // Python may have exited (skip)
        }
    }
    let out = child.wait_with_output().unwrap();
    let text = String::from_utf8_lossy(&out.stdout);
    if text.trim() == "SKIP" {
        eprintln!("libxkbcommon.so.0 not available: skipped");
        return;
    }
    assert_eq!(text.trim(), "OK", "stderr: {}", String::from_utf8_lossy(&out.stderr));
}

#[test]
fn typed_characters_are_keys_even_with_a_text_input() {
    let server = common::spawn_server("twl-ik-typed", (200, 100), false);
    let mut c = focused(&server);
    // y, z and / are where the layout has them
    assert_eq!(type_and_wait(&server, &mut c, vec![Input::TypeText("y".into()), Input::TypeText("z".into()), Input::TypeText("/".into())], 3), [21, 44, 53]);
    server.alive();
}
