# Release notes (DRAFT, not published; no tag yet)

The released Termux version (`0.1.7`) stays as it is until the cut-over. Updated 2026-12-23 for the `1.pave5` package.

## pave-mesa-vulkan-panvk (Fedora 45, aarch64)
- File: `pave-mesa-vulkan-panvk-27.0.0~git20261212.e925789d72d-1.pave5.fc45.aarch64.rpm`
- SHA-256 of the phone-built package that was tested below: `8295479ffbcd70dbefe1a94d9e8c3f47e64304bc898c4caff476763899726d59`. CI (`driver-rpm.yml`) builds the same sources on push; for the release, use the CI file and record its hash here.
- Vulkan 1.4.370, Mesa 27.0.0-devel on upstream `e925789d72d`, patches 0001 to 0106 (`driver/patches`).
- Target: Mali-G1-Ultra MC12 (Dimensity 9500, arch v14) on the vendor's kbase kernel driver.
- Installs `/usr/lib64/pave-mesa/libvulkan_panfrost.so`, `pave_panvk.aarch64.json` and Mesa's drirc defaults in `/usr/share/pave-mesa/drirc.d`; Fedora's Mesa is left alone.

## What it can do
- **Vulkan 1.4** on phones without a DRM driver, windows on Wayland through dma-bufs.
- **BC1 to BC7 textures** (`textureCompressionBC`), which the GPU itself cannot read. By default every pixel is exact, in 5 to 7 times the memory of the blocks. Two options (drirc or environment, off by default): `panvk_bcn_pack=true` keeps the same pixels in less memory, `panvk_bcn_lowmem=true` needs at most 2 times the blocks and changes colours a little. Numbers: [BCN-2X.md](BCN-2X.md).
- **Geometry shaders, transform feedback, primitives generated queries**: Zink offers OpenGL 3.3 and OpenGL ES 3.1. `panvk_enable_gs_xfb=false` turns them off. KWin stays on OpenGL ES 2.0, because it composites about 44 % slower with ES 3.1 (cause unknown).
- **Line and point polygon modes, clip and cull distances, 16 viewports**: DXVK and vkd3d accept the GPU.
- **Render passes larger than the tiler's memory** are drawn in parts instead of losing the device (kernels with kbase uAPI 1.35 and later).

## Written and tested, but not in this package
On the Mesa branch `pave/finish`, for the next package ([FINISH-DRIVER.md](FINISH-DRIVER.md)):
- **Tessellation and stores in vertex shaders:** DXVK reports Direct3D feature level 11_1 instead of 10_1, Zink OpenGL 4.6 instead of 3.3.
- **Depth bounds.**
- **X11 programs on the GPU** through DRI3, on Termux:X11 and in Plasma. Plasma needs our build of Xwayland (`xwayland/`).
- Render passes with up to 512 MiB of geometry are drawn at once, larger ones in parts, every sample checked.
- Fixes: `vkCmdWaitEvents` with only `HOST`, memory from `/dev/dma_heap` between shader cores, clipping without a fragment shader, early fragment tests, copied fences, compile times and memory for shaders with tens of thousands of stores.

## New since `1.pave4` (patches 0081 to 0106)
- BC textures at 2x (`panvk_bcn_lowmem`), including BC6H (HDR), and the packed exact mode (`panvk_bcn_pack`).
- Exact BC textures take less memory and are uploaded faster.
- **Fixed: the first picture of a new pipeline could be black** in DirectX 11 programs that read a texture without a sampler. The error came from Mesa (since March 2026) and also failed 32 cases of the CTS sample, most of them with multisampling.
- Fixed: borders of BC1 (without alpha) and BC6H images were transparent instead of black.

## Tested on this package (2026-12-23, Xiaomi 17T Pro, Android 17, Fedora 45 guest, no `VK_*` overrides unless noted)
- Vulkan CTS: every 64th case (50,203): 13,273 pass, 0 fail, 36,930 not supported. All 6,389 cases with a BC format: 4,675 pass, 0 fail. All 104 of `memory.pipeline_barrier.graphics`: 0 fail. The development build of the same sources passed every 16th case (200,809): 53,150 pass, 0 fail.
- Exact BC textures: 32 images uploaded two ways, 0 wrong pixels.
- DirectX 11 and 12 through DXVK and vkd3d: BC textures right from the first picture on; our D3D8 to D3D12 cubes run without errors.
- Plasma 6 on the GPU, nested in Pave; vkmark inside it: score 1198 (nine scenes of 2 s, mailbox).
- Not run on this package: glmark2, long load runs, `tools/gs-test` (all three ran on earlier packages or the development build).

## Caveats
- The RPM is **unsigned** (`dnf` skips the OpenPGP check).
- **Conformance version is 0.0.0.0**: this is not a conformant implementation. Only every 16th CTS case was run, without the `spirv_assembly.*constant_data*` cases, some of which take this package's compiler minutes.
- **No tessellation, depth bounds or stores in vertex shaders** yet: DXVK reports feature level 10_1.
- **Issue #1** (reboot or kernel panic on a Mali-G615 tablet under sustained Zink load) is not settled.
- Kernels with a kbase uAPI below 1.35 lose the device when a render pass does not fit in the tiler's memory (1 GiB there).
- A geometry shader draw that needs more than 128 MiB between its kernels is not drawn if it is indirect or uses primitive restart.
- `vkCmdWaitEvents` with only `HOST` in `srcStageMask` does not wait.
- **Patch 0037 (`egl/wayland`) is not in this RPM.** It ships in the rebuilt Fedora `mesa*` packages (`mesa/`, `mesa-26.3.2-2.fc45.pave1`).
- Tested on one phone. Of DirectX only our own test cubes have run, no game.
