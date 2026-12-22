#!/bin/sh
# docs/BCN-2X.md: builds bcn_blocks.c in the guest (needs no Mesa tree) and
# runs it there with the given arguments on the release build of the driver.
# Usage: PW_SSH=<from the owner> tools/bcn-test/blocks.sh spare [blocks]
#   ICD=<file> another driver (default ~/.local/share/pave-dev/icd-rel.json)
set -eu
root=$(cd "$(dirname "$0")/../.." && pwd)
g="$root/scripts/phone/guest.sh"
tar -C "$root/tools/bcn-test" -cf - astc4x4.h bcn_blocks.c bcn_blocks_cmp.comp bcn_blocks_fetch.comp |
   "$g" 'mkdir -p ~/bcn-test/blocks && tar -C ~/bcn-test/blocks -xf -'
exec "$g" "
set -e
cd ~/bcn-test/blocks
for s in cmp fetch; do
   glslangValidator -V -S comp --quiet --vn bcn_blocks_\${s}_spv -o bcn_blocks_\${s}_spv.h bcn_blocks_\$s.comp
done
cc -O2 -Wall -Wno-unused-function -o bcn_blocks bcn_blocks.c -lvulkan -lm
VK_DRIVER_FILES=${ICD:-\$HOME/.local/share/pave-dev/icd-rel.json} ./bcn_blocks Mali $*
"
