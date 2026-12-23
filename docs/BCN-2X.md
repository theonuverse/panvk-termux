# BC textures at 2x: work log

Task: [PROMPT-BCN-2X.md](PROMPT-BCN-2X.md). Mesa branch `pave/bcn-2x` (on `pave/bcn-native`, 83 patches). Nothing installed, nothing pushed.
Read this file first when you continue in a new chat; it is updated after every step.

- **Goal 1, lowmem:** every BC format at most 2.05x of its blocks with TRANSFER_SRC, the blocks readable bit for bit.
- **Goal 2, exact mode:** as little memory and GPU time as possible, not one pixel changed.

## State
- **Done:** steps 0 to 4 (driver, one patch per format), step 5 for D3D11, E0.2 to E0.4.
- **Next step:** exact mode (E2: the decoded copy packed with AFBC), then 0 A.D., streaming, D3D12, clean commit messages, final report. E0.1 is still open.
- **For the owner to decide at the end:** BC5, BC6H UFLOAT, BC2 with noisy alpha and hard-edged BC4 masks are at 2x with a worse picture than today's lowmem. BC4 alone reaches 68 % of the native speed (92 % in a mixed scene).

## Per format (lowmem, with TRANSFER_SRC, 2048x2048 with mips)
| Format | Before | Way chosen | Memory now | Quality before (mean / worst) | Quality now | Upload now |
|---|---|---|---|---|---|---|
| BC1 | 3x | reversible ASTC | 2.00x | 57.6 / 54.0 dB | 59.6 / 55.3 dB | 0.78 ms |
| BC2 | 2.5x | blocks + ASTC | 2.00x | | 38.2 / 30.5 dB | |
| BC3 | 2.5x | blocks + ASTC | 2.00x | 45.5 / 36.4 dB | 47.5 / 40.1 dB | 1.16 ms |
| BC4 | 3x | reversible ASTC | 2.00x | 69.9 / 61.7 dB | 68.5 / 57.3 dB | 0.85 ms |
| BC4 SNORM | 3x | blocks + EAC R11 SNORM | 2.00x | | | |
| BC5 | 3x | blocks + EAC RG11 | 2.00x | 62.1 / 61.6 dB | 51.1 / 47.0 dB | 2.15 ms |
| BC6H UFLOAT | 5x | blocks + ASTC HDR | 2.00x | 71.8 / 70.2 dB | 52.5 dB mean on HDR photos | 2.23 ms |
| BC6H SFLOAT | 9x | stays exact | 9.00x | exact | exact | |
| BC7 | 2.5x | blocks + ASTC | 2.00x | 54.8 / 40.2 dB | 53.6 / 40.3 dB | 2.79 ms |

The numbers are from the 0 A.D. textures unless named. Photos, normal maps, text and masks are in the log.

## Log
### Step 1: spare bits of an ASTC block, 2026-12-22: ignored, plan A is open for BC1 and BC4
`tools/bcn-test/blocks.sh spare` (new: `bcn_blocks.c`, `astc4x4.h`, our own ASTC 4x4 decoder and writer, LDR and HDR).
- The ten layouts the reversible encoders may use, a million random blocks each, UNORM (FP16 and RGBA8 decode mode) and sRGB, 31.5 million blocks: **0 texels differ** between zeros and random bits in the spare places.
- Every other legal 4x4 layout with spare bits (1280 runs, 5.2 million blocks, HDR too): 0 texels differ.
- The texture unit equals our decoder on every texel of all of them, HDR bit for bit. So blocks can be judged on the PC.

### E0.3: how programs bind textures, 2026-12-22 (read in their sources)
- **DXVK 3.2** (D3D8 to D3D11) uses `VK_EXT_descriptor_buffer` when the driver offers `descriptorBuffer`, and PanVK does: descriptors are bytes the program writes itself.
- **vkd3d-proton** (D3D12) is bindless by design. **0 A.D. 0.28** uses `VK_EXT_descriptor_indexing` with update-after-bind (its option `renderer.backend.vulkan.disabledescriptorindexing` turns it off).
- So in all three the driver cannot tell from the bindings which texture a submit reads. What it can see: that a descriptor of a view was ever made. That is enough for "never used", not for "not used any more" (E3).

### E0.4: `KBASE_IOCTL_MEM_COMMIT`, 2026-12-22 [measured, `build/handoff/commit_probe.c`]
- Works on the memory PanVK already uses (SAME_VA, CPU and GPU mapped): a region shrinks to any size, 0 included, and grows back at the same address. What stays committed keeps its contents. What comes back was zero in this probe, but not in the later test (`tools/bcn-test/kbase_commit.c`): do not rely on it.
- 21.9 MB (RGBA8 2048x2048 with mips): about 0.5 ms per call while the pages stay in the kernel's pool, 4 to 7 ms when they really go back to the system. 40 regions (875 MB) shrunk to nothing raised MemFree by about 465 MB at once.

