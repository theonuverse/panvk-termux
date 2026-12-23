# KWin: what it needs to run nested in Pave

Pave runs Fedora's Plasma unchanged except for KWin, which needs two small patches (plan §8). Both are about what an
Android app may not do.

- `0001-core-add-a-dma-heap-allocator-for-the-software-render-device.patch`: the app uid can't open `/dev/udmabuf`,
  and without it KWin 6.8 has no software render device, so its nested Wayland backend finds no device to render
  with. The patch lets it allocate from `/dev/dma_heap/system` instead. udmabuf stays the first choice.
- `0002-core-gpumanager-don-t-crash-without-a-udev-monitor.patch`: the app may not open the kernel's netlink socket
  that udev listens on. `Udev::createMonitor()` then returns nothing and `GpuManager` used it anyway: KWin 6.8.4
  segfaults on startup.

Both are against KWin v6.8.4, what Fedora 45 ships. `upstream/` has the same changes on KDE's `master` (940eaddb,
2026-12-16), for merge requests; none exists yet, and no earlier one about a dma-heap allocator was found on
invent.kde.org (2026-12-16). They are written by AI (`Generated-by: LLM`): check KDE's rules on that before sending
them.

## Rebuilding Fedora's KWin

`scripts/guest/fedora-rebuild.sh kwin` takes the newest KWin source package of Fedora 45 and its updates, adds the patches,
marks the release `.pave1` and builds without link-time optimisation and debuginfo. `--install` also installs the
KWin packages that are installed already and adds `excludepkgs=kwin*` to `/etc/dnf/dnf.conf`, so that an update can't
replace them. When Fedora updates KWin, run it again. Build packages are not installed by the script; it stops and
names the `dnf builddep` command. `--prep` stops once the patches are applied.

### On a PC

    scripts/pc/kwin-rebuild.sh            # RPMs in build/kwin-pc/rpmbuild/RPMS
    scripts/pc/kwin-rebuild.sh --install  # and install them on the phone

It runs the same script in Fedora 45 for arm64 under Docker's qemu emulation; the top of the script has what it needs
once. It keeps the load off the phone but is **much slower** than the phone: one Qt source file took 174 s under
emulation on a 16-thread PC (2026-12-17). The image with the build packages was made; a whole build has not been run.
A native arm64 machine (a CI runner, plan §8.2) or a cross compiler would be the fast way.

### On the phone

In the Fedora guest, with this directory and `scripts/guest/` copied to `~/kwin/pave`:

    ~/kwin/pave/scripts/guest/fedora-rebuild.sh kwin --install

One proot session is slow to build in: it traces every file access from one thread, and the other cores wait. With
helpers, one login per core, each has its own tracer (2026-12-16: the first build reached 53% in 27 minutes with one
session; its remaining half and a second pass over the first took 34 with seven). From the PC:
`scripts/phone/farm.sh start`, then the command above, then `scripts/phone/farm.sh stop`.

## Checking it

    export QT_LOGGING_RULES=kwin_core.info=true    # before `pave start plasma`
    qdbus-qt6 org.kde.KWin /KWin org.kde.KWin.supportInformation    # with the session's DBUS_SESSION_BUS_ADDRESS

`~/.local/state/termux-wayland/session.log` has `Using /dev/dma_heap/system for the software render device`; the
OpenGL renderer is Zink on PanVK.
