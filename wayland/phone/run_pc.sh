pkill phone_client 2>/dev/null; sleep 1
cp /data/local/tmp/phone_client $HOME/phone_client && chmod +x $HOME/phone_client || { echo "cp failed"; exit 1; }
export XDG_RUNTIME_DIR=$PREFIX/tmp WAYLAND_DISPLAY=wayland-0
($HOME/phone_client "$1" > $HOME/pc.log 2>&1 &)
echo started
