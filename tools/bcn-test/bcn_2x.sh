#!/bin/sh
# docs/BCN-2X.md, step 2: builds bcn_2x.c on the PC (against build/mesa's
# headers) and runs it. Usage: tools/bcn-test/bcn_2x.sh <arguments of bcn_2x>
set -eu
here=$(cd "$(dirname "$0")" && pwd)
mesa="$here/../../build/mesa"
o=${TMPDIR:-/tmp}/bcn_2x.$(id -u)
mkdir -p "$o"
gcc -O3 -march=native -fopenmp -Wall -Wno-unused-function -Wno-unused-variable -DHAVE_ENDIAN_H -DHAVE_PTHREAD -DUTIL_ARCH_LITTLE_ENDIAN=1 -DUTIL_ARCH_BIG_ENDIAN=0 -D_GNU_SOURCE \
   -I"$mesa/src" -I"$mesa/include" -I"$here" -o "$o/bcn_2x.new" "$here/bcn_2x.c" "$mesa/src/util/half_float.c" "$mesa/src/util/softfloat.c" -lvulkan -lm
mv "$o/bcn_2x.new" "$o/bcn_2x"
exec "$o/bcn_2x" "$@"
