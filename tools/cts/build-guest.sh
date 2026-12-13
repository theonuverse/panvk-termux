#!/bin/sh
# Builds deqp-vk natively in the Fedora guest (glibc, target "pave": wsi.wayland, wsi.xcb, wsi.xlib)
# and lays out ~/cts the way `run_all.sh --guest` expects it.
# Usage: sh build-guest.sh [jobs]     (default 3: the phone is short of RAM); pave.cmake beside it.
set -eu
tag=vulkan-cts-1.4.7.2
jobs="${1:-3}"
src="$HOME/src/cts"
bld="$HOME/build/cts"

[ -d "$src/.git" ] || git clone -q --depth 1 -b "$tag" https://github.com/KhronosGroup/VK-GL-CTS.git "$src"
[ -f "$src/external/.fetched" ] || { (cd "$src" && python3 external/fetch_sources.py) && : >"$src/external/.fetched"; }
mkdir -p "$src/targets/pave"
cp "$(dirname "$0")/pave.cmake" "$src/targets/pave/pave.cmake"
# The guest PATH ends with Termux's bin: name the compilers, so a missing one fails here.
cmake -S "$src" -B "$bld" -G Ninja -DCMAKE_BUILD_TYPE=Release -DSELECTED_BUILD_TARGETS=deqp-vk -DDEQP_TARGET=pave \
    -DCMAKE_C_COMPILER=/usr/bin/gcc -DCMAKE_CXX_COMPILER=/usr/bin/g++
ninja -C "$bld" -j"$jobs" deqp-vk

mkdir -p "$HOME/cts"
mods="$bld/external/vulkancts/modules/vulkan"
ln -sfn "$mods/deqp-vk" "$HOME/cts/deqp-vk"
ln -sfn "$mods/vulkan" "$HOME/cts/vulkan"
list="$src/external/vulkancts/mustpass/main"
ln -sfn "$list/vk-default.txt" "$HOME/cts/vk-default.txt"
ln -sfn "$list/vk-default" "$HOME/cts/vk-default"
ln -sfn "$src/external/vulkancts/mustpass/main/src/test-fraction-mandatory-tests.txt" "$HOME/cts/vk-fraction-mandatory-tests.txt"
echo "CTS $tag ready in $HOME/cts"
