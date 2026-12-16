#!/usr/bin/env bash
# Takes a snapshot of the phone's system (no root needed) into a directory of raw files,
# so a later run (after an OS update) can be compared file by file.
#   docs/phone-snapshot/collect.sh docs/phone-snapshot/raw/<label>
# Then: python3 docs/phone-snapshot/summarize.py <raw dir> > <name>.md
set -u
OUT=${1:?usage: collect.sh <output dir>}
ADB=${ADB:-/mnt/c/Users/symer/AppData/Local/Android/Sdk/platform-tools/adb.exe}
SAMPLES=${SAMPLES:-12}     # memory samples
INTERVAL=${INTERVAL:-5}    # seconds between them
mkdir -p "$OUT"; OUT=$(realpath "$OUT")
sh() { "$ADB" exec-out "$@" 2>&1 | tr -d '\r'; }
save() { local f=$1; shift; sh "$@" > "$OUT/$f"; echo "  $f"; }

echo "collecting into $OUT"
date -Iseconds > "$OUT/taken_at.txt"

# --- build, kernel, base system
save getprop.txt getprop
save uname.txt 'uname -a; echo; cat /proc/version'
save system.txt 'echo "toybox: $(toybox --version)"; echo "page_size: $(getconf PAGE_SIZE)"; echo "selinux: $(getenforce)";
  echo "uptime: $(cat /proc/uptime)"; echo "nproc: $(nproc)"; echo "art: $(dalvikvm -showversion 2>&1 | head -1)";
  echo "mksh: $KSH_VERSION"'
save cpuinfo.txt 'cat /proc/cpuinfo'
save cpufreq.txt 'for p in /sys/devices/system/cpu/cpufreq/policy*; do echo "$(basename $p) cpus=$(cat $p/related_cpus) min=$(cat $p/cpuinfo_min_freq) max=$(cat $p/cpuinfo_max_freq)"; done'
save features.txt 'pm list features'
save toybox.txt 'toybox'

# --- memory: /proc/meminfo sampled $SAMPLES times, plus one dumpsys meminfo summary
: > "$OUT/meminfo_samples.txt"
for i in $(seq 1 "$SAMPLES"); do
  echo "## sample $i $(date +%T)" >> "$OUT/meminfo_samples.txt"
  sh 'cat /proc/meminfo' >> "$OUT/meminfo_samples.txt"
  [ "$i" -lt "$SAMPLES" ] && sleep "$INTERVAL"
done
echo "  meminfo_samples.txt ($SAMPLES samples)"
save dumpsys_meminfo.txt 'dumpsys meminfo -S'

# --- graphics
save vkjson.json 'cmd gpu vkjson'
save vkprofiles.txt 'cmd gpu vkprofiles'
save surfaceflinger_gles.txt 'dumpsys SurfaceFlinger | grep -A2 -E "^EGL implementation|^GLES:"'
save gpu_libs.txt 'ls -l /vendor/lib64/egl /vendor/lib64/hw | grep -iE "mali|vulkan|gralloc|egl"; ls -l /system/lib64 | grep -iE "angle|gfxstream|vulkan"'
save mali_sysfs.txt 'ls /sys/class/misc/mali0/device/'

# --- security, verified boot
save avb.txt 'getprop | grep -iE "verifiedboot|vbmeta|verity|avb|flash.locked|secureboot|security_patch|warranty|lockstate|first_api|vndk|vendor.api_level|board.api_level"'

# --- packages: Play services, mainline modules, webview, apps of ours
save apex.txt 'pm list packages --apex-only --show-versioncode'
save packages_versions.txt 'for p in com.google.android.gms com.android.vending com.google.android.modulemetadata com.google.android.webview com.android.angle com.termux com.termux.pave com.termux.x11; do
  echo "== $p"; dumpsys package $p | grep -E "versionName=|versionCode=|lastUpdateTime=" ; done'
save ssl.txt 'ls -l /system/lib64/libssl.so /system/lib64/libcrypto.so /apex/com.android.conscrypt/lib64/ 2>&1;
  sha256sum /system/lib64/libssl.so /system/lib64/libcrypto.so 2>&1; strings /system/lib64/libcrypto.so | grep -m3 -iE "boringssl|^OpenSSL [0-9]"'
save art.txt 'dalvikvm -showversion 2>&1; getprop | grep -E "dalvik.vm|persist.sys.dalvik"; ls /apex/com.android.art/lib64 | head -80'

save apex_info.txt 'cat /apex/apex-info-list.xml'
save termux_relevant.txt 'echo "phantom monitor: $(settings get global settings_enable_monitor_phantom_procs)";
  echo "max_phantom_processes: $(device_config get activity_manager max_phantom_processes)";
  echo "dnd: $(settings get global zen_mode)"'

echo done
