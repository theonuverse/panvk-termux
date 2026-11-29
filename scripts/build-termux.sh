#!/bin/sh
# Incremental rebuild of the universal driver for Termux; the output keeps
# the file name the Termux ICD json loads.
set -eu
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
NDK="${ANDROID_NDK_ROOT:-/opt/android-sdk/ndk/android-ndk-r30}"
export PATH="$ROOT/build/host-tools/bin:$NDK/toolchains/llvm/prebuilt/linux-x86_64/bin:$PATH"
ninja -C "$ROOT/build/android-bionic" src/panfrost/vulkan/libvulkan_panfrost.so
OUT="$ROOT/dist/termux"
mkdir -p "$OUT"
cp "$ROOT/build/android-bionic/src/panfrost/vulkan/libvulkan_panfrost.so" \
   "$OUT/libvulkan_panfrost-android-aarch64.so"
sha256sum "$OUT/libvulkan_panfrost-android-aarch64.so"
