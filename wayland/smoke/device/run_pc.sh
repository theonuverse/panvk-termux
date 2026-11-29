# usage: sh run_pc.sh <shm|dmabuf>   -- starts phone_client in the background; its output lines go to logcat (tag smoke)
mode=$1
pkill phone_client 2>/dev/null; sleep 1
cp /data/local/tmp/phone_client $HOME/phone_client && chmod +x $HOME/phone_client || { /system/bin/log -t smoke "pc-$mode: cp failed"; exit 1; }
export XDG_RUNTIME_DIR=$PREFIX/tmp WAYLAND_DISPLAY=wayland-0
( env -u DISPLAY -u MESA_VK_WSI_PRESENT_MODE -u MESA_LOADER_DRIVER_OVERRIDE -u LD_LIBRARY_PATH $HOME/phone_client "$mode" 2>&1 | while read l; do /system/bin/log -t smoke "pc-$mode: $l"; done ) &
/system/bin/log -t smoke "pc-$mode: started"
