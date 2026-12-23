#!/bin/sh
# The driver's transcoder shaders (build/mesa, one invocation per block) as
# SPIR-V files in a directory: blocks from memory, 2D arrays, as the driver
# builds them. Usage: tools/bcn-test/shader_spv.sh <directory>
set -eu
here=$(cd "$(dirname "$0")" && pwd)
src="$here/../../build/mesa/src/vulkan/runtime/bcn"
o=$1
mkdir -p "$o/inc"
python3 "$src/bcn_astc_tables.py" "$o/inc/bcn_astc_tables.h"
python3 "$src/bcn_bptc_tables.py" "$src/../../../util/format/texcompress_bptc_tmp.h" "$o/inc/bcn_bptc_tables.h"
c() {
   out=$1 in=$2
   shift 2
   [ -f "$src/$in" ] || return 0
   glslangValidator -V --target-env vulkan1.1 -S comp --quiet -I"$o/inc" -I"$src" "$@" -o "$o/$out.spv" "$src/$in"
}
c bcn_bc1_astc bcn_bc1_astc.comp -DBCN_BUFFER
c bcn_astc_bc1 bcn_astc_bc1.comp
c bcn_bc4_astc bcn_bc4_astc.comp -DBCN_BUFFER
c bcn_astc_bc4 bcn_astc_bc4.comp
c bcn_eac_r11 bcn_eac.comp -DBCN_BUFFER
c bcn_eac_rg11 bcn_eac.comp -DBCN_BUFFER -DBCN_RGTC_DUAL
c bcn_bc2_astc bcn_bc3_astc.comp -DBCN_BUFFER -DBCN_BC2
c bcn_bc3_astc bcn_bc3_astc.comp -DBCN_BUFFER
c bcn_bc7_astc bcn_bc7_astc.comp -DBCN_BUFFER
c bcn_bc6_astc bcn_bc6_astc.comp -DBCN_BUFFER
