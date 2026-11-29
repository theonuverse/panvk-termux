# usage: [CHR_FLAGS="..."] [SHIM=0] sh run_chromium.sh <label> [url]   -- Chromium on the compositor with the render-node shim.
# Logs "<label>: started", relevant GPU/dma-buf lines of its stderr and "<label>: exit <rc>" (tag smoke).
label=${1:-chromium}; url=${2:-about:blank}
# "testpage": a local page with a blue background and a bar that moves all the time (compositing and raster on the GPU, no network needed)
if [ "$url" = testpage ]; then
  cat > $HOME/twl-test.html <<'H'
<!doctype html><html><body style="margin:0;background:#2040a0;overflow:hidden">
<style>@keyframes m{from{transform:translateX(0)}to{transform:translateX(70vw)}}
#b{position:absolute;top:30vh;left:5vw;width:20vw;height:20vh;background:#ffd000;animation:m 1.5s linear infinite alternate;will-change:transform}</style>
<div id="b"></div><canvas id="c" width="400" height="300" style="position:absolute;bottom:5vh;left:5vw"></canvas>
<script>const c=document.getElementById('c').getContext('2d');let t=0;(function f(){c.fillStyle='hsl('+(t++*3%360)+',80%,50%)';c.fillRect(0,0,400,300);requestAnimationFrame(f)})()</script>
</body></html>
H
  url=file://$HOME/twl-test.html
fi
d=$HOME/twl-shim
if [ "${SHIM:-1}" = 1 ]; then
  rm -rf $d; mkdir -p $d
  for f in libgbm.so.1 libtwl-drm.so; do cp /data/local/tmp/$f $d/$f; done
  ln -sf libgbm.so.1 $d/libgbm.so
fi
pkill chromium 2>/dev/null; pkill chrome 2>/dev/null; sleep 1
# the Wayland-enabled driver (as in run_vk.sh) and, for OpenGL, Mesa's Zink on PanVK (driver patch 0187)
cmp -s /data/local/tmp/libvulkan_panfrost_wl.so $PREFIX/lib/libvulkan_panfrost_wl.so || cp /data/local/tmp/libvulkan_panfrost_wl.so $PREFIX/lib/libvulkan_panfrost_wl.so
sed 's#libvulkan_panfrost-android-aarch64.so#libvulkan_panfrost_wl.so#' $PREFIX/share/vulkan/icd.d/panfrost_icd.aarch64.json > $PREFIX/share/vulkan/wl_icd.json
rm -rf $HOME/chr-prof
export XDG_RUNTIME_DIR=$PREFIX/tmp WAYLAND_DISPLAY=wayland-0
(
  if [ "${SHIM:-1}" = 1 ]; then export LD_PRELOAD=$d/libtwl-drm.so LD_LIBRARY_PATH=$d; fi
  export VK_DRIVER_FILES=$PREFIX/share/vulkan/wl_icd.json VK_ICD_FILENAMES=$PREFIX/share/vulkan/wl_icd.json PANVK_KBASE_DRI3=1
  [ "${ZINK:-1}" = 1 ] && export LIBGL_ALWAYS_SOFTWARE=1 MESA_LOADER_DRIVER_OVERRIDE=zink
  env -u DISPLAY -u MESA_VK_WSI_PRESENT_MODE chromium-browser --ozone-platform=wayland --no-sandbox --user-data-dir=$HOME/chr-prof --no-first-run --disable-features=Translate $CHR_FLAGS "$url" > $HOME/chromium.log 2>&1
  rc=$?
  /system/bin/log -t smoke "$label: exit $rc"
) &
/system/bin/log -t smoke "$label: started"
sleep ${WAIT:-25}
grep -iE "gbm|dmabuf|dma-buf|egl|angle|gpu|vulkan|zink|ozone|drm" $HOME/chromium.log | head -25 | while read l; do /system/bin/log -t smoke "$label: log: $l"; done
/system/bin/log -t smoke "$label: logdone"
