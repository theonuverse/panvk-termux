#!/bin/sh
# Compile the shaders and ir_test here (in the guest, or on the PC to see whether it compiles)
set -eu
cd "$(dirname "$0")"
s() { # name, source, options
    n=$1 f=$2; shift 2
    glslangValidator -V --quiet --target-env vulkan1.3 "$@" --vn "$n" -o "$n.h" "$f" &
}
s ir_scene_vert ir_scene.vert
s ir_scene_xfb ir_scene.vert -DXFB
s ir_scene_geom ir_scene.geom
s ir_scene_geom_vp ir_scene.geom -DVIEWPORTS
s ir_fill_vert ir_fill.vert
s ir_input_frag ir_input.frag
s ir_scene_tile ir_scene.frag -DTILE -DKIND_U
for k in F I U; do
    l=$(echo $k | tr FIU fiu) p=$(echo $k | sed 's/F//;s/I/i/;s/U/u/')
    s ir_scene_$l ir_scene.frag -DKIND_$k
    s ir_scene_depth_$l ir_scene.frag -DDEPTH -DKIND_$k
    s ir_fill_$l ir_fill.frag -DKIND_$k
    s ir_read_2d_$l ir_read.comp -DKIND_$k -DIMAGE=${p}texture2DArray
    s ir_read_3d_$l ir_read.comp -DKIND_$k -DIMAGE=${p}texture3D
    s ir_read_ms_$l ir_read.comp -DKIND_$k -DIMAGE=${p}texture2DMSArray
done
wait
for h in ir_scene_[!d]*.h ir_scene_depth_*.h ir_fill_*.h ir_input_frag.h ir_read_*.h; do echo "#include \"$h\""; done >ir_shaders.h
${CC:-cc} -O2 -Wall -Wno-unused-function -Wno-missing-braces ${CFLAGS:-} -o ir_test ir_test.c ${LIBS:--lvulkan} -lm
