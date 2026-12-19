#!/bin/sh
# Write the commits on top of driver/mesa.lock in build/mesa to driver/patches and
# update the patch table in driver/README.md. Refuses a commit whose message lacks
# one of the headers of docs/PLAN-FEDORA-PANVK.md §6.3.
set -eu
root=$(cd "$(dirname "$0")/../.." && pwd)
mesa="$root/build/mesa"
readme="$root/driver/README.md"
lock=$(grep -v '^#' "$root/driver/mesa.lock")

commits=$(git -C "$mesa" rev-list --reverse "$lock..HEAD")
[ -n "$commits" ] || { echo "export.sh: no commits on top of $lock" >&2; exit 1; }
for c in $commits; do
    msg=$(git -C "$mesa" log -1 --format=%B "$c")
    for h in 'What:' 'Why:' 'How:' 'Reference:' 'Tested:' 'No functional change on:' 'Signed-off-by:'; do
        printf '%s\n' "$msg" | grep -q "^$h" || {
            echo "export.sh: $(git -C "$mesa" log -1 --format='%h %s' "$c"): missing '$h'" >&2
            exit 1
        }
    done
done

mkdir -p "$root/driver/patches"
rm -f "$root"/driver/patches/*.patch
git -C "$mesa" format-patch -q --no-signature --zero-commit -o "$root/driver/patches" "$lock..HEAD"

# Patches that mesa/ carries a copy of (CI compares them byte for byte, and the
# series count in the Subject changes when the series grows): refresh the copies.
for c in "$root"/mesa/0*.patch; do
    [ -e "$c" ] || continue
    cp "$root/driver/patches/$(basename "$c")" "$c"
done

table=$(mktemp)
trap 'rm -f "$table"' EXIT
{
    echo '| Patch | Subject |'
    echo '|---|---|'
    for p in "$root"/driver/patches/*.patch; do
        n=$(basename "$p")
        s=$(git mailinfo /dev/null /dev/null <"$p" | sed -n 's/^Subject: //p')
        echo "| [${n%%-*}](patches/$n) | $s |"
    done
} >"$table"
sed -i -e "/<!-- patches -->/,/<!-- \/patches -->/{/<!-- patches -->/{p;r $table
};/<!-- \/patches -->/p;d}" "$readme"
echo "$(printf '%s\n' "$commits" | wc -l) patches in driver/patches"
