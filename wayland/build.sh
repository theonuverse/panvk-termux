#!/bin/sh
# Builds out/pave.apk (Rust core, then the Kotlin + Compose app with Gradle) and the test clients for Termux (out/phone_client ...).
# Needs: Rust with the aarch64-linux-android target, NDK r30, the Android SDK (ANDROID_SDK, platform 37) and Gradle 9.3 (GRADLE, default ~/android/gradle-dist/gradle-9.3.1/bin/gradle); setup.sh installs them.
# Signing: KEY (a .jks) and TWL_KS_PASS (its password, never stored in the repo); KEY_ALIAS defaults to "alias".
# The key must be the one Termux itself is signed with, or the shared uid (and so the socket) does not work.
set -eu
cd "$(dirname "$0")"
SDK="${ANDROID_SDK:-$HOME/android/android-sdk}"
# Gradle's and Android's caches live next to the tools (setup.sh), not in the home directory.
export GRADLE_USER_HOME="${GRADLE_USER_HOME:-$HOME/android/gradle-home}" ANDROID_USER_HOME="${ANDROID_USER_HOME:-$HOME/android/android-user-home}"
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

echo "== pave command"
(cd cli && cargo build --release --target aarch64-linux-android)
cp cli/target/aarch64-linux-android/release/pave $OUT/pave
# the same command for a distribution inside Termux: static, so it needs no matching glibc
(cd cli && CARGO_TARGET_AARCH64_UNKNOWN_LINUX_MUSL_LINKER=rust-lld cargo build --release --target aarch64-unknown-linux-musl)
cp cli/target/aarch64-unknown-linux-musl/release/pave $OUT/pave-guest


echo "== app (Gradle: Kotlin + Compose Material 3 Expressive)"
# A JDK with javac (Gradle needs one): setup.sh's, unless JAVA_HOME names another.
for j in "$HOME"/android/jdk/jdk-17*; do [ -z "${JAVA_HOME:-}" ] && [ -x "$j/bin/javac" ] && JAVA_HOME="$j"; done
export ANDROID_HOME="$SDK" KEY TWL_KS_PASS JAVA_HOME
quiet "$GRADLE" --no-daemon -q -p . :app:assembleRelease
cp app/build/outputs/apk/release/app-release.apk $OUT/pave.apk
rm -f $OUT.log
ls -la $OUT/pave.apk $OUT/phone_client $OUT/clip_client $OUT/lock_client $OUT/panel_client $OUT/vinput_client $OUT/capture_client $OUT/input_client $OUT/pave $OUT/pave-guest
