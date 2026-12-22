#!/bin/sh
# Copy the geometry shader tests to the guest, build them there and run one
# on the dev driver (ICD=installed: on the installed one). Usage:
#   PW_SSH=<from the owner> tools/gs-test/run.sh bench [gs_bench arguments]
#   PW_SSH=<from the owner> tools/gs-test/run.sh check [seed]
#   PW_SSH=<from the owner> tools/gs-test/run.sh raster [seed]
set -eu
root=$(cd "$(dirname "$0")/../.." && pwd)
what=${1:-check}
[ $# -gt 0 ] && shift
icd='export VK_DRIVER_FILES=$HOME/.local/share/pave-dev/icd.json;'
[ "${ICD:-dev}" = installed ] && icd=
tar -C "$root/tools/gs-test" -cf - gs_bench.c gs_bench.vert gs_bench.geom gs_bench.frag gs_check.c gs_check.vert gs_check.geom \
   gs_raster.c gs_raster.vert gs_raster.geom gs_raster.frag |
   "$root/scripts/phone/guest.sh" "mkdir -p ~/gs-test && tar -C ~/gs-test -xf -"
exec "$root/scripts/phone/guest.sh" "cd ~/gs-test && g() { glslangValidator -V --quiet \"\$@\"; } &&
   for s in vert geom frag; do g --vn gs_bench_\$s -o gs_bench_\$s.h gs_bench.\$s || exit 1; done &&
   g --target-env vulkan1.3 --vn gs_check_vert -o gs_check_vert.h gs_check.vert &&
   for p in points lines triangles lines_adjacency triangles_adjacency; do
      g -DIN_PRIM=\$p --vn gs_check_\$p -o gs_check_\$p.h gs_check.geom &&
      g -DIN_PRIM=\$p -DDYN --vn gs_check_\${p}_dyn -o gs_check_\${p}_dyn.h gs_check.geom || exit 1; done &&
   g --vn gs_raster_vert -o gs_raster_vert.h gs_raster.vert && g --vn gs_raster_frag -o gs_raster_frag.h gs_raster.frag &&
   for i in points triangles; do for o in points:1 line_strip:2 triangle_strip:3; do
      g -DIN_PRIM=\$i -DOUT_PRIM=\${o%:*} -DVERTS=\${o#*:} --vn gs_raster_\${i}_\${o%:*} -o gs_raster_\${i}_\${o%:*}.h gs_raster.geom &&
      g -DMULTI -DIN_PRIM=\$i -DOUT_PRIM=\${o%:*} -DVERTS=\${o#*:} --vn gs_raster_\${i}_\${o%:*}_multi -o gs_raster_\${i}_\${o%:*}_multi.h gs_raster.geom || exit 1; done; done &&
   cc -O2 -Wall -o gs_raster gs_raster.c -lvulkan &&
   cc -O2 -Wall -o gs_bench gs_bench.c -lvulkan && cc -O2 -Wall -o gs_check gs_check.c -lvulkan &&
   $icd ${GS_CHECK_DUMP:+GS_CHECK_DUMP=1} ./gs_$what $*"
