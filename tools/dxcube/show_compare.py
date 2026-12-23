#!/usr/bin/env python3
"""Compares what `dxbc11 show` wrote for the same .dds files with several drivers.

   show_compare.py <dir> table            PSNR per texture and per format
   show_compare.py <dir> sheet <out.png> <texture>...   the worst 64x64 texels of each, enlarged

<dir>/dds/<format>.<texture>.dds are the files, in the order of the names given to
dxbc11; <dir>/exact, <dir>/old and <dir>/new hold its output (0.rgba, 1.rgba, ...).
"""
import collections, glob, os, sys
import numpy as np
from PIL import Image, ImageDraw, ImageFont

D = sys.argv[1]
names = sorted(os.path.basename(p)[:-4] for p in glob.glob(D + '/dds/*.dds'))
CHANNELS = {'bc4': [0], 'bc5': [0, 1], 'bc6': [0, 1, 2]}
C, Z = 64, 5


def load(way, i):
    d = np.fromfile(f'{D}/{way}/{i}.rgba', np.uint8)
    w, h = np.frombuffer(d[:8].tobytes(), np.uint32)
    return d[8:8 + w * h * 4].reshape(h, w, 4).astype(int)


def psnr(a, b, ch):
    m = ((a[..., ch] - b[..., ch]) ** 2).mean()
    return 99.0 if m == 0 else 10 * np.log10(65025 / m)


def table():
    r = collections.defaultdict(list)
    for i, n in enumerate(names):
        e = load('exact', i)
        f = n.split('.')[0]
        ch = CHANNELS.get(f, [0, 1, 2, 3])
        t = [load(w, i) for w in ('old', 'new')]
        r[f].append((n, [(psnr(e, x, ch), abs(e - x)[..., ch].max()) for x in t]))
        print('%-48s' % n, '   '.join('%5.1f dB, largest %3d' % x for x in r[f][-1][1]))
    for f, l in sorted(r.items()):
        for k, w in enumerate(('old', 'new')):
            p = [x[1][k][0] for x in l]
            print('%s %s: %d textures, mean %.1f, worst %.1f (%s), largest error %d' %
                  (f, w, len(l), np.mean([min(x, 80) for x in p]), min(p), min(l, key=lambda x: x[1][k][0])[0],
                   max(x[1][k][1] for x in l)))


def over_board(t):  # over a checker board, so that alpha shows
    y, x = np.mgrid[:t.shape[0], :t.shape[1]]
    k = np.where(((x // 8 + y // 8) & 1)[..., None] == 0, 235, 170)
    a = t[..., 3:4] / 255
    return (t[..., :3] * a + k * (1 - a)).round().astype(np.uint8)


def worst(e, t):
    d = ((e - t) ** 2).sum(-1).astype(float)
    if min(d.shape) <= C:
        return 0, 0
    i = np.pad(d.cumsum(0).cumsum(1), ((1, 0), (1, 0)))
    s = (i[C:, C:] - i[:-C, C:] - i[C:, :-C] + i[:-C, :-C])[::4, ::4]
    y, x = np.unravel_index(s.argmax(), s.shape)
    return y * 4, x * 4


def sheet(out, which):
    font, w, pad = ImageFont.load_default(size=17), C * Z, 8
    img = Image.new('RGB', (4 * (w + pad) + pad, len(which) * (w + 46) + 34), (24, 24, 24))
    d = ImageDraw.Draw(img)
    for c, t in enumerate(('exakt', 'Sparmodus bisher', 'Sparmodus neu', 'Fehler neu, 8-fach')):
        d.text((pad + c * (w + pad), 8), t, (255, 255, 255), font=font)
    for r, n in enumerate(which):
        e, o, t = (load(v, names.index(n)) for v in ('exact', 'old', 'new'))
        y, x = worst(e, t)
        top = 34 + r * (w + 46)
        e, o, t = (v[y:y + C, x:x + C] for v in (e, o, t))
        err = np.clip(abs(e - t) * 8, 0, 255)
        err = np.maximum(err[..., :3], err[..., 3:4]).astype(np.uint8)
        for c, a in enumerate((over_board(e), over_board(o), over_board(t), err)):
            img.paste(Image.fromarray(a).resize((a.shape[1] * Z, a.shape[0] * Z), 0), (pad + c * (w + pad), top))
        d.text((pad, top + w + 4), n, (220, 220, 120), font=font)
    img.save(out)


if sys.argv[2] == 'table':
    table()
else:
    sheet(sys.argv[3], sys.argv[4:])
