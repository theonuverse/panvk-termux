# usage: [CHR_FLAGS="..."] [SHIM=0] sh run_chromium.sh <label> [url]   -- Chromium on the compositor with the render-node shim.
# Logs "<label>: started", relevant GPU/dma-buf lines of its stderr and "<label>: exit <rc>" (tag smoke).
label=${1:-chromium}; url=${2:-about:blank}
d=$HOME/twl-shim
if [ "${SHIM:-1}" = 1 ]; then
  rm -rf $d; mkdir -p $d
  for f in libgbm.so.1 libtwl-drm.so; do cp /data/local/tmp/$f $d/$f; done
  ln -sf libgbm.so.1 $d/libgbm.so
fi
pkill chromium 2>/dev/null; pkill chrome 2>/dev/null; sleep 1
rm -rf $HOME/chr-prof
export XDG_RUNTIME_DIR=$PREFIX/tmp WAYLAND_DISPLAY=wayland-0
(
  if [ "${SHIM:-1}" = 1 ]; then export LD_PRELOAD=$d/libtwl-drm.so LD_LIBRARY_PATH=$d; fi
  env -u DISPLAY -u MESA_VK_WSI_PRESENT_MODE chromium-browser --ozone-platform=wayland --no-sandbox --user-data-dir=$HOME/chr-prof --no-first-run --disable-features=Translate $CHR_FLAGS "$url" > $HOME/chromium.log 2>&1
  rc=$?
  /system/bin/log -t smoke "$label: exit $rc"
) &
/system/bin/log -t smoke "$label: started"
sleep 25
grep -iE "gbm|dmabuf|dma-buf|egl|angle|gpu|vulkan|zink|ozone|drm" $HOME/chromium.log | head -25 | while read l; do /system/bin/log -t smoke "$label: log: $l"; done
/system/bin/log -t smoke "$label: logdone"
