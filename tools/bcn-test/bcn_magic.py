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
    ("rgtc unorm8 /1", 255, 255, 255, 2, 1),
    ("rgtc unorm8 /5", 255, 1275, 1275, 819, 12),
    ("rgtc unorm8 /7", 255, 1785, 1785, 585, 12),
    ("rgtc unorm16 /1", 65535, 255, 255, 514, 1),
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
