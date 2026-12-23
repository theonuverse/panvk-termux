#!/bin/sh
# docs/BCN-2X.md, step 3: compiles the driver's transcoder shaders as build/mesa
# has them (and any SPV files given in EXTRA), takes them and bcn_shader to the
# guest and runs a command line there (cwd: the shaders, blocks in ../blk).
# No driver build is needed. Usage:
#   PW_SSH=<from the owner> tools/bcn-test/shader.sh './bcn_shader Mali time ...'
#   BLK=<directory> block files to take along (once)
set -eu
here=$(cd "$(dirname "$0")" && pwd)
o=${TMPDIR:-/tmp}/bcn_shader.$(id -u)
"$here/shader_spv.sh" "$o"
cp "$here/bcn_shader.c" "$here/bcn_shader.h" ${EXTRA:-} "$o/"
g="$here/../../scripts/phone/guest.sh"
if [ -n "${BLK:-}" ]; then
   tar -C "$BLK" -czf - . | "$g" 'mkdir -p ~/bcn-test/blk && tar -C ~/bcn-test/blk -xzf -' 2>/dev/null
fi
tar -C "$o" -cf - . | "$g" "
mkdir -p ~/bcn-test/shader && cd ~/bcn-test/shader && tar -xf - || exit 1
cmp -s bcn_shader.c built.c && cmp -s bcn_shader.h built.h && [ -x bcn_shader ] ||
   { cc -O2 -fopenmp -Wno-unused-function -o bcn_shader bcn_shader.c -lvulkan && cp bcn_shader.c built.c && cp bcn_shader.h built.h; }
export VK_DRIVER_FILES=${ICD:-\$HOME/.local/share/pave-dev/icd-rel.json}
$*
" 2>&1 | grep -v 'no-kill-on-exit'
