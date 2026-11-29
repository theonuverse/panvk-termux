#!/bin/sh
# Installs what build.sh needs into $HOME: Android SDK (platform 35, build-tools 35.0.0) and the Kotlin compiler.
# Running it ACCEPTS the Android SDK licenses (sdkmanager --licenses) for you. Needs Java 17+, curl, unzip.
set -eu
SDK="${ANDROID_SDK:-$HOME/android-sdk}"
KOTLIN="${KOTLIN_HOME:-$HOME/kotlin}"
mkdir -p "$SDK"
if [ ! -x "$SDK/cmdline-tools/latest/bin/sdkmanager" ]; then
  curl -fL -o /tmp/cmdline-tools.zip https://dl.google.com/android/repository/commandlinetools-linux-11076708_latest.zip
  rm -rf "$SDK/cmdline-tools" /tmp/ct && mkdir -p /tmp/ct && unzip -q /tmp/cmdline-tools.zip -d /tmp/ct
  mkdir -p "$SDK/cmdline-tools" && mv /tmp/ct/cmdline-tools "$SDK/cmdline-tools/latest"
fi
yes | "$SDK/cmdline-tools/latest/bin/sdkmanager" --sdk_root="$SDK" --licenses >/dev/null || true
"$SDK/cmdline-tools/latest/bin/sdkmanager" --sdk_root="$SDK" "platforms;android-35" "build-tools;35.0.0"
if [ ! -x "$KOTLIN/kotlinc/bin/kotlinc" ]; then
  curl -fL -o /tmp/kotlin.zip https://github.com/JetBrains/kotlin/releases/download/v2.1.20/kotlin-compiler-2.1.20.zip
  mkdir -p "$KOTLIN" && unzip -q -o /tmp/kotlin.zip -d "$KOTLIN"
fi
echo "OK: SDK in $SDK, Kotlin in $KOTLIN/kotlinc"
