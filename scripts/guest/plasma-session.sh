#!/bin/sh
# KDE Plasma from a glibc guest, nested in the Termux:Wayland compositor: kwin_wayland is a Wayland client of it (one fullscreen window), and
# plasmashell and everything else are kwin's clients. Started by `termux-wayland` for the sessions "plasma" and "guest:<distro>:plasma"
# (inside `dbus-run-session`). `startplasma-wayland` is not used: it starts kwin without --wayland-display, so kwin never nests.
#
# A phone through proot is a slow machine for desktops (system calls with a path cost ~40x), so the first start writes a light profile:
# short animations, no blur, no file indexing, no screen locker, windows start maximized. Set TWL_PLASMA_TUNE=0 to keep Plasma's own defaults.
set -u
HOST=${WAYLAND_DISPLAY:-wayland-0}
INNER=wayland-1
RT=${XDG_RUNTIME_DIR:?XDG_RUNTIME_DIR is not set}
export XDG_CURRENT_DESKTOP=KDE XDG_SESSION_DESKTOP=KDE KDE_FULL_SESSION=true KDE_SESSION_VERSION=6 XDG_SESSION_TYPE=wayland

tune() {
    marker="${XDG_CONFIG_HOME:-$HOME/.config}/termux-wayland/plasma-tuned"
    [ "${TWL_PLASMA_TUNE:-1}" = 1 ] && [ ! -f "$marker" ] || return 0
    w() { kwriteconfig6 --file "$1" --group "$2" --key "$3" "$4" 2>/dev/null; }
    w kdeglobals KDE AnimationDurationFactor 0.3
    w kwinrc Plugins blurEnabled false
    w kwinrc Plugins contrastEnabled false
    w kwinrc Compositing LatencyPolicy Low
    w kscreenlockerrc Daemon Autolock false
    w kscreenlockerrc Daemon LockOnResume false
    w baloofilerc "Basic Settings" Indexing-Enabled false
    # a phone screen: normal windows open maximized (a KWin window rule, "apply initially": the user can still resize them)
    if ! grep -q "phone-maximize" "${XDG_CONFIG_HOME:-$HOME/.config}/kwinrulesrc" 2>/dev/null; then
        w kwinrulesrc General count 1
        w kwinrulesrc General rules 1
        w kwinrulesrc 1 Description "phone-maximize: normal windows start maximized"
        w kwinrulesrc 1 wmclass ".*"
        w kwinrulesrc 1 wmclassmatch 3
        w kwinrulesrc 1 types 1
        w kwinrulesrc 1 maximizehoriz true
        w kwinrulesrc 1 maximizehorizrule 3
        w kwinrulesrc 1 maximizevert true
        w kwinrulesrc 1 maximizevertrule 3
    fi
    # the GNOME file indexer is pulled in by the file dialogs and scans the home directory: through proot that is minutes of CPU
    d="${XDG_DATA_HOME:-$HOME/.local/share}/dbus-1/services"
    mkdir -p "$d"
    for n in org.freedesktop.Tracker3.Miner.Files org.freedesktop.Tracker3.Miner.Extract org.freedesktop.LocalSearch3 org.freedesktop.Tracker3.Miner.FS; do
        printf '[D-BUS Service]\nName=%s\nExec=/bin/false\n' "$n" > "$d/$n.service"
    done
    mkdir -p "$(dirname "$marker")" && date > "$marker"
}
tune

kwin_wayland --wayland-display "$HOST" --socket "$INNER" --xwayland --no-lockscreen &
KWIN=$!

# kwin's window shows once its compositing runs; then it takes the whole screen
i=0
until termux-wayland status 2>/dev/null | grep -q "KDE Wayland Compositor"; do
    kill -0 "$KWIN" 2>/dev/null || { echo "kwin_wayland ended before it showed a window" >&2; exit 1; }
    i=$((i + 1)); [ "$i" -gt 150 ] && { echo "kwin_wayland did not show a window" >&2; exit 1; }
    sleep 0.5
done
termux-wayland wm window:fullscreen >/dev/null 2>&1

export WAYLAND_DISPLAY="$INNER"
# the socket is listening a moment before kwin answers on it
n=0
until plasmashell; do
    n=$((n + 1)); [ "$n" -gt 5 ] && break
    kill -0 "$KWIN" 2>/dev/null || break
    sleep 2
done &
# The first use of the launcher loads its QML and a thousand icon files through proot (about 0.7 s); open and close it once now, while nobody is
# waiting, so the first tap on it is as quick as the later ones. (The compositor's cache and the page cache keep what this loads.)
(
    i=0
    until gdbus call --session --dest org.kde.plasmashell --object-path /PlasmaShell --method org.kde.PlasmaShell.activateLauncherMenu >/dev/null 2>&1; do
        i=$((i + 1)); [ "$i" -gt 40 ] && exit 0
        sleep 2
    done
    sleep 3
    gdbus call --session --dest org.kde.plasmashell --object-path /PlasmaShell --method org.kde.PlasmaShell.activateLauncherMenu >/dev/null 2>&1
) &
wait "$KWIN"
