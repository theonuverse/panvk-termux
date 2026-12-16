#!/usr/bin/env python3
"""Looks at screenshots taken while `fence_client held` runs: `screens.py unfinished.png finished.png`.

The old picture is all red, the finished new one all green; a half-written buffer shows green and blue.
Prints the primary colours of each screenshot.
"""
import io
import sys
from PIL import Image, ImageCms

PRIMARIES = {(255, 0, 0): "red", (0, 255, 0): "green", (0, 0, 255): "blue"}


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


if __name__ == "__main__":
    for path in sys.argv[1:]:
        print(f"{path}: {colours(path)}")
