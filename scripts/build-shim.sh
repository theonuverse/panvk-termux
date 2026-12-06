#!/bin/bash
# Builds the render-node shim (libgbm.so.1 + libtwl-drm.so) and its tests.
#   scripts/build-shim.sh bionic   Termux (Android NDK, API 29)       -> wayland/out/shim/bionic
#   scripts/build-shim.sh host     this PC, for scripts/test.sh       -> wayland/out/shim/host
set -euo pipefail
here=$(cd "$(dirname "$0")/.." && pwd)
src=$here/wayland/shim
target=${1:-bionic}
out=$here/wayland/out/shim/$target
mkdir -p "$out"
cflags="-shared -fPIC -O2 -Wall -Wextra -Wno-unknown-warning-option -Wno-nonnull-compare -fvisibility=hidden"
case $target in
bionic)
  libs="-ldl" # pthread lives in bionic's libc
  NDK=${ANDROID_NDK_ROOT:-/opt/android-sdk/ndk/android-ndk-r30}
  CC=$NDK/toolchains/llvm/prebuilt/linux-x86_64/bin/aarch64-linux-android29-clang
  ;;
host)
  libs="-ldl -lpthread"
  CC=${CC:-gcc}
  ;;
*) echo "usage: $0 bionic|host" >&2; exit 2 ;;
esac
$CC $cflags -Wl,-soname,libgbm.so.1 -o "$out/libgbm.so.1" "$src/gbm.c"
ln -sf libgbm.so.1 "$out/libgbm.so"
$CC $cflags -Wl,-soname,libtwl-drm.so -o "$out/libtwl-drm.so" "$src/drm.c" $libs
$CC $cflags -I"$src/glvnd" -I"$src" -Wl,-soname,libEGL_twl.so -o "$out/libEGL_twl.so" "$src/egl_vendor.c" $libs
$CC $cflags -Wl,-soname,libtwl-udev.so -o "$out/libtwl-udev.so" "$src/udev.c" $libs
$CC -O2 -Wall -o "$out/shimtest" "$src/test.c" -L"$out" -l:libgbm.so.1 -Wl,-rpath,'$ORIGIN'
$CC -O2 -Wall -o "$out/shimhost" "$src/test_host.c" -Wl,-rpath,'$ORIGIN'
ls -la "$out"
