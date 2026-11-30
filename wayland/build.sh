#!/bin/sh
# Builds out/termux-wayland.apk (Rust core + Kotlin app, no Gradle) and out/phone_client (test client for Termux).
# Needs: Rust with the aarch64-linux-android target, NDK r30, and the SDK/Kotlin from ./setup.sh.
# Signing: KEY (a .jks) and TWL_KS_PASS (its password, never stored in the repo); KEY_ALIAS defaults to "alias".
# The key must be the one Termux itself is signed with, or the shared uid (and so the socket) does not work.
set -eu
cd "$(dirname "$0")"
SDK="${ANDROID_SDK:-$HOME/android-sdk}"
BT="$SDK/build-tools/35.0.0"
JAR="$SDK/platforms/android-35/android.jar"
KOTLINC="${KOTLIN_HOME:-$HOME/kotlin}/kotlinc/bin/kotlinc"
STDLIB="${KOTLIN_HOME:-$HOME/kotlin}/kotlinc/lib/kotlin-stdlib.jar"
NDK="${ANDROID_NDK_ROOT:-/opt/android-sdk/ndk/android-ndk-r30}"
KEY="${KEY:-$HOME/panvk-termux-archive/wl-src/testkey.jks}"
: "${TWL_KS_PASS:?set TWL_KS_PASS to the keystore password}"
for f in "$BT/aapt2" "$JAR" "$KOTLINC" "$KEY"; do [ -e "$f" ] || { echo "missing $f (run ./setup.sh, set KEY)" >&2; exit 1; }; done
export CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER="$NDK/toolchains/llvm/prebuilt/linux-x86_64/bin/aarch64-linux-android29-clang"

# Runs a command with its noise (JVM native-access and R8 "kotlin metadata" warnings) hidden; shows everything if it fails.
quiet() {
  if ! "$@" >"$OUT.log" 2>&1; then cat "$OUT.log" >&2; return 1; fi
  grep -vE 'WARNING:|Unexpected error while reading|parsing kotlin metadata|^$' "$OUT.log" >&2 || true
}

OUT=out; rm -rf $OUT; mkdir -p $OUT/classes $OUT/apk/lib/arm64-v8a

echo "== rust core"
(cd core && cargo build --release --target aarch64-linux-android --lib --example phone_client --example clip_client --example lock_client --example panel_client --example vinput_client --example capture_client)
cp core/target/aarch64-linux-android/release/libtwl_core.so $OUT/apk/lib/arm64-v8a/
cp core/target/aarch64-linux-android/release/examples/phone_client $OUT/phone_client
cp core/target/aarch64-linux-android/release/examples/clip_client $OUT/clip_client
cp core/target/aarch64-linux-android/release/examples/lock_client $OUT/lock_client
cp core/target/aarch64-linux-android/release/examples/panel_client $OUT/panel_client
cp core/target/aarch64-linux-android/release/examples/vinput_client $OUT/vinput_client
cp core/target/aarch64-linux-android/release/examples/capture_client $OUT/capture_client

echo "== kotlin"
quiet "$KOTLINC" -no-stdlib -cp "$JAR:$STDLIB" -d $OUT/classes app/src/com/termux/wayland/*.kt
quiet "$BT/d8" --release --min-api 29 --lib "$JAR" --output $OUT/apk $OUT/classes/com/termux/wayland/*.class "$STDLIB"

echo "== apk"
"$BT/aapt2" compile --dir app/res -o $OUT/res.zip
"$BT/aapt2" link --manifest app/AndroidManifest.xml -I "$JAR" --min-sdk-version 29 --target-sdk-version 34 -o $OUT/base.apk $OUT/res.zip
(cd $OUT/apk && zip -q -r ../base.apk classes.dex lib)
"$BT/zipalign" -f -p 4 $OUT/base.apk $OUT/aligned.apk
quiet "$BT/apksigner" sign --ks "$KEY" --ks-key-alias "${KEY_ALIAS:-alias}" --ks-pass env:TWL_KS_PASS --out $OUT/termux-wayland.apk $OUT/aligned.apk
rm -f $OUT/base.apk $OUT/aligned.apk $OUT.log
ls -la $OUT/termux-wayland.apk $OUT/phone_client $OUT/clip_client $OUT/lock_client $OUT/panel_client $OUT/vinput_client $OUT/capture_client