### Step 2: encoders on the PC, 2026-12-22
`tools/bcn-test/bcn_2x.sh`: `bcn_2x_ref.h` (reversible BC1 and BC4), `astc_fit.h` (a slow, thorough ASTC encoder that says what a shader can aim at), `bcn_enc.h` (our own BC encoders for test data), `bcn_2x_sources.py` (photos, gradients, text, masks, normal maps, HDR).

**Proof that BC1 and BC4 come back bit for bit, 0 wrong blocks:**
- BC1: all 65,536 sets of black texels x 289 pairs of edge colours (113.6 million), every colour next to its neighbours (3.1 million), 100 million random blocks as RGB and as RGBA.
- BC4: all 65,536 pairs of ends in six ways (0.4 million), all 65,536 sets of texels with a fixed 0 or 1 (0.5 million), 100 million random blocks.

**BC1** (mean / worst texture in dB, largest error). Transparent texels stay exactly black, so there is nothing to decide about them.
| Test data | Today's lowmem | Reversible |
|---|---|---|
| 0 A.D., with alpha | 57.52 / 53.29, 112 | **59.60 / 55.33**, 82 |
| photos, text, cut-outs, with alpha | 51.95 / 39.67, 165 | **53.49 / 40.65**, 139 |
| 0 A.D., no alpha | 56.42 / 52.04, 40 | **58.71 / 54.08**, 39 |
| photos, text, no alpha | 57.04 / **48.04**, 56 | **58.56** / 46.59, 78 |

- Better than today because the ends are moved by one where that brings the texels closer (a third is only roughly a weight of ASTC), and because the bits of "problem blocks" now sit where they cost least.
- The one texture that got worse is dark text stored as BC1 **without** alpha (48.0 to 46.6 dB). DXVK always uses BC1 with alpha.

**BC4** (FP16 decode mode; RGBA8 decode costs 2 to 8 dB)
| Test data | Today (R8) | Reversible | Blocks + EAC R11 |
|---|---|---|---|
| 0 A.D. (alpha of BC3) | 70.41 / 61.71 | 68.48 / 57.31, largest 2.2 | 55.61 / 44.14 |
| photos, normal maps | 62.10 / 59.95 | **69.15 / 63.86** | 51.61 / 45.44 |
| masks, text | 69.71 / 63.18 | 60.48 / 53.21, largest 12.5 | 55.11 / 48.45 |

- Plan A wins everywhere against EAC. Against R8 it wins on smooth textures and loses where a block has a hard 0 or 1 next to other values.

**BC5** (blocks are kept, so no way back is needed)
| Test data | Today (RG8) | EAC RG11 | ASTC, two planes |
|---|---|---|---|
| normal maps | 63.05 / 60.03 | **52.92 / 49.12**, largest 6.1 | 46.23 / 43.17, largest 17 |
| 0 A.D. | 62.57 / 61.32 | **52.81 / 47.27**, largest 7.4 | 45.41 / 37.90, largest 40 |

- EAC wins. RG8 with the blocks hidden in its low bits (2.0x too, my own idea) puts a noise of more than 1/255 into smooth blocks, exactly where normal maps show it; EAC is far more exact there.

**BC3, BC7** (thorough encoder, every 64th block of 0 A.D., every 16th of the others)
| Test data | One partition | Up to three |
|---|---|---|
| BC3, 0 A.D. | 47.54 / 39.22 | 47.71 / 39.32 |
| BC3, alpha and cut-outs | 50.96 / 47.65 | 51.18 / 47.77 |
| BC7, 0 A.D. | 54.15 / 39.43 | 54.43 / 39.53 |
| BC7, photos, text, cut-outs | 45.13 / 34.91 | 47.21 / 38.07 |

- BC3 gets better than today's AFRC (45.5 / 36.4) with less memory. BC7 is about equal. Patterns matter for BC7 with hard edges only.

**BC6H UFLOAT** (of v / (1 + v); thorough encoder)
| Test data | Today (RGB9E5) | One partition | Up to two |
|---|---|---|---|
| 0 A.D. | 72.21 / 67.78 | 50.43 / 43.12 | 50.82 / 43.41 |
| HDR photos, lamps, text | 71.49 / 67.68 | 43.47 / 37.16 | 44.85 / 38.07 |

- 2x costs quality here, there is no other HDR format this small. For comparison: BC6H itself is about 42 dB from its source.

### Steps 3 and 4: the driver, 2026-12-22 and 23
Commits on `pave/bcn-2x`, one per format, then AFRC at 16 bits per texel, the decode shader writes the kept blocks itself, no page rounding, AFRC only where it fits.

