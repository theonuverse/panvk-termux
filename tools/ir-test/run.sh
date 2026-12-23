#!/bin/sh
# Copy the incremental rendering test to the guest, build it there and run it on the dev driver
# (ICD=installed: on the installed one; ICD=<file>: on that one), in four parts at a time.
#   PW_SSH=<from the owner> tools/ir-test/run.sh [-v] [-n quads] [-c chunks] [-s loops] [-r repeats] [filter ...]
# PARTS=<n>: how many at a time (one at a time uses the GPU). SHOW=<n>: lines of output, default 150.
# ENV="VAR=value ...": for the test.
# The heaps of 2 and 3 chunks can lose the device while the driver is broken: ask the owner first.
set -eu
root=$(cd "$(dirname "$0")/../.." && pwd)
case ${ICD:-dev} in
dev) icd='$HOME/.local/share/pave-dev/icd.json' ;;
installed) icd=/usr/share/vulkan/icd.d/pave_panvk.aarch64.json ;;
*) icd=$ICD ;;
esac
cd "$root/tools/ir-test"
tar -cf - build.sh ir_test.c ir_cases.h *.glsl *.vert *.geom *.frag *.comp | "$root/scripts/phone/guest.sh" "
mkdir -p ~/ir-test && cd ~/ir-test && rm -rf new && mkdir new && tar -C new -xmf - &&
cat new/* | sha1sum >new.sum
if ! cmp -s new.sum built.sum; then
    cp new/* . && CC=/usr/bin/gcc ./build.sh 2>&1 | grep -E 'error|warning: [^a]' -A3
    [ \${PIPESTATUS[0]} = 0 ] && mv new.sum built.sum || exit 1
fi
export VK_DRIVER_FILES=$icd ${ENV:-}
s=\$(date +%s)
for p in \$(seq 0 \$((${PARTS:-4} - 1))); do ./ir_test -p \$p/${PARTS:-4} $* >out.\$p 2>&1 & done
wait
grep -hvE '^part |not a conformant' out.[0-9]* | head -${SHOW:-150}
cat out.[0-9]* | awk '/^part /{r+=\$3; w+=\$5; n+=\$7; d+=\$10; u+=\$12} END{printf \"%d right, %d wrong, %d not split, %d died, %d not supported\", r, w, n, d, u}'
echo \", \$((\$(date +%s) - s)) s\"
rm -f out.[0-9]*" 2>&1 | grep -v no-kill
