#!/bin/sh
# Copy the tests to the guest, build one there and run it on the dev driver
# (ICD=installed: on the installed one; ICD=<file>: on that one).
#   PW_SSH=<from the owner> tools/gfx-test/run.sh <vs|gs|tess|depth|bias|event|fence|view|vport|x11> [options] [filter ...]
# x11 runs under kwin.sh, a KWin without a screen, with its Xwayland.
# SHOW=<n>: lines of output, default 100. ENV="VAR=value ...": for the test.
set -eu
root=$(cd "$(dirname "$0")/../.." && pwd)
case ${ICD:-dev} in
dev) icd='$HOME/.local/share/pave-dev/icd.json' ;;
installed) icd=/usr/share/vulkan/icd.d/pave_panvk.aarch64.json ;;
*) icd=$ICD ;;
esac
t=$1
shift
run=
# X=:9 uses the X server that runs there, e.g. Termux:X11
[ $t != x11 ] || if [ -n "${X:-}" ]; then run="DISPLAY=$X "; else run="./kwin.sh \${TIMEOUT:-100} "; fi
cd "$root/tools/gfx-test"
tar -cf - build.sh kwin.sh vkt.h ${t}_*.[!h]* | "$root/scripts/phone/guest.sh" "
mkdir -p ~/gfx-test && cd ~/gfx-test && new=\$(mktemp -d new.$t.XXXXXX) && tar -C \$new -xmf - &&
cat \$new/* | sha1sum >\$new/sum || exit 1
# Several runs can start at once: one of them builds
exec 9>lock.$t && flock 9
if ! cmp -s \$new/sum built.$t.sum; then
    cp \$new/*.* . && CC=/usr/bin/gcc ./build.sh $t || exit 1
    cp \$new/sum built.$t.sum
fi
rm -rf \$new; exec 9>&-
export VK_DRIVER_FILES=$icd ${ENV:-}
s=\$(date +%s)
$run./${t}_test $* 2>&1 | grep -v 'not a conformant' | tail -${SHOW:-100}
echo \"\$((\$(date +%s) - s)) s\"" 2>&1 | grep -v no-kill
