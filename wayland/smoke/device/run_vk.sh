# usage: [VAR=value ...] sh run_vk.sh <label> <vkmark args...>
# Runs vkmark against the Wayland-enabled driver with a clean environment (the X11 settings from ~/.bashrc and
# leftovers of old sessions are removed; KEEP_ENV=1 keeps them) and logs the result lines to logcat (tag smoke).
label=$1; shift
bin=${BIN:-vkmark}
pkill $bin 2>/dev/null; sleep 1
cmp -s /data/local/tmp/libvulkan_panfrost_wl.so $PREFIX/lib/libvulkan_panfrost_wl.so || cp /data/local/tmp/libvulkan_panfrost_wl.so $PREFIX/lib/libvulkan_panfrost_wl.so
sed 's#libvulkan_panfrost-android-aarch64.so#libvulkan_panfrost_wl.so#' $PREFIX/share/vulkan/icd.d/panfrost_icd.aarch64.json > $PREFIX/share/vulkan/wl_icd.json
export VK_DRIVER_FILES=$PREFIX/share/vulkan/wl_icd.json VK_ICD_FILENAMES=$PREFIX/share/vulkan/wl_icd.json
export XDG_RUNTIME_DIR=$PREFIX/tmp WAYLAND_DISPLAY=wayland-0 PANVK_KBASE_DRI3=1
export VK_LOADER_DEBUG=error
if [ -n "$KEEP_ENV" ]; then
  $bin "$@" > $HOME/vk.log 2>&1
else
  env -u DISPLAY -u MESA_VK_WSI_PRESENT_MODE -u MESA_LOADER_DRIVER_OVERRIDE -u LD_LIBRARY_PATH $bin "$@" > $HOME/vk.log 2>&1
fi
rc=$?
grep -E 'FPS|Score|WARNING|Unsupported|rror|listener|present-mode' $HOME/vk.log | while read l; do /system/bin/log -t smoke "$label: $l"; done
/system/bin/log -t smoke "$label: exit $rc (NONFIFO_IMAGES=${PANVK_KBASE_WL_NONFIFO_IMAGES:-default} KEEP_ENV=${KEEP_ENV:-0})"
[ -n "$DUMP_TAIL" ] && tail -n $DUMP_TAIL $HOME/vk.log | cut -c1-200 | while read l; do /system/bin/log -t vkdump "$l"; done
