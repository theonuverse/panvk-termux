#!/bin/sh
# Clone upstream Mesa into build/mesa, check out the commit in driver/mesa.lock
# and create the branch the patch series is applied to (pave/<commit date>).
# Refuses to run on a tree with uncommitted changes.
#   SHALLOW=1  fetch only the locked commit, without history (CI: seconds instead of
#              minutes). Rebasing onto a newer commit wants the default blobless clone.
set -eu
root=$(cd "$(dirname "$0")/../.." && pwd)
mesa="$root/build/mesa"
lock=$(grep -v '^#' "$root/driver/mesa.lock")
url=$(sed -n 's/^# url: *//p' "$root/driver/mesa.lock")

if [ ! -d "$mesa/.git" ] && [ -n "${SHALLOW:-}" ]; then
    git init -q "$mesa"
    git -C "$mesa" remote add origin "$url"
    git -C "$mesa" fetch -q --depth 1 origin "$lock"
elif [ ! -d "$mesa/.git" ]; then
    git clone --filter=blob:none --no-checkout "$url" "$mesa"
elif [ -n "$(git -C "$mesa" status --porcelain)" ]; then
    echo "fetch.sh: $mesa has uncommitted changes" >&2
    exit 1
fi
git -C "$mesa" cat-file -e "$lock^{commit}" 2>/dev/null || git -C "$mesa" fetch -q origin "$lock"
branch="pave/$(git -C "$mesa" log -1 --format=%cs "$lock")"
if git -C "$mesa" rev-parse -q --verify "refs/heads/$branch" >/dev/null; then
    echo "fetch.sh: branch $branch exists, leaving it as it is"
    git -C "$mesa" checkout -q "$branch"
else
    git -C "$mesa" checkout -q -b "$branch" "$lock"
fi
echo "Mesa $lock on $branch in $mesa"
