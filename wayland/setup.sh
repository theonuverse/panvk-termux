#!/bin/sh
# Installs what build.sh needs, all under ~/android (TWL_ANDROID_DIR): a JDK 17, Gradle, the Android SDK
# (the versions CI uses) and the Kotlin compiler for the host tests. The NDK is not installed here
# (ANDROID_NDK_ROOT, see build.sh). Running it ACCEPTS the Android SDK licences for you.
# Needs curl, unzip, tar, sha256sum. Safe to run again: what is there is kept.
set -eu
DIR="${TWL_ANDROID_DIR:-$HOME/android}"
SDK="${ANDROID_SDK:-$DIR/android-sdk}"
GRADLE_VERSION=9.3.1
CMDLINE_TOOLS=commandlinetools-linux-11076708_latest.zip
KOTLIN_VERSION=2.1.20
# Everything the tools would otherwise write into the home directory stays under $DIR too.
export GRADLE_USER_HOME="$DIR/gradle-home" ANDROID_USER_HOME="$DIR/android-user-home"
mkdir -p "$DIR" "$SDK" "$GRADLE_USER_HOME" "$ANDROID_USER_HOME"
dl=$(mktemp -d "$DIR/download.XXXXXX")
trap 'rm -rf "$dl"' EXIT
fetch() { curl -fsSL --retry 3 -o "$dl/$1" "$2"; }

if ! ls "$DIR"/jdk/jdk-17*/bin/javac >/dev/null 2>&1; then
  echo "== JDK 17 (Temurin)"
  api='https://api.adoptium.net/v3/assets/latest/17/hotspot?architecture=x64&os=linux&image_type=jdk'
  fetch jdk.json "$api"
  link=$(python3 -I -c 'import json,sys;print(json.load(open(sys.argv[1]))[0]["binary"]["package"]["link"])' "$dl/jdk.json")
  sum=$(python3 -I -c 'import json,sys;print(json.load(open(sys.argv[1]))[0]["binary"]["package"]["checksum"])' "$dl/jdk.json")
  fetch jdk.tar.gz "$link"
  echo "$sum  $dl/jdk.tar.gz" | sha256sum -c --quiet
  mkdir -p "$DIR/jdk" && tar -xzf "$dl/jdk.tar.gz" -C "$DIR/jdk"
fi
JAVA_HOME=$(ls -d "$DIR"/jdk/jdk-17* | tail -1)
export JAVA_HOME

if [ ! -x "$DIR/gradle-dist/gradle-$GRADLE_VERSION/bin/gradle" ]; then
  echo "== Gradle $GRADLE_VERSION"
  url="https://services.gradle.org/distributions/gradle-$GRADLE_VERSION-bin.zip"
  fetch gradle.zip "$url"
  fetch gradle.sha256 "$url.sha256"
  echo "$(cat "$dl/gradle.sha256")  $dl/gradle.zip" | sha256sum -c --quiet
  mkdir -p "$DIR/gradle-dist" && unzip -q "$dl/gradle.zip" -d "$DIR/gradle-dist"
fi

if [ ! -x "$SDK/cmdline-tools/latest/bin/sdkmanager" ]; then
  echo "== Android command line tools"
  fetch tools.zip "https://dl.google.com/android/repository/$CMDLINE_TOOLS"
  unzip -q "$dl/tools.zip" -d "$dl/tools"
  mkdir -p "$SDK/cmdline-tools" && rm -rf "$SDK/cmdline-tools/latest"
  mv "$dl/tools/cmdline-tools" "$SDK/cmdline-tools/latest"
fi
echo "== Android SDK packages"
sdkmanager="$SDK/cmdline-tools/latest/bin/sdkmanager"
yes | "$sdkmanager" --sdk_root="$SDK" --licenses >/dev/null || true
"$sdkmanager" --sdk_root="$SDK" --channel=3 "platforms;android-37.0" "build-tools;36.0.0" >/dev/null

KOTLIN="${KOTLIN_HOME:-$DIR/kotlin}"
if [ ! -x "$KOTLIN/kotlinc/bin/kotlinc" ] && [ ! -x "$HOME/kotlin/kotlinc/bin/kotlinc" ]; then
  echo "== Kotlin compiler $KOTLIN_VERSION"
  fetch kotlin.zip "https://github.com/JetBrains/kotlin/releases/download/v$KOTLIN_VERSION/kotlin-compiler-$KOTLIN_VERSION.zip"
  mkdir -p "$KOTLIN" && unzip -q -o "$dl/kotlin.zip" -d "$KOTLIN"
fi
echo "OK: build tools in $DIR"
