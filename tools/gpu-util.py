#!/usr/bin/env python3
"""GPU clock and activity from a Perfetto trace taken on the phone (see docs/PERFORMANCE.md, "GPU utilisation").
usage: gpu-util.py trace.pftrace   (pip install perfetto)"""
import sys
from perfetto.trace_processor import TraceProcessor

tp = TraceProcessor(trace=sys.argv[1])
f = list(tp.query("select c.ts,c.value from counter c join track t on t.id=c.track_id where t.name='gpufreq' order by c.ts"))
h = {}
for a, b in zip(f, f[1:]):
    h[a.value] = h.get(a.value, 0) + (b.ts - a.ts)
tot = sum(h.values())
print(f"GPU clock: average {sum(k * v for k, v in h.items()) / tot / 1000:.0f} MHz, {100 * h.get(max(h), 0) / tot:.0f} % of the time at {max(h) / 1000:.0f} MHz")
s = list(tp.query("select ts,dur from slice join track on track.id=slice.track_id where track.type='android_gpu_work_period' order by ts"))
if s:
    span = s[-1].ts + s[-1].dur - s[0].ts
    print(f"gpu_work_period: {100 * sum(r.dur for r in s) / span:.1f} % active over {span / 1e9:.1f} s ({len(s)} slices)")
