#!/bin/sh
# D-0015 test: copy bcn_test.c to the guest, build it there against the
# guest's Mesa tree (~/src/mesa, after scripts/driver/phone-sync.sh) and the
# SPIR-V headers of ~/build/mesa-dev, then run it on lavapipe and on PanVK.
# D-0016 test (bcn_upload.c): BC images through PanVK's emulation, uploads,
# partial updates, copies, sampled views, blits; built here too.
# Usage: PW_SSH=<from the owner> tools/bcn-test/run.sh [lvp|panvk|bench ...]
#   upload-lvp, upload-panvk: bcn_upload on lavapipe (approx: its S3TC and
#     RGTC decoders are 8-bit) and on PanVK (exact; also images without
#     TRANSFER_SRC, which do not keep their blocks)
#   upload-quality: PSNR and errors of panvk_bcn_lowmem against the exact
#     decode on the DXT1/DXT5 files in ~/bcn-test/dds (0 A.D.'s, from its
#     public.zip; QUALITY_PIECES=1 uploads them in pieces)
#   upload-lowmem: bcn_upload on PanVK with panvk_bcn_lowmem=true (D-0017)
#   upload-bench: copy-into-BC timing against the copy of the blocks alone
#   upload-bench-lowmem: the same with panvk_bcn_lowmem=true (ASTC, R8/RG8, AFRC at
#     panvk_bcn_afrc_bpp, default 12)
#   bench: the timing run on PanVK (bcn_test Mali bench), random blocks
#   uniform: the same with every BC6H/BC7 block in one mode
#   coop: BC7's per-texel slot is bc7_coop.comp (research): test, bench,
#     uniform, on PanVK only (it needs a 16-wide subgroup to be one block)
#   none: build only
#   psnr: D-0017's quality harness (bcn_psnr.c) on PanVK: the GPU BC1 to
#     ASTC transcoder against its CPU reference, four wallpaper crops
#     (1024x1024) of the guest, random BC1 blocks; built alone
#   transcode: the subgroup probe and the transcoder check, edge sizes too
#     (needs phone-sync.sh first)
#   tcbench: the transcoder's GPU time on 2048x2048 (random, four-colour, two
#     cut-outs) and block histograms; TC_QUALITY=1 adds the PSNR of its output
#   afrc: D-0017's AFRC measurement: the exact BC2/BC3/BC7 decode of the four
#     wallpaper crops rendered into AFRC (PANVK_AFRC_RATE) at 8/12/16 bpp,
#     PSNR, memory, render-pass time (needs phone-sync.sh first)
#   afrc-driver: PanVK's AFRC path (panvk_bcn_lowmem=true, the rate of
#     panvk_bcn_afrc_bpp, default 12) on the same images, crops, partial
#     updates and an sRGB image, against the measurement's renders: the same
#     bytes expected
set -eu
root=$(cd "$(dirname "$0")/../.." && pwd)
devices=${*:-lvp panvk}
if [ "$devices" = psnr ] || [ "$devices" = transcode ] || [ "$devices" = tcbench ] || [ "$devices" = afrc ] || [ "$devices" = afrc-driver ]; then
   for f in bcn_ref.h bcn_lowmem_ref.h bcn_psnr.c bcn_psnr_fetch.comp bcn_psnr_sgprobe.comp \
            bcn_psnr_afrc.vert bcn_psnr_afrc.frag; do
      "$root/scripts/phone/guest.sh" "mkdir -p ~/bcn-test && cat >~/bcn-test/$f" <"$root/tools/bcn-test/$f"
   done
   exec "$root/scripts/phone/guest.sh" "
