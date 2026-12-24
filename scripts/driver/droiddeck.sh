#!/bin/sh
# Builds the driver for DroidDeck (Steam on Android) and packs both halves into one zip:
#   linux/    glibc, for Steam, Proton and the games in DroidDeck's Ubuntu 26.04
#   android/  bionic, for the app's own screen (on Mali the app normally uses the phone's driver there,
#             but it only takes a zip that has both halves)
# Usage: scripts/driver/droiddeck.sh [tools|linux|android|pack|haltest]...   (default: the first four, in this order)
# haltest builds build/droiddeck/hal_test: copy it and android/libvulkan_panfrost.so to one folder in Termux and
# run ./hal_test ./libvulkan_panfrost.so there. It installs nothing.
# Needs: an x86_64 Ubuntu 26.04 with clang, llvm, libclc, spirv-tools, meson, ccache, docker,
#        rustup targets aarch64-unknown-linux-gnu and aarch64-linux-android, bindgen 0.72.1, and the NDK
#        (ANDROID_NDK_ROOT, default build/droiddeck/ndk).
# JOBS=<n> limits the compile jobs of one step (linux and android can run at the same time).
# Output: build/droiddeck/PanVK-Pave-<version>.zip
# shellcheck disable=SC2086 # $common holds many options
set -eu
root=$(cd "$(dirname "$0")/../.." && pwd)
out="$root/build/droiddeck"
src="$out/src"
sys="$out/sysroot"
gcc="$out/cross/usr"
ndk=${ANDROID_NDK_ROOT:-$out/ndk}
api=35
PATH="$out/tools/bin:$PATH"
mkdir -p "$out"
# Keep this PC's paths (and user name) out of the libraries.
toolchain=$(rustc --print sysroot)
map="-ffile-prefix-map=$out=."
remap="'--remap-path-prefix=$toolchain=rust', '--remap-path-prefix=$out=.'"

common="--buildtype=release -Db_ndebug=true -Db_lto=false --wrap-mode=default
  -Dvulkan-drivers=panfrost -Dpanfrost-rust=true -Dgallium-drivers= -Dopengl=false -Degl=disabled
  -Dgles1=disabled -Dgles2=disabled -Dglx=disabled -Dgbm=disabled -Dvulkan-layers= -Dtools= -Dvideo-codecs=
  -Dbuild-tests=false -Dlibunwind=disabled -Dvalgrind=disabled -Dlmsensors=disabled"

source_tree() {
    [ -d "$src/.git" ] || git clone -q --shared "$root/build/mesa" "$src"
    # What is committed in build/mesa. Changes in $src itself stay, for a quick try.
    [ -n "$(git -C "$src" status --porcelain -uno)" ] || {
        git -C "$src" fetch -q origin "$(git -C "$root/build/mesa" rev-parse --abbrev-ref HEAD)"
        [ "$(git -C "$src" rev-parse HEAD)" = "$(git -C "$src" rev-parse FETCH_HEAD)" ] || git -C "$src" checkout -q FETCH_HEAD
    }
}

# The arm64 cross compiler and Ubuntu 26.04's arm64 libraries, unpacked and not installed.
sysroot() {
    if [ ! -x "$gcc/bin/aarch64-linux-gnu-g++-15" ]; then
        mkdir -p "$out/cross" "$out/cross-debs"
        (cd "$out/cross-debs" && apt-get download \
            g++-15-aarch64-linux-gnu gcc-15-aarch64-linux-gnu gcc-15-aarch64-linux-gnu-base cpp-15-aarch64-linux-gnu \
            libstdc++-15-dev-arm64-cross libstdc++6-arm64-cross libgcc-15-dev-arm64-cross libgcc-s1-arm64-cross \
            libc6-dev-arm64-cross libc6-arm64-cross linux-libc-dev-arm64-cross binutils-aarch64-linux-gnu \
            libgomp1-arm64-cross libatomic1-arm64-cross &&
            for d in *.deb; do dpkg -x "$d" "$out/cross"; done)
    fi
    [ -e "$sys/usr/lib/aarch64-linux-gnu/libdrm.so" ] && return
    mkdir -p "$sys" "$out/debs"
    docker run --rm -v "$out:/out" ubuntu:26.04 sh -ec '
        dpkg --add-architecture arm64
        . /etc/os-release
        sed -i "s/^Types: deb$/Types: deb\nArchitectures: amd64/" /etc/apt/sources.list.d/ubuntu.sources
        printf "Types: deb\nURIs: http://ports.ubuntu.com/ubuntu-ports\nSuites: %s %s-updates\nComponents: main universe\nArchitectures: arm64\nSigned-By: /usr/share/keyrings/ubuntu-archive-keyring.gpg\n" \
            "$VERSION_CODENAME" "$VERSION_CODENAME" >/etc/apt/sources.list.d/ports.sources
        apt-get update -qq
        cd /out/debs
        want=
        for p in libdrm-dev libwayland-dev libxcb1-dev libx11-dev libx11-xcb-dev libxshmfence-dev libxrandr-dev \
                 libxext-dev libxfixes-dev libxrender-dev libxcb-dri3-dev libxcb-present-dev libxcb-sync-dev \
                 libxcb-xfixes0-dev libxcb-randr0-dev libxcb-shm0-dev libxcb-render0-dev libzstd-dev zlib1g-dev \
                 libexpat1-dev; do want="$want $p:arm64"; done
        apt-get download -qq $(apt-cache depends --recurse --no-recommends --no-suggests --no-conflicts --no-breaks \
            --no-replaces --no-enhances $want | grep "^[a-z0-9].*:arm64$" | sort -u) wayland-protocols x11proto-dev xtrans-dev
        for d in *.deb; do dpkg -x "$d" /out/sysroot; done
        chown -R '"$(id -u):$(id -g)"' /out/sysroot /out/debs'
}

