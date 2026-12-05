#!/usr/bin/env python3
"""Generates wayland/core/data/font.bin: an alpha atlas of ASCII + Latin-1 + a few symbols from DejaVu Sans (a Bitstream Vera derivative:
free to embed and redistribute, see https://dejavu-fonts.github.io/License.html), used for window titles.

Format (little endian): "TWLF", u16 glyph count, u16 atlas width, u16 atlas height, u8 line height, u8 ascent,
then per glyph: u32 codepoint, u16 x, u16 y, u8 w, u8 h, i8 bearing x, i8 bearing y (from the baseline, up positive), u8 advance;
then width*height bytes of coverage (0-255).
Run: scripts/gen-font.py [font.ttf] [pixel size]   (needs Pillow)"""
import struct, sys
from PIL import Image, ImageDraw, ImageFont

path = sys.argv[1] if len(sys.argv) > 1 else "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf"
size = int(sys.argv[2]) if len(sys.argv) > 2 else 26
font = ImageFont.truetype(path, size)
ascent, descent = font.getmetrics()
codes = list(range(32, 127)) + list(range(160, 256)) + [0x2026, 0x2022, 0x2013, 0x2014, 0x20AC, 0x2212, 0x25A1, 0x2715, 0x2750]  # the last four: window buttons
W = 512
glyphs, x, y, row_h = [], 0, 0, 0
tiles = []
for c in codes:
    ch = chr(c)
    adv = round(font.getlength(ch))
    bbox = font.getbbox(ch, anchor="ls")  # relative to the baseline origin
    w, h = max(0, bbox[2] - bbox[0]), max(0, bbox[3] - bbox[1])
    if x + w + 1 > W:
        x, y, row_h = 0, y + row_h + 1, 0
    tiles.append((c, x, y, w, h, bbox[0], -bbox[1], adv, ch))
    x += w + 1
    row_h = max(row_h, h)
H = y + row_h + 1
atlas = Image.new("L", (W, H), 0)
d = ImageDraw.Draw(atlas)
for c, tx, ty, w, h, bx, by, adv, ch in tiles:
    if w and h:
        d.text((tx - bx, ty + by), ch, font=font, fill=255, anchor="ls")
out = bytearray(b"TWLF")
out += struct.pack("<HHHBB", len(tiles), W, H, ascent + descent, ascent)
for c, tx, ty, w, h, bx, by, adv, ch in tiles:
    out += struct.pack("<IHHBBbbB", c, tx, ty, w, h, bx, by, adv)
out += atlas.tobytes()
open("wayland/core/data/font.bin", "wb").write(out)
print(f"{len(tiles)} glyphs, atlas {W}x{H}, {len(out)} bytes")
