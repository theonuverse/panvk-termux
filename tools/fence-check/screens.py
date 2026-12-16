#!/usr/bin/env python3
"""Looks at screenshots taken while `fence_client heavy` runs: `screens.py shot*.png`.

Every frame of that client is one primary colour all over, so a screenshot with two of them shows a half-drawn frame.
Exit 1 if one does, or if none shows the window at all.
"""
import io
import sys
from PIL import Image, ImageCms

PRIMARIES = {(255, 0, 0): "red", (0, 255, 0): "green", (0, 0, 255): "blue",
             (255, 255, 0): "yellow", (255, 0, 255): "magenta", (0, 255, 255): "cyan"}


def srgb(path):
    """The screenshot in sRGB: Android saves it in the screen's colour space (Display P3), where pure green is not."""
    im = Image.open(path)
    icc, im = im.info.get("icc_profile"), im.convert("RGB")
    if icc:
        im = ImageCms.profileToProfile(im, ImageCms.ImageCmsProfile(io.BytesIO(icc)), ImageCms.createProfile("sRGB"))
    return im


def colours(path):
    found = {}
    for count, rgb in srgb(path).getcolors(1 << 24):
        for want, name in PRIMARIES.items():
            if all(abs(a - b) <= 12 for a, b in zip(rgb, want)):
                found[name] = found.get(name, 0) + count
    return {n: c for n, c in found.items() if c > 2000}  # less than that is icons and the like


def main(paths):
    shown = torn = 0
    seen = set()
    for path in paths:
        c = colours(path)
        shown += bool(c)
        torn += len(c) > 1
        seen |= set(c)
        if len(c) > 1:
            print(f"half-drawn: {path}: {c}")
    print(f"{len(paths)} screenshots, {shown} with the window, {torn} half-drawn, colours seen: {sorted(seen)}")
    return 1 if torn or not shown else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