- **Gates** (driver with asserts): `bcn_upload` exact, exact noread, lowmem, lowmem noread, 32 images each: 0 wrong. CTS exact 6,389 cases: 0 failed. CTS lowmem: 511 failed, the same as before, all on colour values of blits.
- **There and back:** BC1 on the phone 318,111,744 blocks and BC4 63,307,776 blocks: 0 wrong. BC2, BC3, BC6H, BC7: 4,194,304 random blocks each on the PC give no illegal ASTC block.
- **Memory** (with / without TRANSFER_SRC): 1024x512 2.00 / 2.02; 256x256 2.00 / at most 2.02; 128x128 2.02 / at most 2.08 (BC4 SNORM 2.07); 64x64 2.08 / at most 2.33 (BC4 SNORM 2.29); 16x16 3.13 / at most 6.96 (alignment of tiny images); 1000x600 2.02 / at most 2.06.
- **Exact mode got faster on the way** (2048x2048 with mips, old to new): BC1 1.15 to 1.12, BC3 1.19 to 1.11, BC4 1.11 to 0.95, BC5 1.12 to 1.08, BC6H 1.63 to 1.37, BC7 1.40 to 1.21 ms.
- **Failed:** real loops in the BC7 shader (`[[dont_unroll]]`): 75 to 84 spills and 5.6 to 7 ms. A second weight plane in BC6H: spills and 0.25 dB only. Hidden plane aligned to 4096: 0.3 to 1 %, not worth a rule.

### Step 5: D3D11 through DXVK, 2026-12-23 (`tools/dxcube/dxbc11.cpp`)
- `dxbc11 check`: 13 formats, 25,790 blocks each, created with data, CopyResource, UpdateSubresource, regions and from a UINT texture, read back: 0 wrong, exact and lowmem. (The first version copied regions between textures without looking at the result; fixed and run again.)
- `dxbc11 scene`, 48 textures, three alternating rounds. "Native" is the measuring switch `PANVK_DEBUG=bcn_measure_native_wrong_colours`: the raw blocks read as ASTC or EAC, so wrong colours and the speed of a real compressed format.

| Scene | Exact | Lowmem | Native | Lowmem / native |
|---|---|---|---|---|
| mix | 95.7 | 285.8 | 309.5 | 92 % |
| BC1 | 95.6 | 298.2 | 311.9 | 96 % |
| BC2 | 95.7 | 292.0 | 306.7 | 95 % |
| BC3 | 95.7 | 292.0 | 305.7 | 96 % |
| BC4 | 228.5 | 239.5 | 353.3 | 68 % |
| BC5 | 95.6 | 293.6 | 305.2 | 96 % |
| BC6H | 45.8 | 238.5 | 242.7 | 98 % |
| BC7 | 95.6 | 296.3 | 307.2 | 96 % |

- BC4 is slow because FP16 decode of ASTC filters at half rate. The two other ways: ASTC with 8-bit decode about 83 % of native and 2 to 8 dB worse, EAC R11 100 % and 13 dB worse.
- Streaming (1024x1024 textures replaced every frame), exact / lowmem / native fps: mix 1 per frame 90.7 / 216.6 / 264.4; mix 4 per frame 82.6 / 145.3 / 246.9; BC7 2 per frame 85.6 / 143.6 / 254.3. No frame over 50 ms anywhere.

### E0.2: AFBC size of the exact decode, 2026-12-23 (`tools/bcn-test/bcn_afbc.c`)
120 real textures, sizes read from the headers and checked against the memory (0 wrote past them). Decoded copy as a multiple of the blocks:

| Format | Today | Packed | With kept blocks: today to packed |
|---|---|---|---|
| BC1 | 8 | 3.96 | 9 to 5.0 |
| BC3 | 4 | 1.91 | 5 to 2.9 |
| BC4 | 4 | 2.21 | 5 to 3.2 |
| BC5 | 4 | 3.47 | 5 to 4.5 |
| BC6H | 8 | 3.64 | 9 to 4.6 |
| BC7 | 4 | 1.79 | 5 to 2.8 |

- **Speed:** a throw-away driver change that used AFBC without packing (same pixels) went from 95 to 180 to 190 fps in the scene (native 306 to 311). Uploads through the fragment decoders: BC1 1.39, BC3 2.01, BC7 2.53 ms.
- That change also caused one GPU fault (exception 0xc3, device lost) in `exact noread`, probably by drawing past the edge of small textures. It is gone; the phone was fine afterwards.
- **MEM_COMMIT again** (`kbase_commit.c`): shrinking takes 25 to 80 us up to 4 MiB and 183 us for 16 MiB, growing 30 to 350 us, and 767 of 768 MiB came back to the system at once.

