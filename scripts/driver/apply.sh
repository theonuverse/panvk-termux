#!/bin/sh
# Apply driver/patches to build/mesa (fetch.sh first): one commit per patch, on the pave/<date> branch.
# Stops at the first patch that does not apply and says which one.
set -eu
root=$(cd "$(dirname "$0")/../.." && pwd)
mesa="$root/build/mesa"
lock=$(grep -v '^#' "$root/driver/mesa.lock")

[ -d "$mesa/.git" ] || { echo "apply.sh: run fetch.sh first" >&2; exit 1; }
if [ "$(git -C "$mesa" rev-parse HEAD)" != "$lock" ] || [ -n "$(git -C "$mesa" status --porcelain)" ]; then
    echo "apply.sh: $mesa must be clean and at $lock (the branch may hold patches already)" >&2
    exit 1
fi
for p in "$root"/driver/patches/*.patch; do
    [ -e "$p" ] || break
    if ! git -C "$mesa" am -q --3way "$p"; then
        echo "apply.sh: ${p#"$root"/} does not apply; fix it in $mesa, then 'git am --continue'" >&2
        exit 1
    fi
done
git -C "$mesa" log --oneline "$lock..HEAD"
