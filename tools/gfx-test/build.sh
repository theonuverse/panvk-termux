#!/bin/sh
# Compile the shaders and the tests here: build.sh [test ...]
set -eu
cd "$(dirname "$0")"
for t in ${*:-vs gs tess depth bias event fence view vport x11}; do
    [ -f ${t}_test.c ] || continue
    x=; [ $t != x11 ] || x=-lxcb
    : >${t}_shaders.h
    for f in ${t}_*.vert ${t}_*.tesc ${t}_*.tese ${t}_*.geom ${t}_*.frag ${t}_*.comp; do
        [ -f "$f" ] || continue
        n=$(echo "$f" | tr . _)
        glslangValidator -V --quiet --target-env vulkan1.3 --vn "$n" -o "$n.h" "$f"
        echo "#include \"$n.h\"" >>${t}_shaders.h
    done
    ${CC:-cc} -O2 -Wall -Wno-unused-function -Wno-missing-braces ${CFLAGS:-} -o ${t}_test ${t}_test.c ${LIBS:--lvulkan} $x -lm
done
