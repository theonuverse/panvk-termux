#!/bin/sh
# Builds the Mesa tree for Termux: pinned Mesa + the driver repo's series (p0175) + our patches/mesa/*.patch.
# Usage: scripts/prepare-tree.sh [driver-repo]   (default ../panvk-kbase-android, a clone of zenithblue-oss/panvk-kbase-android)
# Result: <driver-repo>/work/mesa, one commit per patch. Any offset, fuzz or conflict stops the script.
set -eu
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
DRV="$(cd "${1:-$ROOT/../panvk-kbase-android}" && pwd)"
MESA="$DRV/work/mesa"
PIN="$(python3 -c "import json;print(json.load(open('$DRV/sources.lock'))['mesaCommit'])")"
if [ ! -d "$MESA/.git" ]; then
  mkdir -p "$DRV/work"
  git clone --no-checkout "$(python3 -c "import json;print(json.load(open('$DRV/sources.lock'))['mesaRepo'])")" "$MESA"
fi
git -C "$MESA" -c advice.detachedHead=false checkout -q -f "$PIN"
git -C "$MESA" clean -qfdx
git -C "$MESA" config user.name "${GIT_AUTHOR_NAME:-panvk-termux}"
git -C "$MESA" config user.email "${GIT_AUTHOR_EMAIL:-panvk-termux@localhost}"
sh "$DRV/scripts/prepare-rc5-tree.sh" --mesa "$MESA"
for p in $(ls "$ROOT"/patches/mesa/*.patch | sort); do
  OUT="$(git -C "$MESA" apply --check -v "$p" 2>&1)" || { echo "$OUT" >&2; echo "PATCH-DRIFT: $p" >&2; exit 1; }
  if echo "$OUT" | grep -qiE 'offset|fuzz'; then echo "$OUT" >&2; echo "PATCH-DRIFT (offset): $p" >&2; exit 1; fi
  git -C "$MESA" apply "$p"
  git -C "$MESA" add -A
  git -C "$MESA" commit -q --no-verify -m "termux: $(basename "$p")"
  echo "applied $(basename "$p")"
done
echo "OK: $MESA at $(git -C "$MESA" rev-parse --short HEAD)"
