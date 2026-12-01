#!/bin/bash
# Runs the Wayland test suite.
#   scripts/test.sh            host protocol tests (lavapipe) + Android cross-check
#   scripts/test.sh --quick    skip the tests that need the Vulkan renderer (names start with gpu_)
#   scripts/test.sh --device   also run the on-device smoke runner (wayland/smoke/run.py, needs the phone)
# Exit code 1 if anything failed.
set -u
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
quick=0; device=0
for a in "$@"; do
  case "$a" in
    --quick) quick=1 ;;
    --device) device=1 ;;
    *) echo "usage: $0 [--quick] [--device]" >&2; exit 2 ;;
  esac
done
fail=0
cd "$ROOT/wayland/core" || exit 2
LOG="$(mktemp)"; trap 'rm -f "$LOG"' EXIT

echo "== host tests"
if [ $quick = 1 ]; then cargo test -- --skip gpu_ >"$LOG" 2>&1; else cargo test >"$LOG" 2>&1; fi
rc=$?
read -r passed failed ignored < <(awk '/^test result:/ {p+=$4; f+=$6; i+=$8} END {print p+0, f+0, i+0}' "$LOG")
echo "   passed $passed, failed $failed, ignored $ignored"
if [ $rc -ne 0 ] || [ "$failed" != 0 ]; then
  grep -E "^test .*FAILED|^error|panicked at|^failures:" -A3 "$LOG" | head -40
  fail=1
fi

echo "== Kotlin gesture/key logic (host JVM): trackpad, sticky modifiers"
KC="${KOTLIN_HOME:-$HOME/kotlin}/kotlinc/bin/kotlinc"
if [ -x "$KC" ] && command -v java >/dev/null; then
  A="$ROOT/wayland/app"
  for pair in "TouchInput.kt:TrackpadTest.kt" "StickyKeys.kt:StickyKeysTest.kt" "SettingsModel.kt:SettingsModelTest.kt" "TwlConfig.kt:TwlConfigTest.kt" "KeyboardPolicy.kt:KeyboardPolicyTest.kt"; do
    KT="$(mktemp -d)"
    if "$KC" "$A/src/com/termux/wayland/${pair%%:*}" "$A/test/${pair##*:}" -include-runtime -d "$KT/t.jar" >"$KT/log" 2>&1 && java -jar "$KT/t.jar" >"$KT/out" 2>&1; then
      echo "   ${pair##*:}: $(tail -1 "$KT/out")"
    else
      grep -v -E 'WARNING|^$' "$KT/log" "$KT/out" | head -20; fail=1
    fi
    rm -rf "$KT"
  done
else
  echo "   skipped (no kotlinc)"
fi

echo "== termux-wayland command (config, session handling, text UI rendering)"
if out="$(cd "$ROOT/wayland/cli" && cargo test 2>&1)"; then
  echo "   $(grep -E '^test result' <<<"$out" | tail -1)"
else
  echo "$out" | tail -20; fail=1
fi

echo "== android cross-check (aarch64-linux-android, must be warning free)"
if out="$(cargo check --target aarch64-linux-android --lib --examples 2>&1)" && ! grep -qE '^(warning|error)' <<<"$out"; then
  echo "   clean"
else
  echo "$out" | grep -E '^(warning|error)' -A6 | head -30
  fail=1
fi

echo "== render-node shim (host build: fake /dev/dri/renderD128 as libdrm sees it, bionic and glibc builds compile)"
shimfail=0
if out="$("$ROOT/scripts/build-shim.sh" host 2>&1)"; then
  d="$ROOT/wayland/out/shim/host"
  for case in "TWL_DRM_FORCE=1:active" "TWL_DRM_APPS=shimhost:active" "TWL_DRM_FORCE=1 TWL_DRM=0:inactive" "TWL_UNUSED=1:inactive"; do
    mode=${case##*:}; e=${case%:*}
    # shellcheck disable=SC2086
    env $e LD_PRELOAD="$d/libtwl-drm.so" "$d/shimhost" "$mode" >"$LOG.shim" 2>&1 || { echo "   FAILED ($e, $mode)"; cat "$LOG.shim"; shimfail=1; }
  done
  # the stat/access answer cache of the proot guests answers repeated questions from memory and keeps errno and data right
  c="$ROOT/wayland/out/shim/cache"; mkdir -p "$c"
  if cc -o "$c/cachetest" "$ROOT/wayland/shim/test_cache.c" -ldl && [ "$(TWL_STAT_CACHE=1 LD_PRELOAD="$d/libtwl-drm.so" "$c/cachetest" 2>&1 | head -1 | cut -c1-8)" = "cache-ok" ]; then :; else echo "   FAILED (stat cache)"; TWL_STAT_CACHE=1 LD_PRELOAD="$d/libtwl-drm.so" "$c/cachetest" 2>&1 | head -3; shimfail=1; fi
  # a library initialised before the shim must be able to use the hooked functions (it crashed dbus-daemon once)
  e="$ROOT/wayland/out/shim/early"; mkdir -p "$e"
  if cc -shared -fPIC -DLATE -o "$e/liblate.so" "$ROOT/wayland/shim/test_early.c" && cc -o "$e/early" "$ROOT/wayland/shim/test_early.c" -L"$e" -llate -Wl,-rpath,"$e" \
     && [ "$(LD_PRELOAD="$d/libtwl-drm.so" "$e/early" 2>&1)" = "early-ok" ]; then :; else echo "   FAILED (a library initialised before the shim crashes)"; shimfail=1; fi
  "$ROOT/scripts/build-shim.sh" glibc >"$LOG.shim" 2>&1 || { echo "   glibc build FAILED"; tail -5 "$LOG.shim"; shimfail=1; }
  "$ROOT/scripts/build-shim.sh" bionic >"$LOG.shim" 2>&1 || { echo "   bionic build FAILED"; tail -5 "$LOG.shim"; shimfail=1; }
  rm -f "$LOG.shim"
else
  echo "$out" | tail -8; shimfail=1
fi
[ $shimfail = 0 ] && echo "   ok" || fail=1

echo "== smoke runner self-tests (screenshot and logcat analysis)"
if out="$(python3 -m unittest discover -s "$ROOT/wayland/smoke" -p 'test_*.py' 2>&1)"; then
  echo "   $(tail -n 3 <<<"$out" | head -n 1)"
else
  echo "$out" | tail -n 15
  fail=1
fi

echo "== no gimmicks (the owner's rule: behave like real XFCE, nothing of our own)"
bad=$(grep -rIn -i -E "Mode::Tiling|Mode::Full|fn set_wallpaper|wallpaper_texture|desktop_menu_out|DesktopEntries|\"mode:(tiling|full|floating)|Windowed|cycleWindowMode" \
  "$ROOT/wayland/core/src" "$ROOT/wayland/cli/src" "$ROOT/wayland/app/src" 2>/dev/null | head -5)
if [ -n "$bad" ]; then echo "   a removed feature came back:"; echo "$bad"; fail=1; else echo "   ok"; fi

echo "== clippy (informational)"
n=$(cargo clippy --target aarch64-linux-android --lib 2>&1 | grep -c '^warning')
echo "   $n warning(s)"

if [ $device = 1 ]; then
  echo "== on-device smoke"
  python3 "$ROOT/wayland/smoke/run.py" || fail=1
fi

[ $fail = 0 ] && echo "ALL OK" || echo "FAILED"
exit $fail
