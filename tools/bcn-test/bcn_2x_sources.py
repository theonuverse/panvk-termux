#!/usr/bin/env python3
"""docs/BCN-2X.md: source images for the quality tests of bcn_2x.c.

Usage: bcn_2x_sources.py <outdir> <photo.jpg> ...
Writes 512x512 raw images: <kind>_<name>.rgba (RGBA8) and hdr_<name>.rgbaf
(RGBA32F). Kinds: photo (opaque colour), grad (smooth gradients), text
(sharp colour edges), alpha (photos with soft alpha), cut (cut-out alpha with
smooth edges), norm (normal maps: x, y in R, G), mask (one channel: 0, 1 and
what lies between), hdr.
"""
import sys
import numpy as np
from PIL import Image, ImageDraw, ImageFilter, ImageFont

N = 512
out = sys.argv[1]
rng = np.random.default_rng(1)
yy, xx = np.mgrid[0:N, 0:N] / (N - 1)


def save(name, a):
    a = np.clip(np.rint(a), 0, 255).astype(np.uint8)
    a.tofile(f"{out}/{name}.rgba")
    Image.fromarray(a).save(f"{out}/{name}.png")


def rgba(rgb, alpha=None):
    a = np.full((N, N), 255.0) if alpha is None else alpha
    return np.dstack([rgb, a])


def noise(sigma):
    n = Image.fromarray((rng.random((N, N)) * 255).astype(np.uint8)).filter(ImageFilter.GaussianBlur(sigma))
    a = np.asarray(n, float)
    lo, hi = np.percentile(a, [1, 99])
    return np.clip((a - lo) / max(hi - lo, 1), 0, 1)


def fractal():
    return sum(noise(s) * s for s in (32, 16, 8, 4, 2)) / 62


def text(size, fill, bg, font="/usr/share/fonts/truetype/lato/Lato-Medium.ttf"):
    im = Image.new("RGB", (N, N), bg)
    d = ImageDraw.Draw(im)
    f = ImageFont.truetype(font, size)
    y = 4
    words = "Quick brown fox jumps over 0123456789 the lazy dog. Zwölf Boxkämpfer jagen Viktor & quer!"
    k = 0
    while y < N:
        d.text((4 - 37 * k, y), words * 3, font=f, fill=fill)
        y += int(size * 1.25)
        k += 1
    return np.asarray(im, float)


def normals(h, strength):
    gy, gx = np.gradient(h)
    n = np.dstack([-gx * strength, -gy * strength, np.ones_like(h)])
    n /= np.linalg.norm(n, axis=2, keepdims=True)
    return n * 127.5 + 127.5


photos = []
for i, p in enumerate(sys.argv[2:]):
    im = Image.open(p).convert("RGB")
    s = max(N / min(im.size), min(1.0, 1100 / min(im.size)))
    im = im.resize((round(im.width * s), round(im.height * s)), Image.LANCZOS)
    x, y = (im.width - N) // 2, (im.height - N) // 2
    a = np.asarray(im.crop((x, y, x + N, y + N)), float)
    photos.append(a)
    save(f"photo_{i}", rgba(a))

save("grad_sky", rgba(np.dstack([30 + 90 * yy, 60 + 110 * yy, 140 + 100 * yy ** 0.7])))
save("grad_night", rgba(np.dstack([4 + 18 * yy, 6 + 22 * yy * xx, 14 + 40 * yy])))
save("grad_hue", rgba(np.dstack([127 + 127 * np.sin(6.28 * (xx + p / 3)) * (0.3 + 0.7 * yy) for p in range(3)])))
save("text_small", rgba(text(13, (240, 240, 240), (30, 40, 90))))
save("text_big", rgba(text(40, (250, 210, 40), (150, 20, 30))))
save("text_dark", rgba(text(18, (0, 0, 0), (205, 170, 120))))

