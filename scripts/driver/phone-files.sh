#!/bin/sh
# Copy only the files that differ from the guest's ~/src/mesa and build there: seconds
# instead of the minutes after phone-sync.sh, which resets the tree and its times.
# Usage: PW_SSH=<from the owner> scripts/driver/phone-files.sh [build-dir ...]
#   build-dir: names in ~/build (default mesa-dev; mesa-rel for speed, mesa-panthor)
# BASE: the commit the guest's tree is known to hold or to be newer than (default: mesa.lock).
# With the compile helpers up (scripts/phone/farm.sh start) it uses them.
set -eu
root=$(cd "$(dirname "$0")/../.." && pwd)
m=$root/build/mesa
base=${BASE:-$(grep -v '^#' "$root/driver/mesa.lock")}
[ $# -gt 0 ] || set -- mesa-dev
list=$(mktemp)
trap 'rm -f "$list"' EXIT
{ git -C "$m" diff --name-only --diff-filter=d "$base"; git -C "$m" ls-files -o --exclude-standard; } | sort -u >"$list"
gone=$(git -C "$m" diff --name-only --diff-filter=D "$base" | tr '\n' ' ')
tar -C "$m" -czf - -T "$list" | "$root/scripts/phone/guest.sh" "
set -e
t=\$(mktemp -d); tar -C \$t -xzf -; cd \$t
find . -type f | while read -r f; do
    cmp -s \"\$f\" ~/src/mesa/\"\$f\" && continue
    mkdir -p ~/src/mesa/\"\$(dirname \"\$f\")\"; cat \"\$f\" >~/src/mesa/\"\$f\"; echo \"copied \$f\"
done
rm -rf \$t
cd ~/src/mesa; for f in $gone; do rm -f \"\$f\"; done
j=3
if ls ~/kwin/farm/ready.* >/dev/null 2>&1; then export PATH=~/kwin/farm/bin:\$PATH; j=7; fi
for b in $*; do
    [ \$b = mesa-rel ] && export PATH=~/build/reltools:\$PATH
    old=\$(stat -c %Y ~/build/\$b/src/panfrost/vulkan/libvulkan_panfrost.so 2>/dev/null || echo 0)
    ninja -C ~/build/\$b -j\$j src/panfrost/vulkan/libvulkan_panfrost.so >/tmp/pave-ninja-\$b.log 2>&1 || {
        grep -E 'error:|undefined reference|ERROR' -A4 /tmp/pave-ninja-\$b.log | head -60; echo \"\$b: BUILD FAILED\"; exit 1; }
    grep -E 'warning:' /tmp/pave-ninja-\$b.log | grep -v _stack_regions | head -20 || true
    new=\$(stat -c %Y ~/build/\$b/src/panfrost/vulkan/libvulkan_panfrost.so)
    [ \$new -gt \$old ] && echo \"\$b: new driver\" || echo \"\$b: driver unchanged\"
done"
