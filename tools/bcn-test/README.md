# BC textures on a GPU that cannot read them

DirectX games ship their textures as BC1 to BC7. The Mali-G1 reads none of these formats, so our driver converts them when they are uploaded. This file says what that costs, what is still to decide, and which test is for what. The full report with every measurement and everything that was tried: `git show 56ab472:docs/BCN-2X.md` (the driver patches name that file).

## The three modes
Options are set in drirc or as environment variables.

| Mode | Pixels | Memory, times the blocks | D3D11 scene, mixed formats | 0 A.D. |
|---|---|---|---|---|
| **Exact** (default) | bit-exact | 5 (BC1 without alpha and BC6H: 7, BC1 with alpha: 9) | 96 to 99 fps | 86 fps, 400 MiB |
| `panvk_bcn_pack=true` | the same | about 2 to 5, depends on the texture | 157 fps | 85 fps, 163 MiB |
| `panvk_bcn_lowmem=true` | colours change a little | 2 (signed BC6H: 7) | 286 fps | 82 fps, 138 MiB |
| A native format, for comparison | | 1 | 310 fps | 81 fps |

- The memory includes the original blocks, which programs that may copy out of the image need (TRANSFER_SRC, always set by DXVK and vkd3d). Without that bit it is one less in the exact mode.
- `panvk_bcn_pack` makes uploads 2 to 4 times longer. While textures load it needs as much memory as the exact mode.
- `panvk_bcn_lowmem` stores ASTC, ASTC HDR, EAC or AFRC. Over 163 textures the mean is 45 to 66 dB by format, and nothing but single texels can be seen at five times the size. BC4 reaches 68 % of the native speed, the others 95 to 98 %; with a new texture in every frame 82 %. `panvk_bcn_afrc_bpp=0` halves BC2, BC3 and BC7 for programs without TRANSFER_SRC.
- **Checked:** all 6,389 CTS cases with a BC format in exact and packed: 0 fail. Direct3D 11 and 12 (`tools/dxcube`: `dxbc11 check`, `dxbc11 first`, `dxbc12`): 0 wrong blocks.
- **Not tested:** a commercial DirectX game, hours of play, other GPUs.
- **The limit of the exact mode:** uploads are as fast as the GPU can write the bytes, and packed AFBC is the smallest exact form this GPU can sample.

## For the owner to decide
1. Whether `panvk_bcn_pack` becomes the default: same pixels, about 60 % less memory while playing, longer uploads.
2. BC5, BC4 masks, and BC2 and BC7 with noisy alpha in lowmem: at 2x they score lower than before, without a visible difference.
3. BC4 in lowmem: 68 % of the native speed with the best picture (chosen), or 83 to 100 % with a worse one.
4. BC2, BC3 and BC7 without TRANSFER_SRC in lowmem: AFRC at 2x, nearly exact (chosen), or ASTC at 1x, equally fast.

## The tests
All but the ones marked PC need the guest: `PW_SSH=<from the owner> tools/bcn-test/<script> ...`; each script explains its arguments at the top.

| Script | What it does |
|---|---|
| `run.sh` | the decoders against a CPU reference (`bcn_test.c`), images through the driver (`bcn_upload.c`), quality of lowmem (`bcn_psnr.c`) |
| `cts.sh` | every CTS case with a BC format |
| `upload.sh`, `sample.sh`, `bench_table.sh` | `bcn_upload`, `bcn_border` and upload times; how fast images are read; two drivers in turns as a table |
| `blocks.sh`, `shader.sh` | what the texture unit makes of odd ASTC and EAC blocks; the driver's shaders without the driver |
| `game-0ad.sh`, `frametime_layer.c`, `frametimes.py`, `gpu_clock.py` | a real game with a still camera; frame times of any Vulkan program; GPU and CPU clocks without root |
| `bcn_2x.sh`, `bcn_2x_sources.py`, `bcn_magic.py` (PC) | proofs and quality of the encoders; test pictures; proof of the shaders' constants |
| `eac_candidates.c` (PC) | writes the driver's `bcn_eac_tables.h` |
