#!/bin/sh
# Build the DirectX cube tests in the Fedora guest (aarch64, native Linux).
#   dxcube12         Direct3D 12 through vkd3d (dnf: libvkd3d-devel libvkd3d-utils-devel)
#   dxcube8/9/10/11  Direct3D 8 to 11 through DXVK native (Wayland WSI), built into
#                    $DXVK_NATIVE (default ~/dxvk-native) from DXVK's source
# Needs: gcc, g++, wayland-devel, wayland-protocols-devel, vulkan-loader-devel,
#        vkd3d-compiler (HLSL to DXBC for D3D10/11).
# Usage: sh build.sh [outdir]   (default ~/dxcube)
set -eu
src=$(cd "$(dirname "$0")" && pwd)
out=${1:-$HOME/dxcube}
dxvk=${DXVK_NATIVE:-$HOME/dxvk-native}
mkdir -p "$out"
cd "$out"

proto=$(pkg-config --variable=pkgdatadir wayland-protocols)/stable/xdg-shell/xdg-shell.xml
wayland-scanner client-header "$proto" xdg-shell-client-protocol.h
wayland-scanner private-code "$proto" xdg-shell-protocol.c
cc -O2 -c -I. "$src/wlwin.c" -o wlwin.o
cc -O2 -c xdg-shell-protocol.c -o xdg-shell-protocol.o
win="wlwin.o xdg-shell-protocol.o $(pkg-config --libs wayland-client)"

cc -O2 -std=gnu11 -Wno-attributes -I. -I"$src" "$src/dxcube12.c" $(pkg-config --cflags libvkd3d libvkd3d-utils) \
   -o dxcube12 $win $(pkg-config --libs libvkd3d libvkd3d-utils vulkan) -lm
echo "built dxcube12"
cc -O2 -std=gnu11 -Wno-attributes -I. -I"$src" "$src/dxbc12.c" $(pkg-config --cflags libvkd3d libvkd3d-utils) \
   -o dxbc12 $(pkg-config --libs libvkd3d libvkd3d-utils)
echo "built dxbc12"

if [ ! -d "$dxvk" ]; then
   echo "no DXVK native in $dxvk: dxcube8/9/10/11 skipped"
   exit 0
fi

# D3D10/11 shaders: shader model 4.0 DXBC from our HLSL
for s in vs ps; do
   vkd3d-compiler -x hlsl -b dxbc-tpf -p ${s}_4_0 -e $s -o cube_$s.dxbc "$src/cube.hlsl"
   vkd3d-compiler -x hlsl -b dxbc-tpf -p ${s}_4_0 -e $s -o bcscene_$s.dxbc "$src/bcscene.hlsl"
done
vkd3d-compiler -x hlsl -b dxbc-tpf -p ps_4_0 -e show -o bcscene_show.dxbc "$src/bcscene.hlsl"
for s in corner_vs plain_vs count_vs hs ds one_ps; do
   vkd3d-compiler -x hlsl -b dxbc-tpf -p "${s#*_}_5_0" -e $s -o feat_$s.dxbc "$src/feat.hlsl"
done

inc=$(find "$dxvk/include" -maxdepth 1 -type d -name dxvk | head -1)
lib=$(dirname "$(find "$dxvk" -name 'libdxvk_d3d11.so' | head -1)")
cxx="c++ -O2 -std=c++17 -DDXVK_WSI_WAYLAND -I. -I$src -I$inc -I$inc/windows -I$inc/directx -I$inc/wsi"
link="$win -L$lib -Wl,--disable-new-dtags,-rpath,$lib -lm"
$cxx "$src/dxcube11.cpp" -o dxcube11 $link -ldxvk_d3d11 -ldxvk_dxgi && echo "built dxcube11"
$cxx "$src/dxbc11.cpp" -o dxbc11 $link -ldxvk_d3d11 -ldxvk_dxgi && echo "built dxbc11"
$cxx "$src/dxfeat11.cpp" -o dxfeat11 $link -ldxvk_d3d11 -ldxvk_dxgi && echo "built dxfeat11"
$cxx "$src/dxcube10.cpp" -o dxcube10 $link -ldxvk_d3d10core -ldxvk_d3d11 -ldxvk_dxgi && echo "built dxcube10"
$cxx "$src/dxcube9.cpp" -o dxcube9 $link -ldxvk_d3d9 && echo "built dxcube9"
if [ -e "$lib/libdxvk_d3d8.so" ]; then
   $cxx "$src/dxcube8.cpp" -o dxcube8 $link -ldxvk_d3d8 && echo "built dxcube8"
fi