set -e
b=\$HOME/build/mesa-dev s=\$HOME/src/mesa
ninja -C \$b src/util/libmesa_util.a src/vulkan/runtime/libvulkan_runtime.a >/dev/null
flags=\$(python3 -c 'import json,shlex,sys
for e in json.load(open(sys.argv[1])):
    if e[\"file\"].endswith(\"u_format_bptc.c\"):
        print(\" \".join(a for a in shlex.split(e[\"command\"]) if a[:2] in (\"-I\",\"-D\")))
        break' \$b/compile_commands.json)
cd ~/bcn-test
glslangValidator -V -S comp --quiet --vn bcn_psnr_fetch_spv -o bcn_psnr_fetch_spv.h bcn_psnr_fetch.comp
glslangValidator -V -S comp --quiet -DFETCH_ARRAY --vn bcn_psnr_fetch_arr_spv -o bcn_psnr_fetch_arr_spv.h bcn_psnr_fetch.comp
glslangValidator -V -S comp --quiet -DFETCH_3D --vn bcn_psnr_fetch_3d_spv -o bcn_psnr_fetch_3d_spv.h bcn_psnr_fetch.comp
glslangValidator -V -S comp --quiet --target-env vulkan1.1 --vn bcn_psnr_sgprobe_spv -o bcn_psnr_sgprobe_spv.h bcn_psnr_sgprobe.comp
glslangValidator -V --quiet --vn bcn_psnr_afrc_vert_spv -o bcn_psnr_afrc_vert_spv.h bcn_psnr_afrc.vert
glslangValidator -V --quiet --vn bcn_psnr_afrc_frag_spv -o bcn_psnr_afrc_frag_spv.h bcn_psnr_afrc.frag
cd \$b && cc -O2 -std=gnu11 -Wall -Wno-unused-function -o ~/bcn-test/bcn_psnr ~/bcn-test/bcn_psnr.c \$flags -I\$HOME/bcn-test -I\$b/src/vulkan/runtime/bcn \
   \$b/src/util/libmesa_util.a -lvulkan -lm -lpthread -lz -lzstd -ldl
cd ~/bcn-test && mkdir -p img
if [ $devices = transcode ]; then
   VK_DRIVER_FILES=\$HOME/.local/share/pave-dev/icd.json ./bcn_psnr Mali sgprobe transcode
   exit
fi
if [ $devices = tcbench ]; then
   TC_QUALITY=${TC_QUALITY:-} VK_DRIVER_FILES=\$HOME/.local/share/pave-dev/icd.json ./bcn_psnr Mali tcstats tcbench img/f45-night.rgba:1024x1024 img/next-dark.rgba:1024x1024
   exit
fi
conv() { [ -s img/\$2.rgba ] || ffmpeg -loglevel error -y -i \$1 -vf \"crop=1024:1024:\$3:\$4\" -f rawvideo -pix_fmt rgba img/\$2.rgba; }
conv /usr/share/wallpapers/Next/contents/images/5120x2880.png next 2048 928
conv /usr/share/wallpapers/Next/contents/images_dark/5120x2880.png next-dark 3000 1200
conv /usr/share/backgrounds/f45/default/f45-01-day.jxl f45-day 1400 600
conv /usr/share/backgrounds/f45/default/f45-01-night.jxl f45-night 400 300
if [ $devices = afrc-driver ]; then
   panvk_bcn_lowmem=true panvk_bcn_afrc_bpp=${panvk_bcn_afrc_bpp:-12} VK_DRIVER_FILES=\$HOME/.local/share/pave-dev/icd.json \
      ./bcn_psnr Mali afrc-driver \
      img/next.rgba:1024x1024 img/next-dark.rgba:1024x1024 img/f45-day.rgba:1024x1024 img/f45-night.rgba:1024x1024
   exit
fi
if [ $devices = afrc ]; then
   AFRC_WHERE=${AFRC_WHERE:-} VK_DRIVER_FILES=\$HOME/.local/share/pave-dev/icd.json ./bcn_psnr Mali afrc \
      img/next.rgba:1024x1024 img/next-dark.rgba:1024x1024 img/f45-day.rgba:1024x1024 img/f45-night.rgba:1024x1024
   exit
fi
VK_DRIVER_FILES=\$HOME/.local/share/pave-dev/icd.json ./bcn_psnr Mali transcode random \
   img/next.rgba:1024x1024 img/next-dark.rgba:1024x1024 img/f45-day.rgba:1024x1024 img/f45-night.rgba:1024x1024
"
fi
"$root/scripts/phone/guest.sh" 'mkdir -p ~/bcn-test && cat >~/bcn-test/bcn_test.c' <"$root/tools/bcn-test/bcn_test.c"
"$root/scripts/phone/guest.sh" 'cat >~/bcn-test/bcn_floor.comp' <"$root/tools/bcn-test/bcn_floor.comp"
"$root/scripts/phone/guest.sh" 'cat >~/bcn-test/bc7_coop.comp' <"$root/tools/bcn-test/bc7_coop.comp"
"$root/scripts/phone/guest.sh" 'cat >~/bcn-test/bcn_ref.h' <"$root/tools/bcn-test/bcn_ref.h"
"$root/scripts/phone/guest.sh" 'cat >~/bcn-test/bcn_upload.c' <"$root/tools/bcn-test/bcn_upload.c"
"$root/scripts/phone/guest.sh" 'cat >~/bcn-test/bcn_lowmem_ref.h' <"$root/tools/bcn-test/bcn_lowmem_ref.h"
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
   upload-panvk) export VK_DRIVER_FILES=\$HOME/.local/share/pave-dev/icd.json
      ./bcn_upload Mali && ./bcn_upload Mali exact noread ;;
   upload-quality) panvk_bcn_lowmem=true panvk_bcn_afrc_bpp=\${panvk_bcn_afrc_bpp:-12} VK_DRIVER_FILES=\$HOME/.local/share/pave-dev/icd.json ./bcn_upload Mali quality dds/*.dds ;;
   upload-lowmem) panvk_bcn_lowmem=true VK_DRIVER_FILES=\$HOME/.local/share/pave-dev/icd.json ./bcn_upload Mali lowmem ;;
   upload-bench) VK_DRIVER_FILES=\$HOME/.local/share/pave-dev/icd.json ./bcn_upload Mali bench &&
      panvk_bcn_emulation=false VK_DRIVER_FILES=\$HOME/.local/share/pave-dev/icd.json ./bcn_upload Mali bench ;;
   upload-bench-lowmem) panvk_bcn_lowmem=true panvk_bcn_afrc_bpp=\${panvk_bcn_afrc_bpp:-12} VK_DRIVER_FILES=\$HOME/.local/share/pave-dev/icd.json ./bcn_upload Mali bench ;;
   uniform) VK_DRIVER_FILES=\$HOME/.local/share/pave-dev/icd.json ./bcn_test Mali bench uniform ;;
   coop) VK_DRIVER_FILES=\$HOME/.local/share/pave-dev/icd.json ./bcn_test Mali coop &&
      VK_DRIVER_FILES=\$HOME/.local/share/pave-dev/icd.json ./bcn_test Mali bench coop &&
      VK_DRIVER_FILES=\$HOME/.local/share/pave-dev/icd.json ./bcn_test Mali bench uniform coop ;;
   esac || echo \"exit \$? on \$d\"
done
"
