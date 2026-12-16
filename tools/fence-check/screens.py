#!/usr/bin/env python3
"""Looks at screenshots taken while `fence_client heavy` runs: `screens.py shot*.png`.

Every frame of that client is one primary colour all over, so a screenshot with two of them shows a half-drawn frame.
Exit 1 if one does, or if none shows the window at all.
`screens.py --formats *.png` checks the stripes of `fence_client formats`.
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


def stripes(path):
    """A `fence_client formats` screenshot: red, green, blue and grey in the ratio 4:2:1:1 (within a quarter, as other
    things on the screen may cover part of the window). A swapped or misread channel changes the colours or the ratio."""
    want = [(255, 0, 0), (0, 255, 0), (0, 0, 255), (128, 128, 128)]
    got = [0, 0, 0, 0]
    for count, rgb in srgb(path).getcolors(1 << 24):
        for i, c in enumerate(want):
            if all(abs(a - b) <= 6 for a, b in zip(rgb, c)):
                got[i] += count
    unit = sum(got) / 8
    ok = unit > 2000 and all(abs(g - w * unit) <= w * unit / 4 for g, w in zip(got, (4, 2, 1, 1)))
    return ok, got


def formats(paths):
    bad = 0
    for path in paths:
        ok, got = stripes(path)
        bad += not ok
        print(f"{path}: red green blue grey = {got}: {'ok' if ok else 'WRONG'}")
    return 1 if bad or not paths else 0


def main(paths):
    if paths[:1] == ["--formats"]:
        return formats(paths[1:])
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
