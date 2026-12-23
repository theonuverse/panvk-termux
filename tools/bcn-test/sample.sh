#!/bin/sh
# Builds bcn_sample.c in the guest and runs a command line there. Usage:
#   PW_SSH=<from the owner> tools/bcn-test/sample.sh 'ANISO=1 ./bcn_sample Mali BC3'
#   ICD=<file> the driver (default: the release build)
set -eu
here=$(cd "$(dirname "$0")" && pwd)
tar -C "$here" -cf - bcn_sample.c bcn_sample.comp bcn_shader.h | "$here/../../scripts/phone/guest.sh" "
mkdir -p ~/bcn-test/sample && cd ~/bcn-test/sample && tar -xf - || exit 1
glslangValidator -V --target-env vulkan1.3 --quiet --vn bcn_sample_spv -o bcn_sample_spv.h bcn_sample.comp && cc -O2 -o bcn_sample bcn_sample.c -lvulkan || exit 1
export VK_DRIVER_FILES=${ICD:-\$HOME/.local/share/pave-dev/icd-rel.json}
$*
" 2>&1 | grep -v 'no-kill-on-exit\|WARNING: panvk'
