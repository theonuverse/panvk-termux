#!/usr/bin/env python3
"""Writes docs/images/architecture-light.svg and architecture-dark.svg (the README's picture of the parts and what flows between them).
Usage: scripts/gen-diagrams.py"""
import os

W, H = 880, 470
PALETTE = {
    "light": dict(panel="#f6f8fa", line="#d0d7de", text="#1f2328", dim="#59636e", chip="#ffffff", accent="#0d9488", accent2="#4338ca"),
    "dark": dict(panel="#161b22", line="#30363d", text="#e6edf3", dim="#8b949e", chip="#0d1117", accent="#2dd4bf", accent2="#a5b4fc"),
}
FONT = "Inter, 'Segoe UI', Helvetica, Arial, sans-serif"


def svg(c):
    o = [f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {W} {H}" font-family="{FONT}" role="img" '
         f'aria-label="Programs talk Wayland to the termux-wayland compositor and Vulkan or OpenGL to the PanVK driver; buffers pass between them as dma-bufs; the compositor shows its frames in the Android app, which sends touch, keys and clipboard back.">']
    o.append(f'<defs><marker id="a" viewBox="0 0 10 10" refX="8" refY="5" markerWidth="7" markerHeight="7" orient="auto-start-reverse">'
             f'<path d="M0 0 10 5 0 10z" fill="{c["accent"]}"/></marker></defs>')

    def box(x, y, w, h, title, sub, accent=False):
        o.append(f'<rect x="{x}" y="{y}" width="{w}" height="{h}" rx="12" fill="{c["panel"]}" stroke="{c["accent"] if accent else c["line"]}" stroke-width="{2 if accent else 1}"/>')
        o.append(f'<text x="{x + 18}" y="{y + 30}" font-size="17" font-weight="700" fill="{c["text"]}">{title}</text>')
        for i, line in enumerate(sub):
            o.append(f'<text x="{x + 18}" y="{y + 54 + 20 * i}" font-size="13.5" fill="{c["dim"]}">{line}</text>')

    def arrow(d, label, lx, ly, anchor="middle", dash=False, both=False):
        extra = ' stroke-dasharray="5 4"' if dash else ""
        start = ' marker-start="url(#a)"' if both else ""
        o.append(f'<path d="{d}" fill="none" stroke="{c["accent"]}" stroke-width="2"{extra}{start} marker-end="url(#a)"/>')
        o.append(f'<text x="{lx}" y="{ly}" font-size="12.5" fill="{c["accent2"]}" text-anchor="{anchor}">{label}</text>')

    # programs
    o.append(f'<rect x="40" y="24" width="800" height="96" rx="12" fill="{c["panel"]}" stroke="{c["line"]}"/>')
    o.append(f'<text x="58" y="52" font-size="17" font-weight="700" fill="{c["text"]}">Programs from Termux</text>')
    for i, name in enumerate(["foot", "XFCE", "GTK 4", "Chromium", "vkmark", "X11 apps"]):
        x = 58 + i * 126
        w = 114
        o.append(f'<rect x="{x}" y="68" width="{w}" height="32" rx="16" fill="{c["chip"]}" stroke="{c["line"]}"/>')
        o.append(f'<text x="{x + w / 2}" y="89" font-size="13.5" fill="{c["text"]}" text-anchor="middle">{name}</text>')

    box(40, 190, 340, 96, "PanVK + Zink", ["Vulkan driver for the phone's Mali GPU;", "OpenGL programs run on it through Zink"])
    box(460, 190, 380, 96, "termux-wayland compositor", ["Rust: Wayland server, windows, Vulkan renderer", "input, clipboard, screenshots, Xwayland"], accent=True)
    box(40, 360, 340, 84, "Mali GPU", ["the phone's own, through mali_kbase", "no root"])
    box(460, 360, 380, 84, "Android app", ["Kotlin: one window, keyboard, touch,", "mouse, clipboard, settings"])

    arrow("M210 120V188", "Vulkan, OpenGL", 222, 158, "start")
    arrow("M650 120V188", "Wayland", 662, 158, "start")
    arrow("M380 238H458", "dma-buf", 419, 228, both=True)
    arrow("M210 286V358", "kbase ioctls", 198, 326, "end")
    arrow("M520 286V324H300V358", "draws on the GPU", 410, 316, dash=True)
    arrow("M600 286V358", "frames", 612, 326, "start")
    arrow("M740 358V286", "touch, keys,", 752, 318, "start")
    o.append(f'<text x="752" y="334" font-size="12.5" fill="{c["accent2"]}">clipboard</text>')
    o.append("</svg>")
    return "\n".join(o)


def main():
    out = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "docs", "images")
    os.makedirs(out, exist_ok=True)
    for name, c in PALETTE.items():
        with open(os.path.join(out, f"architecture-{name}.svg"), "w") as f:
            f.write(svg(c) + "\n")
        print("wrote", f"architecture-{name}.svg")


main()
