# logs which tools exist in Termux (tag smoke): "tool <name>: <path>|no"
for b in vkmark vkcube foot xfce4-terminal mousepad pkill chromium chromium-browser electron code-oss code firefox gtk4-demo gtk4-widget-factory gtk3-demo xwayland Xwayland Xvfb xterm xeyes glxgears eglgears_wayland es2gears_wayland glmark2-es2-wayland glmark2 grim slurp wtype ydotool waybar wofi xfce4-panel fcitx5 wl-copy wl-paste weston-terminal wayland-info wlr-randr proot-distro dbus-launch; do
  p=$(command -v $b 2>/dev/null); /system/bin/log -t smoke "tool $b: ${p:-no}"
done
/system/bin/log -t smoke "tool done"
