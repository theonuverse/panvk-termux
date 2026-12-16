#!/bin/sh
# Builds fence_client (in the Fedora guest) and runs it: ./run.sh heavy|shm|formats|reattach|held [seconds] [iterations]
set -e
cd "$(dirname "$0")"
if [ ! -x fence_client ] || [ fence_client.c -nt fence_client ]; then
    p=/usr/share/wayland-protocols/stable
    for x in xdg-shell/xdg-shell linux-dmabuf/linux-dmabuf-v1; do
        n=$(basename $x)
        wayland-scanner client-header $p/$x.xml $n.h
        wayland-scanner private-code $p/$x.xml $n.c
    done
    glslangValidator -V --vn vert_spv heavy.vert -o vert.spv.h >/dev/null
    glslangValidator -V --vn frag_spv heavy.frag -o frag.spv.h >/dev/null
    gcc -O2 -Wall -Wextra -Wno-unused-parameter -Wno-missing-field-initializers fence_client.c xdg-shell.c linux-dmabuf-v1.c -o fence_client -lwayland-client -lvulkan
fi
export XDG_RUNTIME_DIR="${XDG_RUNTIME_DIR:-/tmp}" WAYLAND_DISPLAY="${WAYLAND_DISPLAY:-wayland-0}"
exec ./fence_client "$@"
