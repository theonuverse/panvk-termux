#!/usr/bin/env python3
"""Writes docs/images/banner.svg: the README's header (logo, name, what it is). Usage: scripts/gen-banner.py"""
import os

FONT = "Inter, 'Segoe UI', Helvetica, Arial, sans-serif"
CHIPS = ["Wayland", "Vulkan on Mali", "XFCE", "zero-copy"]


def main():
    chips = []
    x = 230
    for name in CHIPS:
        w = 24 + 8.2 * len(name)
        chips.append(f'<rect x="{x:.0f}" y="138" width="{w:.0f}" height="30" rx="15" fill="#ffffff" fill-opacity="0.18"/>'
                     f'<text x="{x + w / 2:.0f}" y="158" font-size="14" fill="#ffffff" text-anchor="middle">{name}</text>')
        x += w + 10
    svg = f'''<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 880 200" font-family="{FONT}" role="img" aria-label="Termux:Wayland: a Linux desktop on the phone's GPU">
<defs><linearGradient id="g" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="#0d9488"/><stop offset="1" stop-color="#4338ca"/></linearGradient></defs>
<rect width="880" height="200" rx="22" fill="url(#g)"/>
<g transform="translate(36 36) scale(0.5)">
  <rect width="256" height="256" rx="58" fill="#ffffff" fill-opacity="0.16"/>
  <rect x="38" y="46" width="148" height="112" rx="14" fill="#ffffff" fill-opacity="0.35"/>
  <rect x="70" y="88" width="148" height="122" rx="14" fill="#ffffff"/>
  <path d="M70 102a14 14 0 0 1 14-14h120a14 14 0 0 1 14 14v10H70z" fill="#e2e8f0"/>
  <circle cx="87" cy="100" r="5" fill="#f43f5e"/><circle cx="104" cy="100" r="5" fill="#f59e0b"/><circle cx="121" cy="100" r="5" fill="#10b981"/>
  <g transform="translate(144 163)"><path d="M0-34 29-17V17L0 34-29 17V-17z" fill="#4338ca"/><path d="M0-34 29-17 0 0-29-17z" fill="#99f6e4"/><path d="M0 0 29-17V17L0 34z" fill="#0d9488"/><path d="M0 0-29-17V17L0 34z" fill="#6366f1"/></g>
</g>
<text x="230" y="84" font-size="44" font-weight="800" fill="#ffffff">Termux:Wayland</text>
<text x="230" y="117" font-size="19" fill="#ffffff" fill-opacity="0.92">A Linux desktop on your phone's GPU. Native Termux, no root.</text>
{chr(10).join(chips)}
</svg>
'''
    out = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "docs", "images", "banner.svg")
    with open(out, "w") as f:
        f.write(svg)
    print("wrote banner.svg")


main()