### E2: the exact mode packed, 2026-12-23 (option `panvk_bcn_pack`, off by default)
How it works is written at the top of `panvk_bcn_afbc.h`. In short: the shaders of the exact mode decode a copy into scratch memory, a render pass turns that into AFBC, a compute shader moves the superblocks next to each other, and the memory behind the last one goes back to the system. The image itself only asks the program for the blocks' memory (1x).

**Memory a game sees** (`IDXGIAdapter3::QueryVideoMemoryInfo`, scene of 48 textures 1024x1024, about 131 MiB of it are not textures):
| Scene | Exact | Packed | Lowmem | Native |
|---|---|---|---|---|
| mix | 647 MiB | **295** | 211 | 198 |
| BC1 | 390 | **262** | 198 | 198 |
| BC3 | 710 | **400** | 411 | 262 |
| BC4 | 342 | **164** | 201 | 198 |
| BC5 | 710 | **479** | 408 | 262 |
| BC6H | 838 | **522** | 406 | 262 |
| BC7 | 712 | **392** | 411 | 262 |

- Times the blocks, kept blocks included, 0 A.D. textures: BC1 5.0 (was 9), BC2 3.9, BC3 3.1, BC4 1.9, BC5 4.4, BC7 3.0 (were 5), BC6H 5.0 (was 9).
- While textures are being written an image has memory for the worst case, so the peak at loading is that of today's exact mode plus the scratch memory (8 to 16 MiB per command buffer that copies, at most 49 MiB in the scene with 4 textures replaced per frame, gone after a second without use).
- The budget is honest: the driver's own memory counts, also the scratch memory.

**Frames per second** (three alternating rounds; p99 in the mix 11.1 to 6.9 ms, no frame over 50 ms anywhere):
| Scene | Exact | Packed | Native |
|---|---|---|---|
| mix | 96 | **157** | 310 |
| BC1 | 96 | **183** | 312 |
| BC4 | 229 | **275** | 353 |
| BC6H | 45 | **98** | 245 |
| BC7 | 95 | **178** | 306 |
| mix, 1 texture replaced per frame | 92 | **142** | 298 |
| mix, 4 per frame | 84 | **112** | 277 |
| BC7, 2 per frame | 88 | **138** | 284 |

- **Where the limit is:** with textures of one colour, which are headers only, packed reaches 97 to 99 % of native. Unpacking costs nothing, only the bytes read count. So nothing but a smaller exact form of the texels could make it faster.
- **Tried, no gain:** superblocks at 32 or 64 bytes (0 to 1.5 % slower, more memory), all memory in one piece instead of in steps (within 1 %, so the size of the pages does not matter), no YTR (8 to 15 % larger), RGB8 for BC1 without alpha (1.2 % smaller).

**Uploads** (2048x2048 with mips, 0 A.D. blocks, no TRANSFER_SRC, ms):
| Format | Exact | Packed, decoded in the fragment shader | Packed, compute then render, one after the other | Packed, overlapping (chosen) |
|---|---|---|---|---|
| BC1 | 0.71 | 1.84 | 2.19 | **1.91** |
| BC3 | 1.03 | 2.41 | 2.27 | **1.96** |
| BC4 | 0.65 | 1.69 | 1.43 | **1.14** |
| BC5 | 0.73 | 2.70 | 2.69 | **2.47** |
| BC6H | 1.40 | 4.00 | 4.40 | **4.14** |
| BC7 | 1.12 | 3.24 | 2.70 | **2.47** |

- The first version of all (one 16 MiB scratch, one read at a time in the pack shader) took 1.83 to 5.82 ms.
- Texels, AFBC and packed AFBC are read and written once each: 41 MiB for BC4 to 166 MiB for BC6H in that time, 35 to 45 GB/s. The memory is the limit, not the shaders.
- Scratch halves of 1, 2, 4, 8 MiB: BC7 3.10, 2.57, 2.49, 2.45 ms; BC6H 5.68, 4.48, 4.08, 3.90. 4 MiB is the compromise.
- One copy command per mip level, as DXVK does it, costs nothing extra: copies are collected until the next barrier.

**Checks:** `bcn_upload` exact and exact noread with every size of image packed: 0 wrong. CTS 6,389 cases, also with every size packed: 0 failed. `dxbc11 check`: PASS. Every second or third growth of memory failing on purpose: 0 wrong. No memory at all: the submit reports `VK_ERROR_OUT_OF_DEVICE_MEMORY` and nothing runs. `dxbc12`, new, Direct3D 12 through vkd3d, 14 formats: 0 wrong blocks in exact, packed and lowmem, and the texels a shader reads are the same in exact and packed.
