# Xwayland: DRI3 on a GPU without a DRM device

X11 programs in Plasma run on KWin's Xwayland. Fedora's needs a DRM device for DRI3 (`/dev/dri`, through GBM and
glamor). Android has none, so it offers no DRI3, and our Vulkan driver can't show anything on it: `vkcube --wsi xcb`
and OpenGL through GLX failed or drew on the CPU.

`0001-xwayland-DRI3-without-glamor.patch` (against 24.1.15, what Fedora 45 ships) makes Xwayland take dma-bufs without
glamor. An image goes from the program to KWin as it is: no copy (counted with the Present extension, 2026-12-23: all
presents are flips). `DRI3Open` still fails, which is how a driver learns that the server has no device; our Mesa patch
"vulkan/wsi/x11: wait for the GPU when the X server has no device" goes with it. Termux:X11 behaves the same way without
a patch.

It has no MIT-SHM path. It is written by AI (`Generated-by: LLM`) and not sent to X.Org.

## Rebuilding Fedora's Xwayland

In the Fedora guest, with this directory and `scripts/guest/` copied to `~/kwin/pave`:

    ~/kwin/pave/scripts/guest/fedora-rebuild.sh xwayland --install

It takes Fedora's newest source package, adds the patch, marks the release `.pave1`, installs it and keeps updates from
replacing it (`excludepkgs`). Build packages are not installed by the script; it stops and names the command. Run it
again when Fedora updates Xwayland. `--prep` stops once the patch is applied.

To try a build without installing it: put its directory first in `PATH` when the session starts. KWin takes the first
`Xwayland` it finds.

## Checking it

    tools/gfx-test/run.sh x11      # from the PC: every pixel of many images, in a KWin without a screen
    vkcube --wsi xcb               # in the session
    glxinfo -B                     # "zink Vulkan 1.4(Mali-...)", not llvmpipe

`XWAYLAND_NO_GLAMOR=1` in the session's environment turns DRI3 off again.
