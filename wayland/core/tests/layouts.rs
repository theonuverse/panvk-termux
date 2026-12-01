//! Keyboard layouts: switching sends the new keymap, text from the input method is typed with the keys of the current layout,
//! the right Alt key is AltGr where the layout says so, and every embedded layout compiles and types what its table says.
mod common;
use twl_core::{keymap, Input};

fn focused(server: &common::Server) -> common::Client {
    let mut c = common::Client::connect(server, false);
    c.toplevel_filling(100, 50, 0xFF202020);
    c.wait("focus", |a| a.has("kb.enter"));
    c
}

#[test]
fn switching_the_layout_sends_the_new_keymap_and_unknown_ids_are_ignored() {
    let server = common::spawn_server("twl-lay-switch", (200, 100), false);
    let mut c = focused(&server);
    assert_eq!(c.app.keymaps, [keymap::default_layout().keymap]);
    server.tx.send(Input::Layout("de".into())).unwrap();
    c.wait("german keymap", |a| a.keymaps.len() == 2);
    assert_eq!(c.app.keymaps[1], keymap::Layout::find("de").unwrap().keymap);
    server.tx.send(Input::Layout("nonsense".into())).unwrap();
    server.tx.send(Input::Layout("de".into())).unwrap(); // the same layout again: nothing
    c.wait_absent("a keymap for nothing", 100, |a| a.keymaps.len() > 2);
    // a client that connects later gets the current layout at once
    let late = focused(&server);
    assert_eq!(late.app.keymaps, [keymap::Layout::find("de").unwrap().keymap]);
    server.alive();
}

#[test]
fn text_is_typed_with_the_keys_of_the_current_layout() {
    let server = common::spawn_server("twl-lay-ime", (200, 100), false);
    let mut c = focused(&server);
    server.tx.send(Input::Layout("de".into())).unwrap();
    c.wait("german keymap", |a| a.keymaps.len() == 2);
    // z is on the Y key, y on the Z key, @ is AltGr+Q, Y needs shift
    server.tx.send(Input::ImeCommit("zy@Z".into())).unwrap();
    c.wait("keys", |a| a.key_downs().len() >= 6);
    assert_eq!(c.app.key_downs(), [21, 44, 100, 16, 42, 21]);
    // and the french a is on the Q key
    server.tx.send(Input::Layout("fr".into())).unwrap();
    c.wait("french keymap", |a| a.keymaps.len() == 3);
    let n = c.app.key_downs().len();
    server.tx.send(Input::ImeCommit("a".into())).unwrap();
    c.wait("a", |a| a.key_downs().len() > n);
    assert_eq!(*c.app.key_downs().last().unwrap(), 16);
    server.alive();
}

#[test]
fn the_right_alt_key_is_altgr_in_german_and_alt_in_us() {
    let server = common::spawn_server("twl-lay-altgr", (200, 100), false);
    let mut c = focused(&server);
    let mods = |c: &common::Client| c.app.log.iter().rev().find_map(|l| l.strip_prefix("kb.mods ").map(|s| s.to_string()));
    server.tx.send(Input::Key { time: 1, key: 100, pressed: true }).unwrap();
    c.wait("alt", |a| a.log.iter().any(|l| l.starts_with("kb.mods 8 ")));
    server.tx.send(Input::Key { time: 2, key: 100, pressed: false }).unwrap();
    c.wait("released", |a| a.log.iter().any(|l| l.starts_with("kb.mods 0 ")));
    server.tx.send(Input::Layout("de".into())).unwrap();
    c.wait("german keymap", |a| a.keymaps.len() == 2);
    server.tx.send(Input::Key { time: 3, key: 100, pressed: true }).unwrap();
    c.wait("altgr = mod5", |a| a.log.iter().any(|l| l.starts_with("kb.mods 128 ")));
    let _ = mods(&c);
    server.alive();
}

/// Every embedded layout compiles without include paths and types the characters of its table (checked with the system libxkbcommon
/// through Python; skipped without it).
#[test]
fn embedded_layouts_compile_and_match_their_character_tables() {
    let script = r##"
import ctypes, os, sys
try:
    x = ctypes.CDLL("libxkbcommon.so.0")
except OSError:
    print("SKIP"); sys.exit(0)
x.xkb_context_new.restype = ctypes.c_void_p
x.xkb_keymap_new_from_string.restype = ctypes.c_void_p
x.xkb_keymap_new_from_string.argtypes = [ctypes.c_void_p, ctypes.c_char_p, ctypes.c_int, ctypes.c_int]
x.xkb_state_new.restype = ctypes.c_void_p
x.xkb_state_new.argtypes = [ctypes.c_void_p]
x.xkb_state_update_mask.argtypes = [ctypes.c_void_p] + [ctypes.c_uint32] * 5 + [ctypes.c_uint32]
x.xkb_state_key_get_utf32.argtypes = [ctypes.c_void_p, ctypes.c_uint32]
x.xkb_state_key_get_utf32.restype = ctypes.c_uint32
ctx = x.xkb_context_new(1)  # no default include paths: the keymaps must be self contained
d = sys.argv[1]
bad = 0
for name in sorted(os.listdir(d)):
    if not name.endswith(".xkb"):
        continue
    ident = name[:-4]
    km = x.xkb_keymap_new_from_string(ctx, open(os.path.join(d, name), "rb").read(), 1, 0)
    if not km:
        print(f"{ident}: does not compile"); bad += 1; continue
    for line in open(os.path.join(d, ident + ".chars")):
        if line.startswith("#"):
            continue
        cp, key, mask = line.split()
        st = x.xkb_state_new(km)
        x.xkb_state_update_mask(st, int(mask), 0, 0, 0, 0, 0)
        got = x.xkb_state_key_get_utf32(st, int(key) + 8)
        if got != int(cp, 16):
            print(f"{ident}: key {key} mask {mask} types U+{got:04X}, table says U+{int(cp,16):04X}"); bad += 1
print("OK" if not bad else "BAD")
"##;
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/data/layouts");
    let out = std::process::Command::new("python3").arg("-c").arg(script).arg(dir).output().expect("python3");
    let text = String::from_utf8_lossy(&out.stdout);
    if text.trim() == "SKIP" {
        eprintln!("libxkbcommon.so.0 not available: skipped");
        return;
    }
    assert!(text.trim().ends_with("OK"), "{text}\n{}", String::from_utf8_lossy(&out.stderr));
}
