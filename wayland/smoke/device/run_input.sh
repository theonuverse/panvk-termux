# usage: sh run_input.sh <tablet|dnd>   -- starts input_client in the background; its output lines go to logcat (tag smoke, prefix "input-<mode>:")
mode=$1
pkill input_client 2>/dev/null; sleep 1
cp /data/local/tmp/input_client $HOME/input_client && chmod +x $HOME/input_client || { /system/bin/log -t smoke "input-$mode: cp failed"; exit 1; }
export XDG_RUNTIME_DIR=$PREFIX/tmp WAYLAND_DISPLAY=wayland-0
( env -u DISPLAY -u MESA_VK_WSI_PRESENT_MODE -u MESA_LOADER_DRIVER_OVERRIDE -u LD_LIBRARY_PATH $HOME/input_client "$mode" 2>&1 | while read l; do /system/bin/log -t smoke "input-$mode: $l"; done ) &
/system/bin/log -t smoke "input-$mode: started"
