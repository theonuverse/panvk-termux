#!/usr/bin/env python3
# D-0015: proves the multiply-shift constants of the BCn shaders exact.
#
# bcn_rgtc.h and bcn_s3tc.comp compute round(n * out / div), ties up, for
# every numerator n a block can give, as (n * K + 2^(S-1)) >> S with a 32-bit
# product: on Mali an integer division by a constant is a long special-function
# sequence, a multiply is one instruction. This script checks every n of
# every case and prints the constants; it fails if a constant in the shaders
# (CASES below, copied from them) is not exact. It also checks bcn_bptc.h's
# formula for the BPTC interpolation weights against the spec's tables.
from fractions import Fraction

# name, out, div, n max, K, S: as in the shaders
CASES = [
    ("rgtc unorm8 /5", 255, 1275, 1275, 819, 12),
    ("rgtc unorm8 /7", 255, 1785, 1785, 585, 12),
    ("rgtc unorm16 /5", 65535, 1275, 1275, 421069, 13),
    ("rgtc unorm16 /7", 65535, 1785, 1785, 601527, 14),
    ("rgtc snorm16 /1", 32767, 127, 127, 33025, 7),
    ("rgtc snorm16 /5", 32767, 635, 635, 6605, 7),
    ("rgtc snorm16 /7", 32767, 889, 889, 4831087, 17),
    ("s3tc 5-bit /1", 255, 31, 31, 1053, 7),
    ("s3tc 5-bit /2", 255, 62, 62, 1053, 8),
    ("s3tc 5-bit /3", 255, 93, 93, 11231, 12),
    ("s3tc 6-bit /1", 255, 63, 63, 4145, 10),
    ("s3tc 6-bit /2", 255, 126, 126, 4145, 11),
    ("s3tc 6-bit /3", 255, 189, 189, 11053, 13),
]


def round_half_up(x):
    return (2 * x.numerator + x.denominator) // (2 * x.denominator)


ok = True
for name, out, div, nmax, k, s in CASES:
    bad = [n for n in range(nmax + 1)
           if (n * k + (1 << (s - 1))) >> s != round_half_up(Fraction(n * out, div))]
    big = nmax * k + (1 << (s - 1)) >= 1 << 32
    print("%-18s K %8d S %2d: %s" % (name, k, s, "overflow" if big else "%d wrong" % len(bad) if bad else "exact"))
    ok = ok and not bad and not big


# bcn_rgtc_palette() as it runs, in 32-bit words, for every pair of ends:
# the values from 2 on are one addition apart, the ends of the unsigned and the
# 8-bit kinds a multiplication (65535 = 257 * 255).
def signed32(x):
    x &= 0xffffffff
    return x - (1 << 32) if x >> 31 else x


def palette(raw0, raw1, signed, bits):
    mask = (1 << bits) - 1
    e0, e1 = (max(raw0, -127), max(raw1, -127)) if signed else (raw0, raw1)
    k1, k5, k7, s5, s7 = ((1, 819, 585, 12, 12) if bits == 8 else (33025, 6605, 4831087, 7, 17) if signed
                          else (257, 421069, 601527, 13, 14))
    eight = raw0 > raw1
    ck, cs = (k7, s7) if eight else (k5, s5)
    num, step = e0 * (7 if eight else 5), e1 - e0
    if signed and bits == 16:
        def one(n, k, s):
            q = ((abs(n) * k + (1 << (s - 1))) & 0xffffffff) >> s
            return (-q if n < 0 else q) & mask
        v = [one(e0, k1, 7), one(e1, k1, 7)] + [one(num + step * i, ck, cs) for i in range(1, 7)]
    else:
        at, by = num * ck + (1 << (cs - 1)), step * ck
        v = [e0 * k1 & mask, e1 * k1 & mask] + [signed32(at + by * i) >> cs & mask for i in range(1, 7)]
    if not eight:
        v[6:] = [-(mask >> 1) & mask, mask >> 1] if signed else [0, mask]
    return v


def spec(raw0, raw1, signed, bits):
    top = 127 if signed else 255
    out = (1 << (bits - 1)) - 1 if signed else (1 << bits) - 1
    e0, e1 = Fraction(max(raw0, -top), top), Fraction(max(raw1, -top), top)
    v = [e0, e1]
    if raw0 > raw1:
        v += [((7 - i) * e0 + i * e1) / 7 for i in range(1, 7)]
    else:
        v += [((5 - i) * e0 + i * e1) / 5 for i in range(1, 5)] + [Fraction(-1 if signed else 0), Fraction(1)]
    return [(round_half_up(x * out) if x >= 0 else -round_half_up(-x * out)) & ((1 << bits) - 1) for x in v]


for signed in (False, True):
    for bits in (8, 16):
        ends = range(-128, 128) if signed else range(256)
        wrong = sum(palette(a, b, signed, bits) != spec(a, b, signed, bits) for a in ends for b in ends)
        print("rgtc palette %snorm%-2d every pair of ends: %s" % ("s" if signed else "u", bits, "%d wrong" % wrong if wrong else "exact"))
        ok = ok and not wrong
# BPTC interpolation weights (bcn_bptc.h): (i * 4095 / (2^b - 1) + 32) >> 6
WEIGHTS = {2: [0, 21, 43, 64], 3: [0, 9, 18, 27, 37, 46, 55, 64],
           4: [0, 4, 9, 13, 17, 21, 26, 30, 34, 38, 43, 47, 51, 55, 60, 64]}
for b, table in WEIGHTS.items():
    k = 4095 // ((1 << b) - 1)
    got = [(i * k + 32) >> 6 for i in range(1 << b)]
    good = got == table and k * ((1 << b) - 1) == 4095
    print("bptc weights %d-bit K %4d: %s" % (b, k, "exact" if good else "wrong"))
    ok = ok and good
raise SystemExit(0 if ok else 1)
