#!/bin/sh
# D-0015 test: copy bcn_test.c to the guest, build it there against the
# guest's Mesa tree (~/src/mesa, after scripts/driver/phone-sync.sh) and the
# SPIR-V headers of ~/build/mesa-dev, then run it on lavapipe and on PanVK.
# D-0016 test (bcn_upload.c): BC images through PanVK's emulation, uploads,
# partial updates, copies, sampled views, blits; built here too.
# Usage: PW_SSH=<from the owner> tools/bcn-test/run.sh [lvp|panvk|bench ...]
#   upload-lvp, upload-panvk: bcn_upload on lavapipe (approx: its S3TC and
#     RGTC decoders are 8-bit) and on PanVK (exact)
#   upload-bench: copy-into-BC timing against the copy of the blocks alone
#   bench: the timing run on PanVK (bcn_test Mali bench), random blocks
#   uniform: the same with every BC6H/BC7 block in one mode
#   coop: BC7's per-texel slot is bc7_coop.comp (research): test, bench,
#     uniform, on PanVK only (it needs a 16-wide subgroup to be one block)
#   none: build only
set -eu
root=$(cd "$(dirname "$0")/../.." && pwd)
devices=${*:-lvp panvk}
"$root/scripts/phone/guest.sh" 'mkdir -p ~/bcn-test && cat >~/bcn-test/bcn_test.c' <"$root/tools/bcn-test/bcn_test.c"
"$root/scripts/phone/guest.sh" 'cat >~/bcn-test/bcn_floor.comp' <"$root/tools/bcn-test/bcn_floor.comp"
"$root/scripts/phone/guest.sh" 'cat >~/bcn-test/bc7_coop.comp' <"$root/tools/bcn-test/bc7_coop.comp"
"$root/scripts/phone/guest.sh" 'cat >~/bcn-test/bcn_ref.h' <"$root/tools/bcn-test/bcn_ref.h"
"$root/scripts/phone/guest.sh" 'cat >~/bcn-test/bcn_upload.c' <"$root/tools/bcn-test/bcn_upload.c"
"$root/scripts/phone/guest.sh" 'cat >~/bcn-test/bcn_upload_read.comp' <"$root/tools/bcn-test/bcn_upload_read.comp"
"$root/scripts/phone/guest.sh" "
set -e
b=\$HOME/build/mesa-dev s=\$HOME/src/mesa
ninja -C \$b src/vulkan/runtime/libvulkan_runtime.a src/util/libmesa_util.a >/dev/null
# the -I and -D flags Mesa compiles its BPTC decoder with
flags=\$(python3 -c 'import json,shlex,sys
for e in json.load(open(sys.argv[1])):
    if e[\"file\"].endswith(\"u_format_bptc.c\"):
        print(\" \".join(a for a in shlex.split(e[\"command\"]) if a[:2] in (\"-I\",\"-D\")))
        break' \$b/compile_commands.json)
# every layout of bcn_common.h (BCN_TEXELS 1, 4, 8, 16), next to the Mesa
# build's choice per shader, so the test checks them all and the benchmark
# compares them
inc=\"-I\$s/src/vulkan/runtime/bcn -I\$b/src/vulkan/runtime/bcn\"
for f in rgba8ui r16ui rg16ui rgba16ui; do
   for t in 16 1 4 8; do
      glslangValidator -V -S comp --quiet --vn bcn_floor_\${f}_t\${t}_spv -DBCN_OUT_FORMAT=\$f -DBCN_TEXELS=\$t \$inc \
         -o ~/bcn-test/bcn_floor_\${f}_t\${t}_spv.h ~/bcn-test/bcn_floor.comp
   done
done
for v in s3tc:bcn_s3tc.comp: rgtc1:bcn_rgtc.comp: rgtc2:bcn_rgtc.comp:-DBCN_RGTC_DUAL bc6:bcn_bc6.comp: bc7:bcn_bc7.comp:; do
   n=\${v%%:*} r=\${v#*:} src=\${r%%:*} def=\${r#*:}
   for d in 2d 3d; do
      dd=; [ \$d = 3d ] && dd=-DBCN_3D
      for t in 1 4 8 16; do
         glslangValidator -V -S comp --quiet --vn bcn_\${n}_\${d}_t\${t}_spv -DBCN_TEXELS=\$t \$def \$dd \$inc \
            -o ~/bcn-test/bcn_\${n}_\${d}_t\${t}_spv.h \$s/src/vulkan/runtime/bcn/\$src
      done
   done
done
for d in 2d 3d; do
   dd=; [ \$d = 3d ] && dd=-DBCN_3D
   glslangValidator -V -S comp --quiet --target-env vulkan1.1 --vn bc7_coop_\${d}_spv \$dd \$inc \
      -o ~/bcn-test/bc7_coop_\${d}_spv.h ~/bcn-test/bc7_coop.comp
done
glslangValidator -V -S comp --quiet --vn bcn_upload_read_2d_spv -o ~/bcn-test/bcn_upload_read_2d_spv.h ~/bcn-test/bcn_upload_read.comp
glslangValidator -V -S comp --quiet --vn bcn_upload_read_3d_spv -DREAD_3D -o ~/bcn-test/bcn_upload_read_3d_spv.h ~/bcn-test/bcn_upload_read.comp
cd \$b && cc -O2 -std=gnu11 -o ~/bcn-test/bcn_test ~/bcn-test/bcn_test.c \$flags -I\$b/src/vulkan/runtime/bcn -I\$HOME/bcn-test \
   \$b/src/util/libmesa_util.a -lvulkan -lm -lpthread -lz -lzstd -ldl
cc -O2 -std=gnu11 -o ~/bcn-test/bcn_upload ~/bcn-test/bcn_upload.c \$flags -I\$HOME/bcn-test \
   \$b/src/util/libmesa_util.a -lvulkan -lm -lpthread -lz -lzstd -ldl
cd ~/bcn-test
for d in $devices; do
   case \$d in
   lvp) VK_DRIVER_FILES=/usr/share/vulkan/icd.d/lvp_icd.aarch64.json ./bcn_test llvmpipe ;;
   panvk) VK_DRIVER_FILES=\$HOME/.local/share/pave-dev/icd.json ./bcn_test Mali ;;
   bench) VK_DRIVER_FILES=\$HOME/.local/share/pave-dev/icd.json ./bcn_test Mali bench ;;
   upload-lvp) VK_DRIVER_FILES=/usr/share/vulkan/icd.d/lvp_icd.aarch64.json ./bcn_upload llvmpipe approx ;;
   upload-panvk) VK_DRIVER_FILES=\$HOME/.local/share/pave-dev/icd.json ./bcn_upload Mali ;;
   upload-bench) VK_DRIVER_FILES=\$HOME/.local/share/pave-dev/icd.json ./bcn_upload Mali bench &&
      panvk_bcn_emulation=false VK_DRIVER_FILES=\$HOME/.local/share/pave-dev/icd.json ./bcn_upload Mali bench ;;
   uniform) VK_DRIVER_FILES=\$HOME/.local/share/pave-dev/icd.json ./bcn_test Mali bench uniform ;;
   coop) VK_DRIVER_FILES=\$HOME/.local/share/pave-dev/icd.json ./bcn_test Mali coop &&
      VK_DRIVER_FILES=\$HOME/.local/share/pave-dev/icd.json ./bcn_test Mali bench coop &&
      VK_DRIVER_FILES=\$HOME/.local/share/pave-dev/icd.json ./bcn_test Mali bench uniform coop ;;
   esac || echo \"exit \$? on \$d\"
done
"
