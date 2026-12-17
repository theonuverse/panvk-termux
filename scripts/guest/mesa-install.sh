#!/bin/sh
# Install the patched Fedora `mesa` RPMs (CI: .github/workflows/mesa-rpm.yml) in the Fedora
# guest, as the guest user, and exclude mesa* from updates. See mesa/README.md.
#
# Usage: mesa-install.sh [--dry-run] <directory with the .pave1 RPMs>
# Installs the packages of the mesa build whose names are installed already (those made from
# the mesa source package), all of them:
# they require each other at the exact version-release. --dry-run only lists them.
set -eu

dry=
[ "${1:-}" != --dry-run ] || { dry=1; shift; }
dir=${1:?usage: mesa-install.sh [--dry-run] <directory with the .pave1 RPMs>}
# once mesa* is excluded from updates (below), dnf only sees these RPMs with the exclusion lifted;
# the exclusion is added last, and a later run works the same way
lift='--setopt=disable_excludes=*'

files=
# only the packages of the mesa source package (not mesa-demos, mesa-libGLU: other sources)
for name in $(rpm -qa --qf '%{name} %{sourcerpm}\n' | awk '$2 ~ /^mesa-[0-9]/ {print $1}'); do
    f=$(ls "$dir"/"$name"-[0-9]*.pave1.*.rpm 2>/dev/null) || {
        echo "mesa-install: no .pave1 package for $name in $dir" >&2
        exit 1
    }
    files="$files $f"
done
echo "packages:$files" | tr ' ' '\n'
[ -z "$dry" ] || exit 0

# shellcheck disable=SC2086  # a list of paths without spaces
if rpm -q $(rpm -qp --qf '%{nevra}\n' $files) >/dev/null 2>&1; then
    sudo dnf reinstall -y "$lift" $files
else
    sudo dnf install -y "$lift" $files
fi
conf=/etc/dnf/dnf.conf
if ! grep -q '^excludepkgs=.*mesa' "$conf"; then
    if grep -q '^excludepkgs=' "$conf"; then
        sudo sed -i 's/^excludepkgs=.*/&,mesa*/' "$conf"
    else
        printf '%s\n%s\n%s\n' \
            "# Pave rebuilds Fedora's mesa with an EGL patch (mesa/, scripts/ci/mesa-rebuild.sh)." \
            "# A Fedora update would replace it: install the new build instead." \
            'excludepkgs=mesa*' | sudo tee -a "$conf" >/dev/null
    fi
fi
rpm -qa 'mesa*' | sort
