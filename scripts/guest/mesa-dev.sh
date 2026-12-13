#!/bin/sh
# Dev build of the driver in the Fedora guest (plan P0.6): configure once, build libvulkan_panfrost.so
# from ~/src/mesa and, for the default build directory, write the dev ICD file
# ~/.local/share/pave-dev/icd.json and register a copy in /etc/vulkan/icd.d, so that every Vulkan
# program in the guest finds the driver. The library itself is never installed system-wide.
# Usage: sh mesa-dev.sh [build-dir [meson options]]   (default ~/build/mesa-dev)
# Meson options also reconfigure an existing build directory.
# JOBS (default 3: the phone is short of RAM).
set -eu
src="$HOME/src/mesa"
bld="${1:-$HOME/build/mesa-dev}"
[ $# -gt 0 ] && shift
lib=src/panfrost/vulkan/libvulkan_panfrost.so

if [ ! -f "$bld/build.ninja" ]; then
    # The guest PATH ends with Termux's bin: name the compilers, so a missing one fails here.
    CC='ccache /usr/bin/gcc' CXX='ccache /usr/bin/g++' meson setup "$bld" "$src" \
        --buildtype=debugoptimized -Db_ndebug=false --prefix="$HOME/.local/pave-dev" \
        -Dplatforms=wayland,x11 -Dvulkan-drivers=panfrost \
        -Dpanfrost-kmds=panthor,kbase \
        -Dgallium-drivers= -Dopengl=false -Degl=disabled -Dgles1=disabled -Dgles2=disabled \
        -Dglx=disabled -Dgbm=disabled -Dllvm=enabled -Dshared-llvm=enabled \
        -Dmesa-clc=enabled -Dinstall-mesa-clc=false -Dprecomp-compiler=enabled -Dinstall-precomp-compiler=false \
        -Dpanfrost-rust=true \
        -Dvulkan-layers= -Dtools= -Dvideo-codecs= -Dbuild-tests=false \
        -Dzstd=enabled -Dlibunwind=disabled -Dvalgrind=disabled -Dlmsensors=disabled "$@"
elif [ $# -gt 0 ]; then
    meson configure "$bld" "$@"
fi
ninja -C "$bld" -j"${JOBS:-3}" "$lib"

if [ "$bld" = "$HOME/build/mesa-dev" ]; then
    # Mesa's own ICD file names the installed library; take only its API version.
    gen=src/panfrost/vulkan/panfrost_icd.$(uname -m).json
    ninja -C "$bld" "$gen" >/dev/null
    api=$(sed -n 's/.*"api_version": *"\([^"]*\)".*/\1/p' "$bld/$gen")
    mkdir -p "$HOME/.local/share/pave-dev"
    printf '{ "file_format_version": "1.0.1",\n  "ICD": { "library_path": "%s", "api_version": "%s" } }\n' \
        "$bld/$lib" "$api" >"$HOME/.local/share/pave-dev/icd.json"
    # For all users (the owner may log in as root). Delete the file to go back.
    sudo -n install -Dm644 "$HOME/.local/share/pave-dev/icd.json" /etc/vulkan/icd.d/pave_dev_icd.json ||
        echo "mesa-dev.sh: no sudo: set VK_DRIVER_FILES to use the dev driver" >&2
fi
