# Fedora's `mesa`, with one EGL patch

Pave runs Fedora's Mesa unchanged except for this: Fedora's Wayland EGL drops Zink when the compositor names no
render node, and Android has none (`/dev/mali0` only, no `/dev/dri`). Every GL client then runs Zink on a software
winsys that cannot present, and draws black windows (plan 7.9b, 7.9c).

- `0037-egl-wayland-keep-Zink-when-the-compositor-names-no-u.patch`: a **copy** of `driver/patches/0037-*`
  (`platform_wayland.c`). It was written against Mesa main and applies to 26.3.2, Fedora 45's version, with line
  offsets only (-39) and no fuzz. `scripts/ci/mesa-rebuild.sh` fails if the copy and `driver/patches/` differ: after
  `scripts/driver/export.sh` changes 0037, copy it again.

**This is not part of `pave-mesa-vulkan-panvk`.** That package is built with `-Dgallium-drivers= -Degl=disabled`, so
it contains no EGL and no 0037. The patch ships only in the rebuilt Fedora `mesa*` packages built here (`.pave1`).

The patch is temporary: it is meant for Mesa upstream. When Fedora's `mesa` has it, drop `mesa/`, the workflow and
the `excludepkgs` entry. It is written by AI (`Generated-by: LLM`): check Mesa's rules on that before sending it.

## Building

CI builds it: `.github/workflows/mesa-rpm.yml` (arm64 runner, `fedora:45`) runs `scripts/ci/mesa-rebuild.sh`, which
takes the newest `mesa` source package of Fedora 45 and its updates, adds the patch, marks the release `.pave1`, builds
without debuginfo, and uploads the RPMs with a `SHA256SUMS`. Not built on the phone: it takes hours there.

All `mesa*` subpackages of one build carry the same `version-release`, and `mesa-libEGL`, `mesa-dri-drivers` and
`mesa-libgbm` require each other at exactly that, so **install every `mesa*` package that is installed**, not
`mesa-libEGL` alone (`scripts/guest/mesa-install.sh`).

## Keeping it

`scripts/guest/mesa-install.sh` adds `excludepkgs=mesa*` to the guest's `/etc/dnf/dnf.conf` (like `kwin*`), so a Fedora
update cannot replace the patched packages. The pattern also holds back `mesa-demos` and `mesa-libGLU` (other source packages, not rebuilt here): update them with `--setopt=disable_excludes=*`. `pave-mesa-vulkan-panvk` does not match `mesa*` (its name starts with
`pave`), so it stays updatable. When Fedora updates `mesa`, run the workflow again, then lift the exclusion for that
update: `dnf --setopt=disable_excludes=* upgrade ...` with the new `.pave1` RPMs.
