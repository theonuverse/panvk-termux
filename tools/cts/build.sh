#!/bin/sh
# Cross-builds deqp-vk (Khronos Vulkan CTS) for aarch64 Android/Termux with the NDK.
# Usage: tools/cts/build.sh [cts-dir]   (default ~/vk-cts; expects <cts-dir>/src with sources fetched)
# Output: <cts-dir>/stage/  (deqp-vk, external/vulkancts/modules/vulkan/vulkan/ shader binaries, mustpass lists)
set -eu
CTS="${1:-$HOME/vk-cts}"
NDK="${ANDROID_NDK_ROOT:-$HOME/android/android-ndk-r30}"
SRC="$CTS/src"
BLD="$CTS/build"
# bionic has no libpthread/librt (they are in libc); the CTS links both, so give the linker empty ones.
STUBS="$CTS/stubs"; mkdir -p "$STUBS"
for l in pthread rt; do [ -f "$STUBS/lib$l.a" ] || "$NDK/toolchains/llvm/prebuilt/linux-x86_64/bin/llvm-ar" rc "$STUBS/lib$l.a"; done
cmake -S "$SRC" -B "$BLD" -G Ninja \
  -DCMAKE_TOOLCHAIN_FILE="$NDK/build/cmake/android.toolchain.cmake" \
  -DANDROID_ABI=arm64-v8a -DANDROID_PLATFORM=android-30 -DANDROID_STL=c++_static \
  -DCMAKE_BUILD_TYPE=Release \
  -DCMAKE_C_FLAGS="-include $(cd "$(dirname "$0")" && pwd)/bionic_assert.h" \
  -DCMAKE_CXX_FLAGS="-DDEQP_SUPPORT_HEADLESS=1 -I$SRC/framework/platform/lnx" \
  -DCMAKE_EXE_LINKER_FLAGS="-L$STUBS" \
  -DDE_ANDROID_BUILD_TARGET=OFF -DDEQP_TARGET=vulkan_headless \
  -DTCUTIL_PLATFORM_SRCS="lnx/tcuLnx.cpp;lnx/tcuLnx.hpp;lnx/tcuLnxPlatform.cpp;lnx/tcuLnxPlatform.hpp;lnx/tcuLnxEglPlatform.hpp;lnx/tcuLnxEglPlatform.cpp;lnx/tcuLnxVulkanPlatform.hpp;lnx/tcuLnxVulkanPlatform.cpp" \
  -DSELECTED_BUILD_TARGETS=deqp-vk
cmake --build "$BLD" --target deqp-vk -j"$(nproc)"
