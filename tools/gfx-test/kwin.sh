#!/bin/sh
# kwin.sh <seconds> <command>: run a command under a KWin without a screen, and its Xwayland
# XWAYLAND=<file>: another Xwayland than the installed one
s=$1
shift
XDG_RUNTIME_DIR=$(mktemp -d "/tmp/kwin.XXXXXX")
export XDG_RUNTIME_DIR
if [ -n "${XWAYLAND:-}" ]; then
    # KWin takes the first one in PATH
    mkdir "$XDG_RUNTIME_DIR/bin" && ln -s "$XWAYLAND" "$XDG_RUNTIME_DIR/bin/Xwayland"
    PATH=$XDG_RUNTIME_DIR/bin:$PATH
fi
# KWin itself draws in software: only the test uses the GPU
export KWIN_COMPOSE=Q
timeout "$s" dbus-run-session -- kwin_wayland --virtual --width 1600 --height 1000 --no-lockscreen --no-global-shortcuts --xwayland \
    --exit-with-session "$*" 2>&1 |
    grep -v 'xkbcomp\|XKEYBOARD\|^>\|dbus-daemon\|^kwin_\|^kf\.\|^qt\.\|linux_dmabuf_feedback\|linux-dmabuf device'
rm -rf "$XDG_RUNTIME_DIR"