r = np.hypot(xx - 0.5, yy - 0.5)
save("alpha_smoke", rgba(photos[0] * 0.3 + 150, 255 * fractal()))
save("alpha_glow", rgba(np.dstack([255 - 40 * r, 200 - 120 * r, 90 + 0 * r]), 255 * np.clip(1 - 2 * r, 0, 1) ** 2))
save("alpha_photo", rgba(photos[1 % len(photos)], 255 * np.clip(noise(6) * 1.6 - 0.3, 0, 1)))
save("cut_leaves", rgba(photos[2 % len(photos)], 255 * np.clip((noise(3) - 0.5) * 12 + 0.5, 0, 1)))
save("cut_grid", rgba(photos[3 % len(photos)], 255 * ((np.mgrid[0:N, 0:N].sum(0) % 11 < 4) | (np.mgrid[0:N, 0:N][0] % 17 < 5))))
ta = text(26, (255, 255, 255), (0, 0, 0))[:, :, 0]
save("cut_text", rgba(np.dstack([0 * ta + 235, 0 * ta + 235, 0 * ta + 225]), ta))

save("norm_photo", rgba(normals(photos[0].mean(2), 0.03)))
save("norm_bumps", rgba(normals(noise(5), 14)))
save("norm_fine", rgba(normals(noise(1), 0.8)))
save("norm_soft", rgba(normals(noise(28), 9)))
z = np.sqrt(np.clip(0.25 - r * r, 0, 1))
sph = np.dstack([(xx - 0.5) * 255 + 127.5, (yy - 0.5) * 255 + 127.5, z * 255 + 127.5])
save("norm_sphere", rgba(np.where(r[..., None] < 0.49, sph, [127.5, 127.5, 255])))


def grey(v):
    return rgba(np.dstack([v, v, v]))


save("mask_soft", grey(255 * np.clip((noise(8) - 0.5) * 4 + 0.5, 0, 1)))
save("mask_edge", grey(255 * np.clip((noise(6) - 0.5) * 30 + 0.5, 0, 1)))
save("mask_text", grey(ta))
save("mask_holes", grey(np.where(noise(4) > 0.62, 0, 90 + 60 * noise(12))))
save("mask_both", grey(np.where(noise(4) > 0.66, 0, np.where(noise(5) > 0.66, 255, 90 + 60 * noise(12)))))
save("mask_ao", grey(255 * np.clip(0.35 + fractal() * 0.9, 0, 1)))


def hdr(name, a):
    a = np.dstack([a, np.ones((N, N))]).astype(np.float32)
    a.tofile(f"{out}/hdr_{name}.rgbaf")
    t = np.clip(a[..., :3] / (1 + a[..., :3]), 0, 1) ** (1 / 2.2) * 255
    Image.fromarray(t.astype(np.uint8)).save(f"{out}/hdr_{name}.png")


for i in (0, 1, 3, 5, 7):
    if i < len(photos):
        l = (photos[i] / 255) ** 2.2
        hdr(f"photo_{i}", l * 2 + 40 * np.clip(l.mean(2, keepdims=True) - 0.6, 0, 1) ** 2)
sun = 900 * np.exp(-((xx - 0.6) ** 2 + (yy - 0.3) ** 2) * 900) + 6 * np.exp(-((xx - 0.6) ** 2 + (yy - 0.3) ** 2) * 20)
hdr("sky", np.dstack([0.2 + 0.5 * yy, 0.35 + 0.5 * yy, 0.9 + 0.2 * yy]) + sun[..., None] * [1, 0.85, 0.6])
hdr("dark", (photos[4 % len(photos)] / 255) ** 2.2 * 0.02)
hdr("lamps", np.exp(noise(6) * 9 - 5)[..., None] * np.dstack([0.4 + noise(9), 0.4 + noise(11), 0.4 + noise(13)]))
hdr("text", text(24, (255, 255, 255), (0, 0, 0)) / 255 * [12, 6, 1.5] + [0.02, 0.05, 0.3])
# coloured light: one or two channels bright, the others up to 1000 times darker
rng = np.random.default_rng(1)  # the same, whatever comes before
glow = 3 * noise(5) ** 3 + text(40, (255, 255, 255), (0, 0, 0))[:, :, 0] / 255 * 4
hue = np.dstack([np.clip(np.abs((noise(40) * 1.5 + p / 3) % 1 * 6 - 3) - 1, 0, 1) for p in range(3)])
hdr("neon", (0.003 + glow)[..., None] * (hue + 0.001 + 0.004 * noise(3)[..., None]) + 0.002 * noise(2)[..., None])
