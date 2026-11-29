# usage: sh run_clip.sh <set|get> [word]   -- starts clip_client in the background; its output lines go to logcat (tag smoke)
mode=$1; word=$2
pkill clip_client 2>/dev/null; sleep 1
cp /data/local/tmp/clip_client $HOME/clip_client && chmod +x $HOME/clip_client || { /system/bin/log -t smoke "clip-$mode: cp failed"; exit 1; }
export XDG_RUNTIME_DIR=$PREFIX/tmp WAYLAND_DISPLAY=wayland-0
( env -u DISPLAY -u MESA_VK_WSI_PRESENT_MODE -u MESA_LOADER_DRIVER_OVERRIDE -u LD_LIBRARY_PATH $HOME/clip_client "$mode" "$word" 2>&1 | while read l; do /system/bin/log -t smoke "clip-$mode: $l"; done ) &
/system/bin/log -t smoke "clip-$mode: started"
