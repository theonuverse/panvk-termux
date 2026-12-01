#!/bin/sh
# Builds out/termux-wayland.apk (Rust core, then the Kotlin + Compose app with Gradle) and the test clients for Termux (out/phone_client ...).
# Needs: Rust with the aarch64-linux-android target, NDK r30, the Android SDK (ANDROID_SDK, platform 37) and Gradle 9.3 (GRADLE, default ~/android/gradle-dist/gradle-9.3.1/bin/gradle).
# Signing: KEY (a .jks) and TWL_KS_PASS (its password, never stored in the repo); KEY_ALIAS defaults to "alias".
# The key must be the one Termux itself is signed with, or the shared uid (and so the socket) does not work.
set -eu
cd "$(dirname "$0")"
SDK="${ANDROID_SDK:-$HOME/android/android-sdk}"
GRADLE="${GRADLE:-$HOME/android/gradle-dist/gradle-9.3.1/bin/gradle}"
NDK="${ANDROID_NDK_ROOT:-/opt/android-sdk/ndk/android-ndk-r30}"
KEY="${KEY:-$HOME/panvk-termux-archive/wl-src/testkey.jks}"
: "${TWL_KS_PASS:?set TWL_KS_PASS to the keystore password}"
for f in "$GRADLE" "$KEY"; do [ -e "$f" ] || { echo "missing $f (set GRADLE / KEY, see setup.sh)" >&2; exit 1; }; done
KEY="$(cd "$(dirname "$KEY")" && pwd)/$(basename "$KEY")"
export CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER="$NDK/toolchains/llvm/prebuilt/linux-x86_64/bin/aarch64-linux-android29-clang"

# Runs a command with its noise (JVM native-access and R8 "kotlin metadata" warnings) hidden; shows everything if it fails.
quiet() {
  if ! "$@" >"$OUT.log" 2>&1; then cat "$OUT.log" >&2; return 1; fi
  grep -vE 'WARNING:|Unexpected error while reading|parsing kotlin metadata|^$' "$OUT.log" >&2 || true
}

OUT=out; rm -rf $OUT; mkdir -p $OUT/lib/arm64-v8a

echo "== rust core"
(cd core && cargo build --release --target aarch64-linux-android --lib --example phone_client --example clip_client --example lock_client --example panel_client --example vinput_client --example capture_client --example input_client)
cp core/target/aarch64-linux-android/release/libtwl_core.so $OUT/lib/arm64-v8a/
cp core/target/aarch64-linux-android/release/examples/phone_client $OUT/phone_client
cp core/target/aarch64-linux-android/release/examples/clip_client $OUT/clip_client
cp core/target/aarch64-linux-android/release/examples/lock_client $OUT/lock_client
cp core/target/aarch64-linux-android/release/examples/panel_client $OUT/panel_client
cp core/target/aarch64-linux-android/release/examples/vinput_client $OUT/vinput_client
cp core/target/aarch64-linux-android/release/examples/capture_client $OUT/capture_client
cp core/target/aarch64-linux-android/release/examples/input_client $OUT/input_client

echo "== termux-wayland command (bionic for Termux, glibc and static musl for proot-distro guests)"
(cd cli && cargo build --release --target aarch64-linux-android)
cp cli/target/aarch64-linux-android/release/termux-wayland $OUT/termux-wayland
if rustup target list --installed 2>/dev/null | grep -q aarch64-unknown-linux-musl; then
  (cd cli && RUSTFLAGS="-C linker=rust-lld" cargo build --release --target aarch64-unknown-linux-musl) && cp cli/target/aarch64-unknown-linux-musl/release/termux-wayland $OUT/termux-wayland-static
fi
# glibc: the guest layout of a distribution with glibc 2.39 or newer (Fedora 40+, Debian 13, Ubuntu 24.04); older ones take the static build
if rustup target list --installed 2>/dev/null | grep -q aarch64-unknown-linux-gnu && command -v aarch64-linux-gnu-gcc >/dev/null; then
  (cd cli && cargo build --release --target aarch64-unknown-linux-gnu) && cp cli/target/aarch64-unknown-linux-gnu/release/termux-wayland $OUT/termux-wayland-glibc
fi

echo "== app (Gradle: Kotlin + Compose Material 3 Expressive)"
[ -z "${JAVA_HOME:-}" ] && [ -d "$HOME/android/jdk/jdk-17.0.21.1+2" ] && JAVA_HOME="$HOME/android/jdk/jdk-17.0.21.1+2"   # a JDK with javac (Gradle needs one)
export ANDROID_HOME="$SDK" KEY TWL_KS_PASS JAVA_HOME
quiet "$GRADLE" --no-daemon -q -p . :app:assembleRelease
cp app/build/outputs/apk/release/app-release.apk $OUT/termux-wayland.apk
rm -f $OUT.log
ls -la $OUT/termux-wayland.apk $OUT/phone_client $OUT/clip_client $OUT/lock_client $OUT/panel_client $OUT/vinput_client $OUT/capture_client $OUT/input_client $OUT/termux-wayland
