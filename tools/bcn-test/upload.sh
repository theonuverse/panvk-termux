#!/bin/sh
# Builds bcn_upload.c in the guest (against ~/build/mesa-dev's static libraries,
# which run.sh or a driver build made) and runs a command line there, in
# ~/bcn-test. Usage:
#   PW_SSH=<from the owner> tools/bcn-test/upload.sh './bcn_upload Mali exact'
#   ICD=<file> the driver (default: the release build)
set -eu
here=$(cd "$(dirname "$0")" && pwd)
tar -C "$here" -cf - bcn_upload.c bcn_upload_read.comp bcn_ref.h bcn_lowmem_ref.h |
   "$here/../../scripts/phone/guest.sh" "
cd ~/bcn-test && tar -xf - || exit 1
if ! cmp -s bcn_upload.c upload.built; then
   glslangValidator -V -S comp --quiet --vn bcn_upload_read_2d_spv -o bcn_upload_read_2d_spv.h bcn_upload_read.comp
   glslangValidator -V -S comp --quiet --vn bcn_upload_read_3d_spv -DREAD_3D -o bcn_upload_read_3d_spv.h bcn_upload_read.comp
   bash build-upload.sh && cp bcn_upload.c upload.built || exit 1
fi
export VK_DRIVER_FILES=${ICD:-\$HOME/.local/share/pave-dev/icd-rel.json}
$*
" 2>&1 | grep -v 'no-kill-on-exit\|WARNING: panvk'
