# Mesa patches for Termux

Applied by `scripts/prepare-tree.sh` on top of pinned Mesa 5a07217f plus the driver repo's full series (p0175). Order = file name sort.
Verified to apply with no offset or fuzz. Not carried over from the old tree (not needed for X11/SHM/dmabuf): zink CPU device type, Xwayland `-shm` MIT-SHM probe,
Valhall FAU pairing, CS_EXTRACT ring guard (these four live in `~/panvk-termux-archive/panvk-kbase-android/patches/wayland/`; take the ring guard if the device-lost
bug on long sessions comes back).

| Patch | What |
|---|---|
| 017 | android: ANB import finds the dma-buf fd |
| 0176-0184, 234 | X11 tuning, see docs/TUNING.md |
| 0185 | Wayland WSI: present thread (kbase cannot export dma-buf fences) and 8 images in non-FIFO modes. Needs a build with `-Dplatforms=android,x11,wayland` |
