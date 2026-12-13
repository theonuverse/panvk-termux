#!/bin/sh
# Copy the state of build/mesa to the guest's ~/src/mesa: one binary diff against
# the commit in driver/mesa.lock, applied to a clean checkout there.
# Usage: PW_SSH=<from the owner> scripts/driver/phone-sync.sh
# Note: stages everything in build/mesa (git add -A).
set -eu
root=$(cd "$(dirname "$0")/../.." && pwd)
lock=$(grep -v '^#' "$root/driver/mesa.lock")
d=$(mktemp)
trap 'rm -f "$d"' EXIT
git -C "$root/build/mesa" add -A
git -C "$root/build/mesa" diff --cached --binary "$lock" >"$d"
if [ ! -s "$d" ]; then
    echo "no changes against $lock"
    exit 0
fi
"$root/scripts/phone/guest.sh" "cd ~/src/mesa && git reset -q --hard $lock && git clean -fdq && git apply --index" <"$d"
