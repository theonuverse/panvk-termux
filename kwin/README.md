# KWin: a dma-heap allocator for the software render device

Pave runs Fedora's Plasma unchanged except for KWin, which needs one patch (plan §8). The app uid can't open
`/dev/udmabuf` on Android, and without it KWin 6.8 has no software render device: its nested Wayland backend then
finds no device to render with. The patch lets it allocate from `/dev/dma_heap/system` instead. udmabuf stays the
first choice.

- `0001-core-add-a-dma-heap-allocator-for-the-software-render-device.patch`: against KWin v6.8.4, what Fedora 45
  ships.
- `upstream/`: the same change on KDE's `master` (940eaddb, 2026-12-16), for a merge request. None exists yet; no
  earlier one about a dma-heap allocator was found on invent.kde.org (2026-12-16). It is written by AI
  (`Generated-by: LLM`): check KDE's rules on that before sending it.

## Rebuilding Fedora's KWin

In the Fedora guest, with this directory and `scripts/guest/kwin-rebuild.sh` copied there:

    ./scripts/guest/kwin-rebuild.sh --install

It takes the newest KWin source package of Fedora 45 and its updates, adds the patch, marks the release `.pave1`,
builds without link-time optimisation and debuginfo, installs the KWin packages that are installed already and adds
`excludepkgs=kwin*` to `/etc/dnf/dnf.conf`, so that an update can't replace them. When Fedora updates KWin, run it
again. Build packages are not installed by the script; it stops and names the `dnf builddep` command.

Leave `--install` out to only build. `--prep` stops once the patch is applied.

## Checking it

    QT_LOGGING_RULES=kwin_core.info=true    # before starting the session
    qdbus6 org.kde.KWin /KWin org.kde.KWin.supportInformation

The log has `Using /dev/dma_heap/system for the software render device`; the OpenGL renderer is Zink on PanVK.
