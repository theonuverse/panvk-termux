# usage: sh run_capture.sh [region x y w h | ext]   -- runs capture_client once; its output goes to logcat (tag smoke, prefix "capture:")
cp /data/local/tmp/capture_client $HOME/capture_client && chmod +x $HOME/capture_client || { /system/bin/log -t smoke "capture: cp failed"; exit 1; }
export XDG_RUNTIME_DIR=$PREFIX/tmp WAYLAND_DISPLAY=wayland-0
env -u DISPLAY -u LD_LIBRARY_PATH $HOME/capture_client "$@" 2>&1 | while read l; do /system/bin/log -t smoke "$l"; done
