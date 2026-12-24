# DirectX cube tests (Direct3D 8 to 12 on PanVK)

Small spinning-cube programs, one per Direct3D version, built as native aarch64 Linux programs in the
Fedora guest. No Wine: the Direct3D API comes from Linux builds of the translation layers, which run on
our Vulkan driver.

| Program | API | Through | Pipeline |
|---|---|---|---|
| `dxcube8` | Direct3D 8 | DXVK native (`libdxvk_d3d8`) | fixed function |
| `dxcube9` | Direct3D 9 | DXVK native (`libdxvk_d3d9`) | fixed function |
| `dxcube10` | Direct3D 10 | DXVK native (`libdxvk_d3d10core`) | HLSL SM 4.0 |
| `dxcube11` | Direct3D 11 | DXVK native (`libdxvk_d3d11`) | HLSL SM 4.0 |
| `dxcube12` | Direct3D 12 | vkd3d (Fedora's `libvkd3d`) | HLSL SM 5.0, root constants |

Each opens a 640x480 Wayland window (`wlwin.c`, plain xdg-shell), prints its frame rate every 2 seconds
and stops when the window is closed or after the number of seconds given as the first argument. The code
is ours; the HLSL (`cube.hlsl`) is compiled to DXBC with `vkd3d-compiler` for D3D10/11 and at run time
with vkd3d's `D3DCompile` for D3D12.

## Build (in the guest)

```sh
sudo dnf install libvkd3d-devel libvkd3d-utils-devel vkd3d-compiler
# DXVK native with only the Wayland window system, for D3D8 to D3D11:
git clone --recurse-submodules https://github.com/doitsujin/dxvk.git ~/src/dxvk
cd ~/src/dxvk && meson setup build-native --buildtype=release --prefix=$HOME/dxvk-native \
  -Dnative_sdl2=disabled -Dnative_sdl3=disabled -Dnative_glfw=disabled -Dnative_xcb=disabled \
  -Dnative_wayland=enabled && ninja -C build-native install
sh tools/dxcube/build.sh          # binaries in ~/dxcube
```

SDL3 is not used: Fedora's `SDL3-devel` needs `mesa-libGLU-devel`, and the guest's `dnf.conf`
excludes `mesa*` to keep the patched Mesa.

## Run

Inside Plasma (Konsole) the environment is already right. On bare Pave:
`XDG_RUNTIME_DIR=/tmp WAYLAND_DISPLAY=wayland-0 ~/dxcube/dxcube11`. DXVK native needs
`DXVK_WSI_DRIVER=Wayland`; the programs set it themselves.

Vsync is off by default (D3D12: IMMEDIATE or MAILBOX present mode; DXVK: `dxgi.syncInterval = 0`
and `d3d9.presentInterval = 0` through `DXVK_CONFIG`), so the printed rate is what the GPU and
the compositor allow. `DXCUBE_VSYNC=1` turns vsync on.

## Feature levels (`dxfeat11`)

Without a window: prints the highest Direct3D 11 feature level that DXVK offers, then checks what it promises.
Tessellation (11_0): a square in 16 pairs of tessellation factors against the same square as two triangles, each pixel
exactly once. Stores in vertex shaders (11_1): 30,000 vertices, each counted exactly once. `dxbc12` prints the level of
Direct3D 12. Fedora's vkd3d stays at 11_0 there, because the driver has no `pipelineStatisticsQuery` and says 0
`viewportSubPixelBits`; vkd3d-proton, which Proton uses, does not ask for these two.

## BC textures (`dxbc11`)

Direct3D 11 through DXVK native without a window, for the BC formats (tools/bcn-test/README.md):

- `dxbc11 check`: 13 BC formats, random blocks: given at the creation, CopyResource, UpdateSubresource of a region,
  CopySubresourceRegion between textures and from a UINT texture, each read back and compared byte for byte.
- `dxbc11 first`: a grey texture read without a sampler, onto targets that need a new pipeline each. DXVK draws the
  first picture with a pipeline linked from libraries, and that one must be right too.
- `dxbc11 show <out> <dds>...`: draws the first level of each file as RGBA8 into `<out><n>.rgba`.
  `show_compare.py` compares the output of several drivers: PSNR tables and enlarged pictures of the worst places.
- `dxbc11 scene <blocks dir> <set>`: 48 textures with mips, anisotropic and trilinear, drawn offscreen as fast as
  possible. `FMT=mix|bc1..bc7`, `SECONDS`, `COUNT`, `LAYERS`, `STREAM=<textures replaced per frame>`,
  `FT=<file with the frame times>`, `SHOT=<file>`.

`dxbc12` is the check for Direct3D 12 through vkd3d (native library, no arguments): 14 formats with mips, random blocks
uploaded with CopyTextureRegion, copied from texture to texture, read back and compared, then every texel read by a
compute shader. It prints the sum of the texels per format: exact and packed must give the same ones.

`PANVK_DEBUG=bcn_measure_native_wrong_colours` (only for measuring) reads the raw blocks as ASTC, ETC2 or EAC: the
colours are wrong, the speed is that of a format the GPU has.
