#!/usr/bin/env python3
"""Writes the Pave logo: docs/images/logo.svg, site/favicon.svg and the app's launcher icon (wayland/app/res/drawable/ic_launcher_*.xml).
The mark is a P laid out like paving stones (pavers). Usage: scripts/gen-logo.py"""
import os

ROOT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..")
# the P on a grid of 3 x 5 stones (1 = a stone); light = a stone in the second colour
P = ["111", "101", "111", "100", "100"]
LIGHT = {(3, 0), (4, 0), (2, 2)}
WHITE, TINT = "#ffffff", "#99f6e4"


def stones(tile, gap, x0, y0, r):
    out = []
    for row, line in enumerate(P):
        for col, c in enumerate(line):
            if c == "1":
                out.append((x0 + col * (tile + gap), y0 + row * (tile + gap), tile, r, TINT if (row, col) in LIGHT else WHITE))
    return out


def svg_rects(items):
    return "".join(f'<rect x="{x:.1f}" y="{y:.1f}" width="{t:.1f}" height="{t:.1f}" rx="{r:.1f}" fill="{c}"/>' for x, y, t, r, c in items)


def vd_path(x, y, t, r):
    # a rounded square as a vector-drawable path
    return (f"M{x + r:.2f},{y:.2f}H{x + t - r:.2f}Q{x + t:.2f},{y:.2f} {x + t:.2f},{y + r:.2f}V{y + t - r:.2f}Q{x + t:.2f},{y + t:.2f} {x + t - r:.2f},{y + t:.2f}"
            f"H{x + r:.2f}Q{x:.2f},{y + t:.2f} {x:.2f},{y + t - r:.2f}V{y + r:.2f}Q{x:.2f},{y:.2f} {x + r:.2f},{y:.2f}Z")


def main():
    # 256 x 256 logo: rounded square with the colours of the banner
    tile, gap = 30, 7
    w, h = 3 * tile + 2 * gap, 5 * tile + 4 * gap
    items = stones(tile, gap, (256 - w) / 2, (256 - h) / 2, 7)
    body = svg_rects(items)
    logo = (f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 256 256" role="img" aria-label="Pave logo: a P made of paving stones">'
            '<defs><linearGradient id="bg" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="#0d9488"/><stop offset="1" stop-color="#4338ca"/></linearGradient></defs>'
            f'<rect width="256" height="256" rx="58" fill="url(#bg)"/>{body}</svg>\n')
    for rel in ("docs/images/logo.svg", "site/favicon.svg"):
        with open(os.path.join(ROOT, rel), "w") as f:
            f.write(logo)
    # the banner uses the same mark (see gen-banner.py)
    with open(os.path.join(ROOT, "docs/images/logo-mark.svgfrag"), "w") as f:
        f.write(body)

    # Android adaptive icon: 108 dp canvas, the mark inside the 66 dp safe zone
    t, g = 10.0, 2.4
    w, h = 3 * t + 2 * g, 5 * t + 4 * g
    items = stones(t, g, (108 - w) / 2, (108 - h) / 2, 2.4)
    head = '<?xml version="1.0" encoding="utf-8"?>\n<vector xmlns:android="http://schemas.android.com/apk/res/android"\n    android:width="108dp" android:height="108dp" android:viewportWidth="108" android:viewportHeight="108">\n'
    fg = head + "    <!-- a P laid out like paving stones (scripts/gen-logo.py) -->\n"
    mono = head + "    <!-- a P laid out like paving stones (scripts/gen-logo.py) -->\n"
    for x, y, tt, r, c in items:
        d = vd_path(x, y, tt, r)
        fg += f'    <path android:fillColor="{c.replace("#", "#FF")}" android:pathData="{d}" />\n'
        mono += f'    <path android:fillColor="#FF000000" android:pathData="{d}" />\n'
    fg += "</vector>\n"
    mono += "</vector>\n"
    bg = head.replace('xmlns:android="http://schemas.android.com/apk/res/android"', 'xmlns:android="http://schemas.android.com/apk/res/android"\n    xmlns:aapt="http://schemas.android.com/aapt"') + (
        '    <path android:pathData="M0,0h108v108h-108z">\n        <aapt:attr name="android:fillColor">\n'
        '            <gradient android:startX="0" android:startY="0" android:endX="108" android:endY="108" android:type="linear">\n'
        '                <item android:offset="0" android:color="#FF0D9488" />\n                <item android:offset="1" android:color="#FF4338CA" />\n'
        "            </gradient>\n        </aapt:attr>\n    </path>\n</vector>\n")
    res = os.path.join(ROOT, "wayland/app/res/drawable")
    for name, text in (("ic_launcher_foreground.xml", fg), ("ic_launcher_monochrome.xml", mono), ("ic_launcher_background.xml", bg)):
        with open(os.path.join(res, name), "w") as f:
            f.write(text)
    print("wrote logo.svg, favicon.svg and the launcher icon")


main()
