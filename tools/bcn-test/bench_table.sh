#!/bin/sh
# Upload times of every BC format and mode, two drivers in turns on an idle
# phone, as a table: median (least-most) in ms of GPU time for a 2048x2048 image
# with mips. Usage:
#   PW_SSH=<from the owner> tools/bcn-test/bench_table.sh <rounds> <old icd> <new icd>
#   icd: the name of a file ~/.local/share/pave-dev/<icd>.json in the guest
#   SETS="0ad hard"  directories of real blocks in ~/bcn-test/blk; "random" for random ones
#   FMTS=...         formats by the names of bcn_upload
# Trust a difference only when the old driver gives its usual times.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
"$here/upload.sh" "for r in \$(seq $1); do for s in ${SETS:-0ad hard}; do
for f in ${FMTS:-BC1_RGBA_UNORM BC2 BC3 BC4_UNORM BC4_SNORM BC5 BC6H_UFLOAT BC6H_SFLOAT BC7}; do for n in noread read; do for v in $2 $3; do
for m in exact panvk_bcn_pack panvk_bcn_lowmem; do
export BENCH_BLK=blk/\$s; [ \$s = random ] && unset BENCH_BLK
echo \"T \$s \$n \$m \$v \$f \$(env \$m=true VK_DRIVER_FILES=\$HOME/.local/share/pave-dev/\$v.json BENCH_FMT=\$f ./bcn_upload Mali bench \$(echo \$n | sed s/^read//) 2>&1 | grep -o 'copy into BC image [0-9.]*' | grep -o '[0-9.]*\$' | head -1)\"
done; done; done; done; done; done" | python3 -c '
import sys, statistics, collections
d, f = collections.defaultdict(list), []
for l in sys.stdin:
    p = l.split()
    if len(p) == 7 and p[0] == "T":
        d[tuple(p[1:5]), p[5]].append(float(p[6]))
        if p[5] not in f: f.append(p[5])
    elif not l.startswith("T "): sys.stderr.write(l)
for w in dict.fromkeys(k[0] for k in d):
    print(*w)
    for x in f:
        t = d[w, x]
        if t: print("   %-16s %.2f (%.2f-%.2f)" % (x, statistics.median(t), min(t), max(t)))'
