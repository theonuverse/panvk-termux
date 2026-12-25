#!/usr/bin/env python3
"""Writes docs/images/banner.svg: the README's header (logo, name, what it is). Usage: scripts/gen-banner.py"""
import os
import subprocess
import sys

FONT = "Inter, 'Segoe UI', Helvetica, Arial, sans-serif"
CHIPS = ["PanVK on mali_kbase", "Wayland", "Plasma and XFCE", "Steam"]


def main():
    # the logo's stones come from gen-logo.py
    subprocess.run([sys.executable, os.path.join(os.path.dirname(os.path.abspath(__file__)), "gen-logo.py")], check=True)
    root = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "docs", "images")
    mark = open(os.path.join(root, "logo-mark.svgfrag")).read()
    chips = []
    x = 230
    for name in CHIPS:
        w = 24 + 8.2 * len(name)
        chips.append(f'<rect x="{x:.0f}" y="138" width="{w:.0f}" height="30" rx="15" fill="#ffffff" fill-opacity="0.18"/>'
                     f'<text x="{x + w / 2:.0f}" y="158" font-size="14" fill="#ffffff" text-anchor="middle">{name}</text>')
        x += w + 10
    svg = f'''<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 880 200" font-family="{FONT}" role="img" aria-label="PanVKbase: Vulkan and a Linux desktop on Mali phones">
<defs><linearGradient id="g" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="#2b2b2b"/><stop offset="1" stop-color="#0d0d0d"/></linearGradient></defs>
<rect width="880" height="200" rx="22" fill="url(#g)"/>
<g transform="translate(36 36) scale(0.5)">
  <rect width="256" height="256" rx="58" fill="#ffffff" fill-opacity="0.16"/>
  {mark}
</g>
<text x="230" y="84" font-size="44" font-weight="800" fill="#ffffff">PanVK<tspan fill="#a8a8a8">base</tspan></text>
<text x="230" y="117" font-size="19" fill="#ffffff" fill-opacity="0.92">Vulkan and a Linux desktop on Mali phones. No root.</text>
{chr(10).join(chips)}
</svg>
'''
    out = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "docs", "images", "banner.svg")
    with open(out, "w") as f:
        f.write(svg)
    os.remove(os.path.join(root, "logo-mark.svgfrag"))
    print("wrote banner.svg")


main()
