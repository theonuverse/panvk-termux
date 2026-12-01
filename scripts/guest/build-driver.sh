#!/bin/sh
# Runs INSIDE a glibc proot-distro guest (aarch64): builds the Wayland-capable PanVK (kbase) driver for glibc from the patched Mesa tree that
# scripts/pack-driver-source.sh made, and installs it in the guest layout the termux-wayland command looks in:
#   /usr/local/lib/termux-wayland/{libvulkan_panfrost.so, icd.json}      (the shim libtwl-drm.so + libgbm.so.1 go there too: install-guest.sh)
# Needs the usual Mesa build packages (the Fedora list is in scripts/guest/deps-fedora.txt). Usage: build-driver.sh [mesa-src.tar.gz] [jobs]
set -eu
SRC=${1:-${TWL_MESA_SRC:-$HOME/mesa-src.tar.gz}}
JOBS=${2:-${TWL_JOBS:-4}}          # 4: the C++ heavy files need about 1 GB each, and the phone has no swap to speak of
DEST=${TWL_GUEST_LIB:-/usr/local/lib/termux-wayland}
W=${TWL_BUILD_DIR:-$HOME/twl-glibc-build}
[ -f "$SRC" ] || { echo "no source tarball $SRC (run scripts/pack-driver-source.sh on the host first)" >&2; exit 1; }
for t in meson gcc g++ clang python3 pkg-config; do command -v $t >/dev/null || { echo "missing build tool: $t (see scripts/guest/deps-fedora.txt)" >&2; exit 1; }; done
command -v ninja >/dev/null || command -v ninja-build >/dev/null || { echo "missing build tool: ninja" >&2; exit 1; }
mkdir -p "$W" "$DEST"
cd "$W"
if [ ! -d mesa ] || [ "$SRC" -nt mesa/.twl-extracted ]; then
  rm -rf mesa build
  mkdir mesa && tar xzf "$SRC" -C mesa && touch mesa/.twl-extracted
fi
if [ ! -f build/build.ninja ]; then
  meson setup build mesa -Dbuildtype=release -Dplatforms=x11,wayland -Dgallium-drivers= -Dvulkan-drivers=panfrost -Dpanfrost-kmds=kbase \
    -Degl=disabled -Dgles1=disabled -Dgles2=disabled -Dopengl=false -Dglx=disabled -Dgbm=disabled -Dzstd=disabled -Dlibunwind=disabled \
    -Dllvm=enabled -Dmesa-clc=enabled -Dinstall-mesa-clc=false -Dprefix=/usr
fi
ninja -j"$JOBS" -C build src/panfrost/vulkan/libvulkan_panfrost.so
SO=$(find build -name libvulkan_panfrost.so | head -1)
[ -n "$SO" ] || { echo "build produced no driver" >&2; exit 1; }
readelf --version-info "$SO" | grep -q GLIBC_ || { echo "the driver is not glibc linked" >&2; exit 1; }
# install by rename: a running program keeps the old file
cp "$SO" "$DEST/libvulkan_panfrost.so.new" && mv "$DEST/libvulkan_panfrost.so.new" "$DEST/libvulkan_panfrost.so"
API=$(sed -n 's/.*"api_version" *: *"\([0-9.]*\)".*/\1/p' $(find build -name 'panfrost_icd*.json' | head -1) 2>/dev/null | head -1)
cat > "$DEST/icd.json" <<JSON
{ "file_format_version": "1.0.1", "ICD": { "library_path": "$DEST/libvulkan_panfrost.so", "api_version": "${API:-1.4.0}" } }
JSON
sha256sum "$DEST/libvulkan_panfrost.so"
echo "installed: $DEST/libvulkan_panfrost.so + icd.json"
