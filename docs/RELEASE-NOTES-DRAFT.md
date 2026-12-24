# Release notes (DRAFT, not published; no tag yet)

The released Termux version (`0.1.7`) stays as it is until the cut-over. Updated 2026-12-24 for the `1.pave6` package.

## pave-mesa-vulkan-panvk (Fedora 45, aarch64)
- File: `pave-mesa-vulkan-panvk-27.0.0~git20261212.e925789d72d-1.pave6.fc45.aarch64.rpm`
- SHA-256 of the phone-built package that was tested below: `b9af88842571a72916acd2d6343db2fb8f8d7027e166364dd21bff27a1be1c2c`. CI (`driver-rpm.yml`) builds the same sources on push; for the release, use the CI file and record its hash here.
- Vulkan 1.4.370, Mesa 27.0.0-devel on upstream `e925789d72d`, patches 0001 to 0136 (`driver/patches`).
- Target: Mali-G1-Ultra MC12 (Dimensity 9500, arch v14) on the vendor's kbase kernel driver.
- Installs `/usr/lib64/pave-mesa/libvulkan_panfrost.so`, `pave_panvk.aarch64.json` and Mesa's drirc defaults in `/usr/share/pave-mesa/drirc.d`; Fedora's Mesa is left alone.

## What it can do
- **Vulkan 1.4** on phones without a DRM driver, windows on Wayland and X11 through dma-bufs.
- **BC1 to BC7 textures** (`textureCompressionBC`), which the GPU itself cannot read. By default every pixel is exact, in 5 to 7 times the memory of the blocks. Two options (drirc or environment, off by default): `panvk_bcn_pack=true` keeps the same pixels in less memory, `panvk_bcn_lowmem=true` needs at most 2 times the blocks and changes colours a little. Numbers: [BCN-2X.md](BCN-2X.md).
- **Tessellation and geometry shaders, stores in vertex shaders, transform feedback, primitives generated queries**: Zink offers OpenGL 4.6 and OpenGL ES 3.2. KWin stays on OpenGL ES 2.0, because it composites about 44 % slower with ES 3.1 and later (cause unknown).
- **Line and point polygon modes, clip and cull distances, 16 viewports**: DXVK and vkd3d accept the GPU.
- **Render passes larger than the tiler's memory** are drawn in parts instead of losing the device (kernels with kbase uAPI 1.35 and later).

## New since `1.pave5` (patches 0107 to 0136, [FINISH-DRIVER.md](FINISH-DRIVER.md))
- **Tessellation and stores in vertex shaders:** DXVK reports Direct3D feature level 11_1 (before 10_1), Zink OpenGL 4.6 and OpenGL ES 3.2 (before 3.3 and 3.1).
- **Depth bounds.**
- **X11 programs on the GPU** through DRI3, on Termux:X11 and in Plasma. Plasma needs our build of Xwayland (`xwayland/`).
- Render passes with up to 512 MiB of geometry are drawn at once, larger ones in parts, every sample checked.
- Fixes: `vkCmdWaitEvents` with only `HOST`, memory from `/dev/dma_heap` between shader cores, clipping without a fragment shader, early fragment tests, copied fences, stores of draws without a position, polygon modes with multiview, a load that ran although the shader's own check said no, compile times and memory for shaders with tens of thousands of stores.

## New since `1.pave4` (patches 0081 to 0106)
- BC textures at 2x (`panvk_bcn_lowmem`), including BC6H (HDR), and the packed exact mode (`panvk_bcn_pack`).
- Exact BC textures take less memory and are uploaded faster.
- **Fixed: the first picture of a new pipeline could be black** in DirectX 11 programs that read a texture without a sampler. The error came from Mesa (since March 2026) and also failed 32 cases of the CTS sample, most of them with multisampling.
- Fixed: borders of BC1 (without alpha) and BC6H images were transparent instead of black.

## Tested on this package (2026-12-24, Xiaomi 17T Pro, Android 17, Fedora 45 guest)
- Vulkan CTS: every 64th case and all 6,389 cases with a BC format, 56,525 together: 20,010 pass, 0 fail, 36,515 not supported. The development build of the same sources: every 16th case (200,809): 61,402 pass, 0 fail (before the last commits; the groups they touch ran again), and all 1,602 `spirv_assembly.*constant_data*` cases.
- Plasma 6 on the GPU, nested in Pave; in it `vkcube --wsi xcb`, `glxgears`, and every pixel of 21 kinds of X11 images.
- Direct3D 11 and 12 through DXVK and vkd3d: BC textures right from the first picture on, tessellation and vertex shader stores right, our Direct3D 8 to 12 cubes run.
- Speed against `1.pave5`, in turns: vkmark 1202 (1179), glmark2 735 (735).
- Not run on this package, but on the development build of the same sources: `tools/gs-test`, `tools/gfx-test`. Not run at all: the full CTS, hours of load, a game.

## Caveats
- The RPM is **unsigned** (`dnf` skips the OpenPGP check).
- **Conformance version is 0.0.0.0**: this is not a conformant implementation. Only every 16th CTS case was run.
- Overlapping viewports in one render pass are drawn in the wrong order. A single patch, or a draw with a geometry shader, that needs more than its buffer (64 and 128 MiB) draws nothing.
- More than 512 MiB of geometry in one render pass, while other programs start on the GPU, can rarely lose the device.
- **Issue #1** (reboot or kernel panic on a Mali-G615 tablet under sustained Zink load) is not settled.
- Kernels with a kbase uAPI below 1.35 lose the device when a render pass does not fit in the tiler's memory (1 GiB there).
- **Patches 0037 (`egl/wayland`) and 0137 (`egl/x11`) are not in this RPM.** They ship in the rebuilt Fedora `mesa*` packages (`mesa/`). The build installed on the phone, `mesa-26.3.2-2.fc45.pave1`, has only 0037: windows of X11 programs that use EGL stay empty until it is built again.
- Tested on one phone. Of DirectX only our own test cubes have run, no game.
