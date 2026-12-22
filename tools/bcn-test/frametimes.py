#!/usr/bin/env python3
"""FPS, 1 % low and p99 from frametime_layer.c's logs.

Usage: frametimes.py <from s> <to s> <log> ...
Only presents between the two times (seconds since the first one) count, so
that every run is compared over the same part of the scene. "hitches" are
frames longer than 50 ms, before the window too (loading).
"""
import sys

t0, t1 = float(sys.argv[1]), float(sys.argv[2])
for path in sys.argv[3:]:
    t = [float(x) for x in open(path) if x.strip()]
    d = [(b - a) * 1e3 for a, b in zip(t, t[1:]) if t0 <= a and b <= t1]
    if len(d) < 10:
        print(f"{path}: {len(d)} frames in the window, log ends at {t[-1] if t else 0:.1f} s")
        continue
    s = sorted(d)
    worst = s[-max(1, len(s) // 100):]
    print(f"{path.rsplit('/', 1)[-1]}: {len(d)} frames, {1e3 * len(d) / sum(d):.1f} fps, "
          f"1 % low {1e3 / (sum(worst) / len(worst)):.1f}, median {s[len(s) // 2]:.2f} ms, "
          f"p99 {s[int(len(s) * .99)]:.2f} ms, max {s[-1]:.1f} ms, "
          f"hitches {sum(x > 50 for x in d)} (whole run {sum((b - a) > .05 for a, b in zip(t, t[1:]))})")
