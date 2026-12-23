#!/bin/bash
# D-0017 game check: 0 A.D. (Fedora's 0ad, the owner's choice of test game)
# on a fixed map in the running Plasma session, its Vulkan renderer on the
# dev driver with PANVK_DEBUG=bcn (the BC images' memory, by path).
# Run in the guest while `pave start` is up:
#   bash game-0ad.sh <label> <seconds> [VAR=value ...]
#   e.g. bash game-0ad.sh exact 150
#        bash game-0ad.sh lowmem 150 panvk_bcn_lowmem=true
# GAME_ARGS="-conf=adaptivefps.session:1000" lifts the game's own 60 fps limit;
# FRAMETIME=1 logs every present to ~/logs/0ad-<label>.ft (frametime_layer.c,
# built into ~/bcn-test/layer).
# Writes ~/logs/0ad-<label>.log (the game's and the driver's output, each
# line after the seconds since start) and
# ~/logs/0ad-<label>.mem (every 5 s: seconds since start, MB used by the
# system, the game's VmRSS).
set -u
label=$1 secs=$2
shift 2
map=${MAP:-scenarios/arcadia}
log=$HOME/logs/0ad-$label.log mem=$HOME/logs/0ad-$label.mem
mkdir -p "$HOME/logs"
shell=$(pgrep -x plasmashell | head -1)
[ -n "$shell" ] || { echo "no Plasma session (pave start first)"; exit 1; }
eval "$(tr '\0' '\n' </proc/"$shell"/environ | grep -E '^(XDG_RUNTIME_DIR|WAYLAND_DISPLAY|DBUS_SESSION_BUS_ADDRESS)=' | sed 's/^/export /')"
export SDL_VIDEODRIVER=wayland PANVK_DEBUG=bcn
export VK_DRIVER_FILES=${VK_DRIVER_FILES:-$HOME/.local/share/pave-dev/icd.json}
if [ -n "${FRAMETIME:-}" ]; then
   export VK_ADD_LAYER_PATH=$HOME/bcn-test/layer VK_INSTANCE_LAYERS=VK_LAYER_PAVE_frametime
   export FRAMETIME_LOG=$HOME/logs/0ad-$label.ft
   rm -f "$FRAMETIME_LOG"
fi
: >"$mem"
t0=$(date +%s)
t0us=${EPOCHREALTIME/./}
env "$@" timeout "$secs" stdbuf -oL -eL 0ad -quickstart -conf=rendererbackend:vulkan -conf=overlay.fps:true \
   -conf=windowed:false ${GAME_ARGS:-} -autostart="$map" 2>&1 |
   while IFS= read -r l; do
      cs=$(( (${EPOCHREALTIME/./} - t0us) / 10000 ))
      printf '%d.%02d %s\n' $((cs / 100)) $((cs % 100)) "$l"
   done >"$log" &
pid=$!
while kill -0 $pid 2>/dev/null; do
   game=$(pgrep -n -f 'bin/pyrogenesis -quickstart')
   rss=$( [ -n "$game" ] && awk '/VmRSS/{print $2/1024}' /proc/"$game"/status 2>/dev/null)
   echo "$(($(date +%s) - t0)) $(free -m | awk 'NR==2{print $3}') ${rss:-0}" >>"$mem"
   sleep 5
done
wait $pid
echo "exit $? after $(($(date +%s) - t0)) s"
