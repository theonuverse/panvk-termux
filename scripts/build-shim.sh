#!/bin/bash
# Builds the render-node shim (libgbm.so.1 + libtwl-drm.so) and its tests.
#   scripts/build-shim.sh bionic   Termux (Android NDK, API 29)       -> wayland/out/shim/bionic
#   scripts/build-shim.sh glibc    proot-distro guests (aarch64 gcc)  -> wayland/out/shim/glibc
#   scripts/build-shim.sh host     this PC, for scripts/test.sh       -> wayland/out/shim/host
# The glibc build must only need symbols of glibc 2.34 or older (Debian 12, Ubuntu 22.04, Fedora 35); the script checks that.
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
glibc)
  libs="-ldl -lpthread"
  CC=${CC:-aarch64-linux-gnu-gcc}
  ;;
host)
  libs="-ldl -lpthread"
  CC=${CC:-gcc}
  ;;
*) echo "usage: $0 bionic|glibc|host" >&2; exit 2 ;;
esac
$CC $cflags -Wl,-soname,libgbm.so.1 -o "$out/libgbm.so.1" "$src/gbm.c"
ln -sf libgbm.so.1 "$out/libgbm.so"
$CC $cflags -Wl,-soname,libtwl-drm.so -o "$out/libtwl-drm.so" "$src/drm.c" $libs
$CC -O2 -Wall -o "$out/shimtest" "$src/test.c" -L"$out" -l:libgbm.so.1 -Wl,-rpath,'$ORIGIN'
$CC -O2 -Wall -o "$out/shimhost" "$src/test_host.c" -Wl,-rpath,'$ORIGIN'
if [ "$target" = glibc ]; then
  objdump=${OBJDUMP:-aarch64-linux-gnu-objdump}
  newest=$($objdump -T "$out"/libgbm.so.1 "$out"/libtwl-drm.so | grep -o 'GLIBC_[0-9.]*' | sort -uV | tail -1)
  echo "newest glibc symbol: $newest"
  [ "$(printf '%s\n%s\n' GLIBC_2.34 "$newest" | sort -V | tail -1)" = GLIBC_2.34 ] || { echo "the shim needs a glibc newer than 2.34" >&2; exit 1; }
fi
ls -la "$out"