# The shader compilers that run during the build, for this PC.
tools() {
    source_tree
    [ -f "$out/b-host/build.ninja" ] || CC=clang CXX=clang++ meson setup "$out/b-host" "$src" $common \
        -Dplatforms= -Dpanfrost-kmds=kbase -Dxmlconfig=disabled -Dllvm=enabled -Dshared-llvm=enabled \
        -Dmesa-clc=enabled -Dinstall-mesa-clc=true -Dprecomp-compiler=enabled -Dinstall-precomp-compiler=true
    for t in mesa_clc vtn_bindgen2 panfrost_compile; do
        target=$(ninja -C "$out/b-host" -t targets all | sed -n "s|^\(src/[^: ]*/$t\):.*|\1|p" | grep -v '\.p/' | head -1)
        [ -n "$target" ] || { echo "droiddeck.sh: no target for $t" >&2; exit 1; }
        ninja -C "$out/b-host" "$target"
        install -Dm755 "$out/b-host/$target" "$out/tools/bin/$t"
    done
}

linux() {
    source_tree
    sysroot
    lib="$sys/usr/lib/aarch64-linux-gnu"
    cat >"$out/linux.ini" <<EOF
[binaries]
c = ['ccache', '$gcc/bin/aarch64-linux-gnu-gcc-15']
cpp = ['ccache', '$gcc/bin/aarch64-linux-gnu-g++-15']
ar = '$gcc/bin/aarch64-linux-gnu-ar'
strip = '$gcc/bin/aarch64-linux-gnu-strip'
pkg-config = 'pkg-config'
rust = ['rustc', $remap, '--target', 'aarch64-unknown-linux-gnu', '-C', 'linker=$gcc/bin/aarch64-linux-gnu-gcc-15']
[properties]
sys_root = '$sys'
pkg_config_libdir = '$lib/pkgconfig:$sys/usr/share/pkgconfig'
bindgen_clang_arguments = ['--target=aarch64-linux-gnu', '-I$gcc/aarch64-linux-gnu/include']
[built-in options]
c_args = ['$map']
cpp_args = ['$map']
c_link_args = ['-L$gcc/aarch64-linux-gnu/lib', '-L$lib', '-Wl,-rpath-link,$lib']
cpp_link_args = ['-L$gcc/aarch64-linux-gnu/lib', '-L$lib', '-Wl,-rpath-link,$lib']
[host_machine]
system = 'linux'
cpu_family = 'aarch64'
cpu = 'aarch64'
endian = 'little'
EOF
    [ -f "$out/b-linux/build.ninja" ] || meson setup "$out/b-linux" "$src" --cross-file "$out/linux.ini" $common \
        --prefix=/usr --libdir=lib/aarch64-linux-gnu -Dplatforms=wayland,x11 -Dpanfrost-kmds=panthor,kbase \
        -Dllvm=disabled -Dspirv-tools=disabled -Dmesa-clc=system -Dprecomp-compiler=system -Dzstd=enabled
    ninja -C "$out/b-linux" ${JOBS:+-j$JOBS}
    # The install step takes the build folders out of the library's search path.
    rm -rf "$out/i-linux"
    meson install -C "$out/b-linux" --destdir "$out/i-linux" --no-rebuild --quiet
}

