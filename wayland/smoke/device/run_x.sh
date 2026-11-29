# usage: [XW_FLAGS="..."] sh run_x.sh <label> <seconds> <x client...>
# Starts a rootful Xwayland on :7 (a window of the compositor), runs the X client(s) in it, logs (tag smoke) "<label>: ..." lines.
label=$1; secs=$2; shift 2
export XDG_RUNTIME_DIR=$PREFIX/tmp WAYLAND_DISPLAY=wayland-0
pkill Xwayland 2>/dev/null; sleep 1
rm -f $PREFIX/tmp/.X11-unix/X7 /tmp/.X11-unix/X7 2>/dev/null
mkdir -p $PREFIX/tmp/.X11-unix
(
  if [ "$GLAMOR" = 1 ]; then
    # the glamor build (surfaceless EGL, zero-copy DRI3 for X clients): needs the render-node shim and Zink in the server too
    d=$HOME/twl-shim; rm -rf $d; mkdir -p $d
    for f in libgbm.so.1 libtwl-drm.so; do cp /data/local/tmp/$f $d/$f; done; ln -sf libgbm.so.1 $d/libgbm.so
    cmp -s /data/local/tmp/libvulkan_panfrost_wl.so $PREFIX/lib/libvulkan_panfrost_wl.so || cp /data/local/tmp/libvulkan_panfrost_wl.so $PREFIX/lib/libvulkan_panfrost_wl.so
    sed 's#libvulkan_panfrost-android-aarch64.so#libvulkan_panfrost_wl.so#' $PREFIX/share/vulkan/icd.d/panfrost_icd.aarch64.json > $PREFIX/share/vulkan/wl_icd.json
    env -u DISPLAY TWL_DRM_FORCE=1 LD_PRELOAD=$d/libtwl-drm.so LD_LIBRARY_PATH=$d:$PREFIX/lib/termux-wayland/xcb XWL_EGL_PLATFORM=surfaceless \
      VK_DRIVER_FILES=$PREFIX/share/vulkan/wl_icd.json VK_ICD_FILENAMES=$PREFIX/share/vulkan/wl_icd.json MESA_LOADER_DRIVER_OVERRIDE=zink LIBGL_ALWAYS_SOFTWARE=1 PANVK_KBASE_DRI3=1 \
      $PREFIX/lib/termux-wayland/xwayland/Xwayland :7 -geometry ${XW_GEOMETRY:-1000x1500} -extension GLX $XW_FLAGS > $HOME/xwayland.log 2>&1 &
  else
    env -u DISPLAY Xwayland :7 -geometry ${XW_GEOMETRY:-1000x1500} $XW_FLAGS > $HOME/xwayland.log 2>&1 &
  fi
  xpid=$!
  n=0; while [ $n -lt 20 ] && [ ! -S $PREFIX/tmp/.X11-unix/X7 ]; do sleep 1; n=$((n+1)); done
  /system/bin/log -t smoke "$label: xserver socket after ${n}s"
  if [ "$GL" = 1 ]; then  # OpenGL in X: Zink on PanVK through its X11 WSI (driver patch 0187), as in run_gl.sh
    cmp -s /data/local/tmp/libvulkan_panfrost_wl.so $PREFIX/lib/libvulkan_panfrost_wl.so || cp /data/local/tmp/libvulkan_panfrost_wl.so $PREFIX/lib/libvulkan_panfrost_wl.so
    sed 's#libvulkan_panfrost-android-aarch64.so#libvulkan_panfrost_wl.so#' $PREFIX/share/vulkan/icd.d/panfrost_icd.aarch64.json > $PREFIX/share/vulkan/wl_icd.json
    export VK_DRIVER_FILES=$PREFIX/share/vulkan/wl_icd.json VK_ICD_FILENAMES=$PREFIX/share/vulkan/wl_icd.json LIBGL_ALWAYS_SOFTWARE=1 MESA_LOADER_DRIVER_OVERRIDE=zink PANVK_KBASE_DRI3=1
  fi
  ( DISPLAY=:7 "$@" > $HOME/xclient.log 2>&1 & )
  sleep $secs
  grep -iE "error|fail|glamor|dri3|egl|gbm" $HOME/xwayland.log | head -8 | cut -c1-200 | while read l; do /system/bin/log -t smoke "$label: xw: $l"; done
  head -8 $HOME/xclient.log | cut -c1-200 | while read l; do /system/bin/log -t smoke "$label: client: $l"; done
  pkill -f "^$1" 2>/dev/null; kill $xpid 2>/dev/null
  /system/bin/log -t smoke "$label: logdone"
) &
/system/bin/log -t smoke "$label: started"
