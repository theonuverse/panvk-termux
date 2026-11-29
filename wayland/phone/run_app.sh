# usage: sh run_app.sh <label> <command...>  -- starts a Wayland client in the background with a clean environment
label=$1; shift
pkill -x "$(basename "$1")" 2>/dev/null; sleep 1
export XDG_RUNTIME_DIR=$PREFIX/tmp WAYLAND_DISPLAY=wayland-0
( env -u DISPLAY -u MESA_VK_WSI_PRESENT_MODE -u MESA_LOADER_DRIVER_OVERRIDE -u LD_LIBRARY_PATH -u PANVK_KBASE_DRI3 "$@" > $HOME/app.log 2>&1; /system/bin/log -t vkres "$label: exit $?" ) &
/system/bin/log -t vkres "$label: started"
