# usage: sh run_lock.sh   -- starts lock_client in the background; its output lines go to logcat (tag smoke, prefix "lock:")
pkill lock_client 2>/dev/null; sleep 1
cp /data/local/tmp/lock_client $HOME/lock_client && chmod +x $HOME/lock_client || { /system/bin/log -t smoke "lock: cp failed"; exit 1; }
export XDG_RUNTIME_DIR=$PREFIX/tmp WAYLAND_DISPLAY=wayland-0
( env -u DISPLAY -u MESA_VK_WSI_PRESENT_MODE -u MESA_LOADER_DRIVER_OVERRIDE -u LD_LIBRARY_PATH $HOME/lock_client 2>&1 | while read l; do /system/bin/log -t smoke "lock: $l"; done ) &
/system/bin/log -t smoke "lock: started"
