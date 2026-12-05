#!/usr/bin/env python3
"""Generates the keyboard layouts the compositor embeds (wayland/core/data/layouts/<id>.xkb and <id>.chars) with the host's libxkbcommon.

<id>.xkb    the fully expanded keymap (no `include`), what wl_keyboard.keymap sends: it works on Android where no xkb data exists.
<id>.chars  which key types which character: `<codepoint hex> <evdev key> <modifier mask>` (mask bits = xkb modifier indices:
            1 Shift, 2 Lock, 4 Control, 8 Mod1/Alt, 16 Mod2/NumLock, 64 Mod4/Super, 128 Mod5/AltGr). The input method uses it to type text as key
            events in the current layout. The first line is `# altgr` when the right Alt key is ISO_Level3_Shift (AltGr) in this layout.

Usage: scripts/gen-keymaps.py   (needs libxkbcommon.so.0 and xkeyboard-config on the host; the result is checked in)
"""
import ctypes
import os
import sys

LAYOUTS = [  # id, layout, variant
    ("us", "us", ""),
    ("us-intl", "us", "intl"),
    ("dvorak", "us", "dvorak"),
    ("gb", "gb", ""),
    ("de", "de", ""),
    ("fr", "fr", ""),
    ("es", "es", ""),
    ("it", "it", ""),
    ("tr", "tr", ""),
    ("br", "br", ""),
    ("se", "se", ""),
    ("pl", "pl", ""),
]

x = ctypes.CDLL("libxkbcommon.so.0")


class RuleNames(ctypes.Structure):
    _fields_ = [(n, ctypes.c_char_p) for n in ("rules", "model", "layout", "variant", "options")]


x.xkb_context_new.restype = ctypes.c_void_p
x.xkb_keymap_new_from_names.restype = ctypes.c_void_p
x.xkb_keymap_new_from_names.argtypes = [ctypes.c_void_p, ctypes.POINTER(RuleNames), ctypes.c_int]
x.xkb_keymap_get_as_string.restype = ctypes.c_void_p
x.xkb_keymap_get_as_string.argtypes = [ctypes.c_void_p, ctypes.c_int]
x.xkb_keymap_num_levels_for_key.argtypes = [ctypes.c_void_p, ctypes.c_uint32, ctypes.c_uint32]
x.xkb_keymap_key_get_syms_by_level.argtypes = [ctypes.c_void_p, ctypes.c_uint32, ctypes.c_uint32, ctypes.c_uint32, ctypes.POINTER(ctypes.POINTER(ctypes.c_uint32))]
x.xkb_keymap_key_get_mods_for_level.argtypes = [ctypes.c_void_p, ctypes.c_uint32, ctypes.c_uint32, ctypes.c_uint32, ctypes.POINTER(ctypes.c_uint32), ctypes.c_size_t]
x.xkb_keysym_to_utf32.argtypes = [ctypes.c_uint32]
x.xkb_keysym_to_utf32.restype = ctypes.c_uint32
x.xkb_keymap_key_get_name.restype = ctypes.c_char_p
x.xkb_keymap_key_get_name.argtypes = [ctypes.c_void_p, ctypes.c_uint32]

ISO_LEVEL3_SHIFT = 0xFE03
RALT = 108  # xkb keycode of the right Alt key (evdev 100 + 8)


def generate(ctx, layout, variant):
    names = RuleNames(b"evdev", b"pc105", layout.encode(), variant.encode() or None, None)
    km = x.xkb_keymap_new_from_names(ctx, ctypes.byref(names), 0)
    if not km:
        sys.exit(f"cannot compile {layout}({variant})")
    text = ctypes.string_at(x.xkb_keymap_get_as_string(km, 1)).decode()
    chars = {}
    for key in range(9, 256):
        if not x.xkb_keymap_key_get_name(km, key):
            continue
        for level in range(x.xkb_keymap_num_levels_for_key(km, key, 0)):
            syms = ctypes.POINTER(ctypes.c_uint32)()
            if x.xkb_keymap_key_get_syms_by_level(km, key, 0, level, ctypes.byref(syms)) != 1:
                continue
            cp = x.xkb_keysym_to_utf32(syms[0])
            if cp < 0x20 or cp == 0x7F:
                continue
            masks = (ctypes.c_uint32 * 8)()
            n = x.xkb_keymap_key_get_mods_for_level(km, key, 0, level, masks, 8)
            if n < 1:
                continue
            mask = min(masks[:n], key=lambda m: (bin(m).count("1"), m))
            if mask & ~(1 | 128):  # only Shift and AltGr are ever pressed for typing
                continue
            # the keypad only when nothing else has it: terminals in keypad application mode read its keys as escape codes
            cand = (x.xkb_keymap_key_get_name(km, key).startswith(b"KP"), bin(mask).count("1"), key)
            if cp not in chars or cand < chars[cp][0]:
                chars[cp] = (cand, key - 8, mask)
    syms = ctypes.POINTER(ctypes.c_uint32)()
    x.xkb_keymap_key_get_syms_by_level(km, RALT, 0, 0, ctypes.byref(syms))
    altgr = syms and syms[0] == ISO_LEVEL3_SHIFT
    out = ["# altgr" if altgr else "# no-altgr"]
    for cp in sorted(chars):
        _, evdev, mask = chars[cp]
        out.append(f"{cp:x} {evdev} {mask}")
    return text, "\n".join(out) + "\n"


def main():
    here = os.path.dirname(os.path.abspath(__file__))
    out = os.path.join(here, "..", "wayland", "core", "data", "layouts")
    os.makedirs(out, exist_ok=True)
    ctx = x.xkb_context_new(0)
    for ident, layout, variant in LAYOUTS:
        text, chars = generate(ctx, layout, variant)
        assert "include" not in text.replace("includes", ""), ident
        with open(os.path.join(out, ident + ".xkb"), "w") as f:
            f.write(text)
        with open(os.path.join(out, ident + ".chars"), "w") as f:
            f.write(chars)
        print(f"{ident:8} {len(text):6} bytes, {chars.count(chr(10)) - 1} characters, {chars.splitlines()[0]}")


if __name__ == "__main__":
    main()