android() {
    source_tree
    bin="$ndk/toolchains/llvm/prebuilt/linux-x86_64/bin"
    cat >"$out/android.ini" <<EOF
[binaries]
c = ['ccache', '$bin/aarch64-linux-android$api-clang']
cpp = ['ccache', '$bin/aarch64-linux-android$api-clang++', '-fno-exceptions', '-fno-unwind-tables', '-fno-asynchronous-unwind-tables', '--start-no-unused-arguments', '-static-libstdc++', '--end-no-unused-arguments']
ar = '$bin/llvm-ar'
strip = '$bin/llvm-strip'
c_ld = 'lld'
cpp_ld = 'lld'
pkg-config = 'pkg-config'
rust = ['rustc', $remap, '--target', 'aarch64-linux-android', '-C', 'linker=$bin/aarch64-linux-android$api-clang']
[properties]
needs_exe_wrapper = true
pkg_config_libdir = '$out/none'
bindgen_clang_arguments = ['--target=aarch64-linux-android$api', '--sysroot=$ndk/toolchains/llvm/prebuilt/linux-x86_64/sysroot']
[built-in options]
c_args = ['$map']
cpp_args = ['$map']
[host_machine]
system = 'android'
cpu_family = 'aarch64'
cpu = 'armv8'
endian = 'little'
EOF
    [ -f "$out/b-android/build.ninja" ] || meson setup "$out/b-android" "$src" --cross-file "$out/android.ini" $common \
        --prefix=/usr --libdir=lib -Dplatforms=android -Dplatform-sdk-version=$api -Dandroid-stub=true -Dandroid-libbacktrace=disabled \
        -Dpanfrost-kmds=kbase -Dllvm=disabled -Dspirv-tools=disabled -Dmesa-clc=system -Dprecomp-compiler=system \
        -Dzstd=disabled -Dexpat=disabled -Dxmlconfig=disabled \
        -Dallow-fallback-for=libdrm --force-fallback-for=libdrm -Dlibdrm:default_library=static
    ninja -C "$out/b-android" ${JOBS:+-j$JOBS}
    rm -rf "$out/i-android"
    meson install -C "$out/b-android" --destdir "$out/i-android" --no-rebuild --quiet
}

# One zip in DroidDeck's driver-bundle layout (its DriverBundle.kt). The tag has to start with "PanVK-":
# only then does the app start a session with its settings for open Mali drivers.
pack() {
    st="$out/stage"
    rm -rf "$st"
    mkdir -p "$st/linux" "$st/android"
    lib=libvulkan_panfrost.so
    "$gcc/bin/aarch64-linux-gnu-strip" -o "$st/linux/$lib" "$out/i-linux/usr/lib/aarch64-linux-gnu/$lib"
    "$ndk/toolchains/llvm/prebuilt/linux-x86_64/bin/llvm-strip" -o "$st/android/$lib" "$out/i-android/usr/lib/$lib"
    glibc=$("$gcc/bin/aarch64-linux-gnu-readelf" -VW "$st/linux/$lib" | grep -o 'GLIBC_[0-9.]*' | sort -uV | tail -1)
    mesa="$(cat "$src/VERSION") $(git -C "$src" rev-parse --short=12 HEAD)"
    version="$(git -C "$src" log -1 --format=%cd --date=format:%Y%m%d)-$(git -C "$src" rev-parse --short=8 HEAD)"
    cat >"$st/manifest.json" <<EOF
{
  "schemaVersion": 1,
  "package": "PanVK Pave",
  "version": "$version",
  "tag": "PanVK-Pave",
  "drivers": {
    "android": { "path": "android", "library": "android/$lib", "architecture": "aarch64", "libc": "bionic" },
    "linux": { "path": "linux", "library": "linux/$lib", "architecture": "aarch64", "libc": "glibc" }
  }
}
EOF
    cat >"$st/linux/meta.json" <<EOF
{
  "name": "PanVK Pave $version",
  "kind": "linux-vulkan-icd",
  "libraryName": "$lib",
  "libc": "glibc",
  "minGlibc": "${glibc#GLIBC_}",
  "driverVersion": "Mesa $mesa",
  "description": "PanVK on Arm's kbase driver, for Steam and games"
}
EOF
    cat >"$st/android/meta.json" <<EOF
{
  "schemaVersion": 1,
  "name": "PanVK Pave $version",
  "description": "PanVK on Arm's kbase driver, for the app's own screen",
  "author": "theonuverse",
  "packageVersion": "1",
  "vendor": "Mesa",
  "driverVersion": "Mesa $mesa",
  "minApi": $api,
  "libraryName": "$lib"
}
EOF
    cp "$src/licenses/MIT" "$st/LICENSE-MIT"
    if grep -qaF "$HOME" "$st/linux/$lib" "$st/android/$lib" ||
        "$gcc/bin/aarch64-linux-gnu-readelf" -d "$st/linux/$lib" "$st/android/$lib" | grep -qE 'RPATH|RUNPATH'; then
        echo "droiddeck.sh: the libraries contain paths of this PC" >&2
        exit 1
    fi
    zip="$out/PanVK-Pave-$version.zip"
    rm -f "$zip"
    (cd "$st" && python3 -m zipfile -c "$zip" manifest.json linux android LICENSE-MIT)
    sha256sum "$zip"
}

# Loads the bionic half the way Android does and lets the GPU write something.
haltest() {
    source_tree
    for t in hal_test place_test; do
        "$ndk/toolchains/llvm/prebuilt/linux-x86_64/bin/aarch64-linux-android30-clang" -O2 -Wall -DVK_USE_PLATFORM_ANDROID_KHR -DANDROID_API_LEVEL=30 \
            -I"$src/include" -I"$src/include/android_stub" "$root/tools/hal-test/$t.c" -o "$out/$t" -ldl -lnativewindow
    done
}

[ $# -gt 0 ] || set -- tools linux android pack
for step; do "$step"; done
