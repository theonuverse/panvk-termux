# BC textures at 2x: work log

Task: [PROMPT-BCN-2X.md](PROMPT-BCN-2X.md). Mesa branch `pave/bcn-2x` (on `pave/bcn-native`, 83 patches). Nothing installed, nothing pushed.
Read this file first when you continue in a new chat; it is updated after every step.

- **Goal 1, lowmem:** every BC format at most 2.05x of its blocks with TRANSFER_SRC, the blocks readable bit for bit.
- **Goal 2, exact mode:** as little memory and GPU time as possible, not one pixel changed.

## State
- **Done:** all steps (0 to 6) and all stages of the exact mode (E0 to E6: built and measured, or measured and given up). 23 Mesa commits on `pave/bcn-native`. Nothing is installed, nothing is pushed.
- **BC6H at 2x without wrong colours** (owner's wish, last commit): section "BC6H without wrong colours". Ten HDR textures: mean 45.6 to 49.8 dB, largest error 253 to 61 of 255, still 2.00x and 98 % of the native speed. The price is the upload, 1.4 to 2.9 times longer.
- **The first picture of a new pipeline was wrong** in D3D11 programs that read a texture without a sampler (`Load`; an error in Mesa since March 2026, the installed package has it too). Found on the way and fixed: section "The first picture".
- **Checks on the last commit, 2026-12-23, dev and release driver:** uploads four ways, 32 images each, 0 wrong. CTS, the 6389 BC cases: exact 0 failed, packed 0 failed, lowmem 511, the same cases as ever. `dxbc11 check`, `dxbc11 first` and `dxbc12` pass in every mode, packed gives the texels of exact. Border colours 0 wrong. CTS, 9913 cases with linked pipelines: 1 failed (262 before), it fails with older drivers too. CTS, 200,809 cases from all groups (dev driver): 0 failed; left out are the `constant_data` cases, which run into the GPU watchdog. Both new commits build alone.
- **Checks before these two commits, all on commit 43698f11daa (dev and release driver built from it):** each of the 21 commits builds alone. Uploads four ways: 32 images, 0 wrong. CTS, 6389 cases with a BC format, of which 1714 are not supported: exact 0 failed, packed 0 failed, lowmem 511 failed (the same cases as before the last commits). `dxbc11 check` and `dxbc12` pass in every mode, packed gives the sums of exact. Border colours 0 wrong in every mode.
- **Not tested:** a commercial DirectX game, hours of play, other GPUs. Not explained: why exact is 5 % faster than every compressed format in 0 A.D. (Step 6).
- **For the owner to decide:**
  1. Whether `panvk_bcn_pack` becomes the exact mode's default (same pixels, about 60 % less memory while playing, uploads 2 to 4 times longer, noise reads up to 1.6 times slower, see "Reading").
  2. ~~BC6H UFLOAT in lowmem: 2x or 5x~~ Decided: 2x at most, and the errors fixed. Done.
  3. BC5, BC4 masks, BC2 and BC7 with noisy alpha in lowmem: 2x with a lower score than before, no difference seen at five times the size.
  4. BC4 in lowmem: 68 % of the native speed with the best picture (chosen), about 83 % or 100 % with a worse one.
  5. BC2, BC3, BC7 without TRANSFER_SRC in lowmem (0 A.D.): AFRC at 2x, nearly exact (chosen), or ASTC at 1x (`panvk_bcn_afrc_bpp=0`), the same speed.

## Results per format
2048x2048 with mips. Memory is a multiple of the blocks, **with / without TRANSFER_SRC**. DirectX games always have it, 0 A.D. does not. Upload: GPU time in ms, with TRANSFER_SRC, 0 A.D.'s blocks, median of 5 in turns on a quiet phone (`tools/bcn-test/bench_table.sh`). "Before" is `pave/bcn-native`.

**Lowmem**
| Format | Way chosen (with TRANSFER_SRC) | Memory before | Memory now | Upload before | Upload now |
|---|---|---|---|---|---|
| BC1 | reversible ASTC, no blocks kept | 3.00 / 2.00 | **2.00** / 2.00 | 0.39 | 0.44 |
| BC1 with cut-outs, text | the same | 3.00 / 2.00 | **2.00** / 2.00 | 1.04 | **0.58** |
| BC2 | blocks + ASTC | 2.50 / 1.50 | **2.00** / 2.02 | 1.46 | 1.43 |
| BC3 | blocks + ASTC | 2.50 / 1.50 | **2.00** / 2.02 | 2.23 | **0.97** |
| BC4 | reversible ASTC, no blocks kept | 3.00 / 2.00 | **2.00** / 2.00 | 0.76 | **0.42** |
| BC4 SNORM | blocks + EAC R11 SNORM | 3.00 / 2.00 | **2.00** / 2.00 | 0.93 | 0.98 |
| BC5 | blocks + EAC RG11 | 3.00 / 2.00 | **2.00** / 2.00 | **0.85** | 2.05 |
| BC6H UFLOAT | blocks + ASTC HDR | 5.00 / 4.00 | **2.00** / 1.00 | **1.97** | 6.08 (smooth pictures 3.0) |
| BC6H SFLOAT | exact, there is no signed HDR format this small | 9.00 / 8.00 | 7.00 / 6.00 | 1.69 | **0.98** |
| BC7 | blocks + ASTC | 2.50 / 1.50 | **2.00** / 2.02 | 2.73 | 2.66 |

- Smaller images: 256x256 at most 2.02, 128x128 2.08, 64x64 2.33, 16x16 6.96 (alignment of tiny images).
- BC2, BC3 and BC7 without TRANSFER_SRC went from 1.5x to 2x for a better picture (AFRC at 16 bits per texel, 2x is the goal). `panvk_bcn_afrc_bpp=0` gives 1x.

**Quality of lowmem**, 163 textures on the phone, read by a D3D11 shader (`dxbc11 show`) and compared with the exact mode (`tools/dxcube/show_compare.py`): 0 A.D., photos, gradients, text, cut-outs, masks, normal maps, HDR. PSNR in dB over the format's channels, a texture without any error counts as 80; the largest error is of 255.
| Format | Textures | Before: mean / worst / largest | Now: mean / worst / largest | Seen at five times the size |
|---|---|---|---|---|
| BC1 | 38 | 59.9 / 39.7 / 165 | **63.3 / 40.6 / 138** | no difference but single texels, fewer than before |
| BC2 | 18 | 54.8 / **36.8** / 89 | **55.7** / 33.2 / **64** | none (noisy alpha is worse by the score) |
| BC3 | 39 | 52.1 / 38.7 / 59 | **53.2 / 40.6 / 40** | none |
| BC4 | 6 | **exact** to 8 bits | 66.3 / 53.0 / 17 | none |
| BC5 | 10 | **exact** to 8 bits | 54.0 / 46.7 / 10 | none |
| BC6H, clipped to 8 bits | 10 | **62.9 / 57.8 / 4** (at 5x the blocks) | 45.0 / 28.9 / 171 | none; before the last commit yellow strokes and coloured spots |
| BC7 | 43 | **55.3 / 38.9 / 59** | 53.7 / 34.1 / 76 | none |

**Exact mode** (not one texel changed)
| Format | Memory before | Memory now | Packed, 0 A.D. textures | Upload before | Upload now | Upload packed |
|---|---|---|---|---|---|---|
| BC1 with alpha | 9.00 / 8.00 | 9.00 / 8.00 | 5.0 / 4.0 | 0.73 | **0.61** | 2.04 |
| BC1 without | 9.00 / 8.00 | **7.00 / 6.00** | 5.0 / 4.0 | 1.02 | **0.48** | 2.05 |
| BC3 | 5.00 / 4.00 | 5.00 / 4.00 | 3.1 / 1.9 | 0.94 | **0.74** | 2.11 |
| BC4 | 5.00 / 4.00 | 5.00 / 4.00 | 1.9 / 2.2 | 0.72 | **0.41** | 1.00 |
| BC5 | 5.00 / 4.00 | 5.00 / 4.00 | 4.4 / 3.5 | 0.87 | **0.70** | 2.67 |
| BC6H | 9.00 / 8.00 | **7.00 / 6.00** | 5.0 / 3.6 | 1.53 | **0.97** | 4.13 |
| BC7 | 5.00 / 4.00 | 5.00 / 4.00 | 3.0 / 1.8 | 1.31 | **0.66** | 2.08 |

- The packed numbers depend on the textures and the two of a row come from different sets (with: the scene's own, without: the 120 of E0.2).
- BC2: 5.00 / 4.00, upload 0.93 -> 0.74, packed 2.37. BC4 SNORM: 0.98 -> 0.40, packed 1.12. BC6H SFLOAT: 1.78 -> 0.99, packed 4.24.
- BC1 without alpha, BC2 and the SNORM and SFLOAT formats were measured in a second run (BC2 and the two signed ones with the blocks of BC3, BC4 and BC6H). BC3 as the control gave the same as in the first: 0.96 -> 0.77 and 2.30 -> 0.96 in lowmem.

**Random blocks, the worst case no texture reaches** (upload with TRANSFER_SRC, ms, before -> now): lowmem BC1 5.74 -> **7.51, slower**, BC2 1.43 -> 1.89 slower, BC3 2.28 -> 1.63, BC7 2.88 -> 3.15 (2.71 to 4.29). Exact BC1 0.96 -> 0.70, BC3 0.98 -> 0.77, BC7 1.62 -> 0.86.

**Reading** (`sample.sh`, hardest mode: eight images, between mips, at an angle, 2x anisotropic; the images hold noise, which AFBC cannot make smaller), ms, less is better:
| Format | Exact | Packed | Lowmem |
|---|---|---|---|
| BC1 without alpha | 46.7 | 74.9 | 16.8 |
| BC1 with alpha | 62.3 | 80.5 | 18.0 |
| BC3 | 62.0 | 84.8 | 28.1 (AFRC), 17.2 (ASTC, `panvk_bcn_afrc_bpp=0`) |
| BC7 | 62.7 | 75.8 | 26.8 (AFRC) |

So packed noise reads 1.2 to 1.6 times slower than unpacked. With real textures the D3D11 scene gains (154 instead of 99 fps) and 0 A.D. stays about even (84 to 85 against 86 to 87).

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
- **Out of date since the evening of 2026-12-23:** see "BC6H without wrong colours".

### Steps 3 and 4: the driver, 2026-12-22 and 23
Commits on `pave/bcn-2x`, one per format, then AFRC at 16 bits per texel, the decode shader writes the kept blocks itself, no page rounding, AFRC only where it fits.

- **Gates** (driver with asserts): `bcn_upload` exact, exact noread, lowmem, lowmem noread, 32 images each: 0 wrong. CTS exact 6,389 cases: 0 failed. CTS lowmem: 511 failed, the same as before, all on colour values of blits.
- **There and back:** BC1 on the phone 318,111,744 blocks and BC4 63,307,776 blocks: 0 wrong. BC2, BC3, BC6H, BC7: 4,194,304 random blocks each on the PC give no illegal ASTC block.
- **Memory** (with / without TRANSFER_SRC): 1024x512 2.00 / 2.02; 256x256 2.00 / at most 2.02; 128x128 2.02 / at most 2.08 (BC4 SNORM 2.07); 64x64 2.08 / at most 2.33 (BC4 SNORM 2.29); 16x16 3.13 / at most 6.96 (alignment of tiny images); 1000x600 2.02 / at most 2.06.
- **Exact mode got faster on the way** (2048x2048 with mips, old to new): BC1 1.15 to 1.12, BC3 1.19 to 1.11, BC4 1.11 to 0.95, BC5 1.12 to 1.08, BC6H 1.63 to 1.37, BC7 1.40 to 1.21 ms.
- **Failed:** real loops in the BC7 shader (`[[dont_unroll]]`): 75 to 84 spills and 5.6 to 7 ms. A second weight plane in BC6H: spills and 0.25 dB only. Hidden plane aligned to 4096: 0.3 to 1 %, not worth a rule.

### BC6H without wrong colours, 2026-12-23
The owner wants BC6H at 2x at most, and the errors gone. Where they came from:

1. **Two lines of colours on one.** Most BC6H blocks have two subsets, a line of colours each. The shader put all 16 texels on one line. White letter on blue: yellow.
2. **Weights that made black colourful.** The fit counted a texel's channel by how much a screen shows of it. A nearly black channel then counted for nothing and became the mean of the two others: green, red and blue spots at dark edges, up to 253 of 255.
3. **Smaller ones:** of the eight ways ASTC's HDR mode has to store the ends, only the one with the best estimate was tried; and a line through few levels could reach far beyond its texels, brighter than anything in the block.

The new shader (`bcn_bc6_astc.comp`): all texels count the same, and a channel that is dark in the whole block a little less (a quarter of what it is darker, in stops). What is nearly black (1.6 of 255 on a screen, or 8 stops below the brightest of the block) counts as black. One line with 12 or 16 levels or two lines with 3 or 6, chosen by the error to expect. Two of ASTC's patterns are tried: the one nearest to BC6H's own shape, and of 64 the one nearest to a cut through the middle of the single line. The ends stay near their texels and are really rounded in the best two of the eight ways.

All blocks of ten HDR textures (512x512), tone mapped and with a screen's gamma, dB / largest error of 255:

| Texture | Before | Now | BC6H itself against its source |
|---|---|---|---|
| text | 36.3 / 59 | **39.5 / 44** | 40.9 / 31 |
| lamps | 48.9 / 18 | **52.2 / 13** | 47.6 / 12 |
| sky | 66.4 / 1 | **71.6 / 0** | 74.1 / 1 |
| dark | 60.7 / **6** | **61.2** / 7 | 60.5 / 6 |
| photo 0 | 45.9 / 13 | **47.8 / 12** | 46.7 / 13 |
| photo 1 | 48.6 / 12 | **51.6 / 7** | 51.7 / 7 |
| photo 3 | 31.2 / 253 | **35.1 / 53** | 33.7 / 61 |
| photo 5 | 51.0 / 25 | **53.8 / 18** | 53.9 / 15 |
| photo 7 | 37.1 / 129 | **42.6 / 48** | 43.2 / 41 |
| neon (pure colours, new) | 30.1 / 253 | **42.6 / 61** | 42.5 / 112 |
| mean | 45.6 | **49.8** | 49.5 |

- **The CTS found a mistake in the first version of this fix.** It had no weights at all, and 29 cases more failed in lowmem (540 instead of 511). Its blocks are nearly pure colours, one channel up to 1000 times brighter than the others, and the bright one paid for the dark ones: blue 0.36 instead of 0.47. None of my nine textures had that. So: a tenth texture of coloured light, and the mild weight above, chosen over all ten textures and not over the CTS's eight blocks.
- **In words:** the second format now adds about as much error as BC6H itself made when the texture was packed. Without any error it is not possible at 2x: ASTC HDR has 128 bits for the block, as BC6H, but not its shapes and ends.
- The strongest encoder I could write (all 1024 patterns, all layouts, every way to store the ends; seconds per texture on the PC) gets 3 dB more in the mean, text 44.4 / 21, photo 3 37.7 / 27. That is the format's limit.
- **Looked at in six times the size**, at the worst places of the old and of the new way: the yellow stroke, the violet boxes and the green, red and blue spots are gone. What is left are single texels with a slight tint.
- **On the phone** through Direct3D 11 (`dxbc11 show`), clipped to 8 bits without a tone map, which is harder on bright places: the row in "Quality of lowmem". Looked at in five times the size at the worst places of neon, photo 3 and text: no difference to exact.
- Repeat it: `SPV=<dir> tools/bcn-test/bcn_2x.sh quality bc6 <textures>`, with `EACH=1` per texture. It now measures as above and prints BC6H's own error too.
- **Speed in a scene:** `dxbc11 scene` with BC6H only, three rounds in turns: 239.4 fps, 98 % of the native reference (244.2), 1 % low 211 (212), exact 59.7. As before the change, the texture is as large and read the same way.
- **The price is the upload**, GPU ms for 2048x2048 with mips, median of three in turns, before and now: 0 A.D.'s blocks 2.29 and 6.08, sky 2.19 and 3.04, photo 3 2.29 and 6.58, text 2.32 and 6.39. Blocks with one line of colours stop early.
- **While streaming** (1024x1024 textures replaced in every frame, far more than a game does), before and now: BC6H only 192 and 154 fps, mix 1 per frame 233 and 225, mix 4 per frame 160 and 145. No frame over 50 ms.
- **How the time came down** (the first version took 21 ms, 136 spills): one half after the other instead of both at once; the words of texels turned in place in real loops; places on the line and levels in integers, two texels per multiplication; values of a table turned into constants by unrolling; the two tries for the ends share their code; no second line when rounding alone would cost more than the single line's error. 18 spills were left, all outside of loops; the weights for dark channels made them 25 (about 0.1 ms).
- **Tried, not kept:** the two best candidates packed and compared (+0.27 dB), a second plane of weights (+0.1 to 0.4), 4 levels (+0.13), all 437 patterns (+0.1), one try for the ends (0.4 ms less, -0.8 dB), one pattern less (1.2 ms less).
- **Checks:** 4,194,304 random blocks, 0 illegal. The rest under "State".

### The first picture, 2026-12-23
`dxbc11 show` gave a black first picture in every mode, exact too, also for a plain RGBA8 texture. Halved down: only `Load` (no sampler), only the first draws of a pipeline, never with `dxvk.enableGraphicsPipelineLibrary = False`, never on lavapipe.

- **Cause:** DXVK draws the first pictures of a new pipeline with one that is linked from libraries and swaps in the optimised one later. In linked pipelines PanVK's fragment shaders need a descriptor per varying, and the driver's dummy sampler comes after those. The shader got the sampler's place written in before the driver knew how many there are, so it took a varying's descriptor for a sampler and read 0. Mesa counted before the compile until caf5a2640b1 (March 2026) and after it since. Our clip/cull test (`6a9b9cdcdcd`) adds up to four varyings to each linked pipeline, so here every one was hit.
- **Fix:** count first (`panvk: place the dummy sampler where linked pipelines read it`).
- **Proof:** `dxbc11 first`, four target formats, every byte of the first picture wrong before, 0 now. CTS, 9913 cases with linked pipelines, clip distances and barycentrics: 262 failed before, 1 now, no new one. Repaired: `descriptor_limits`, `push_descriptor`, `input_attachments`, `emulate_msrtss`, `sample_id` and others.
- In this report's quality tables one picture of the 163 was black in all modes and had counted as equal (BC1 `alpha_glow`); measured again, the BC1 row is corrected.

### Step 5: D3D11 through DXVK, 2026-12-23 (`tools/dxcube/dxbc11.cpp`)
- `dxbc11 check`: 13 formats, 25,790 blocks each, created with data, CopyResource, UpdateSubresource, regions and from a UINT texture, read back: 0 wrong, exact and lowmem. (The first version copied regions between textures without looking at the result; fixed and run again.)
- `dxbc11 scene`, 48 textures, three alternating rounds. "Native" is the measuring switch `PANVK_DEBUG=bcn_measure_native_wrong_colours`: the raw blocks read as ASTC or EAC, so wrong colours and the speed of a real compressed format. (The opacity of this scene is a constant, not a texture's alpha, so what Step 6 says about this reference does not matter here.)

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

1 % low (fps) / p99 (ms) of the same runs, median of three; exact and packed from the runs after E4, where the native reference had 236 / 3.74 in the mix:
| Scene | Exact | Packed | Lowmem | Native |
|---|---|---|---|---|
| mix | 88 / 10.59 | 134 / 7.08 | 204 / 4.00 | 243 / 3.68 |
| BC1 | 83 / 11.30 | 137 / 6.11 | 233 / 3.78 | 233 / 3.62 |
| BC3 | 76 / 11.17 | 127 / 6.57 | 211 / 3.85 | 223 / 3.75 |
| BC4 | 170 / 5.04 | 173 / 4.83 | 180 / 4.66 | 263 / 3.27 |
| BC5 | 88 / 11.12 | 107 / 8.83 | 220 / 3.87 | 260 / 3.63 |
| BC6H | 56 / 17.47 | 78 / 11.30 | 196 / 4.67 | 198 / 4.59 |
| BC7 | 84 / 11.04 | 127 / 6.41 | 211 / 3.85 | 204 / 3.74 |
| mix, 1 texture replaced per frame | | | 173 / 5.48 | 207 / 4.24 |
| mix, 4 per frame | | | 113 / 8.26 | 192 / 4.56 |

- BC4 is slow because FP16 decode of ASTC filters at half rate. The two other ways: ASTC with 8-bit decode about 83 % of native and 2 to 8 dB worse, EAC R11 100 % and 13 dB worse.
- Streaming (1024x1024 textures replaced every frame), exact / lowmem / native fps: mix 1 per frame 90.7 / 216.6 / 264.4; mix 4 per frame 82.6 / 145.3 / 246.9; BC7 2 per frame 85.6 / 143.6 / 254.3. No frame over 50 ms anywhere.
- **So the goal of 90 % is met for drawing, but not for BC4 (68 %) and not while a new texture arrives in every frame** (82 %, with four 59 %): turning the blocks into ASTC takes GPU time that a native format does not need.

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
- **Added on 2026-12-23:** the colour transform YTR for BC6H too, 9 HDR textures 3.87x to 3.64x of the blocks, every texel the same.
- **Tried, no gain:** superblocks of 32x8 texels and split ones (0 to 0.5 % larger in every format, `MOD` in `bcn_afbc.c`), superblocks at 32 or 64 bytes (0 to 1.5 % slower, more memory), all memory in one piece instead of in steps (within 1 %, so the size of the pages does not matter), no YTR (8 to 15 % larger), RGB8 for BC1 without alpha (1.2 % smaller).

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

### E5: faster decoding, 2026-12-23 (in the exact mode, on by default)
**What was slow:** the shaders wrote every texel with an image store of its own. In the U-interleaved layout a 4x4 block is one piece of memory, so the driver now gives the shader the address, and a block goes out in one to four 16-byte stores (`BCN_TILED` in `bcn_common.h`). One warp of 16 invocations is one 16x16 tile.

| 2048x2048 with mips, 0 A.D. blocks, ms | BC1 | BC3 | BC4 | BC5 | BC6H | BC7 |
|---|---|---|---|---|---|---|
| no TRANSFER_SRC, before | 0.75 | 0.79 | 0.69 | 0.74 | 1.28 | 1.06 |
| after E4 and E5 | **0.61** | **0.55** | **0.32** | **0.65** | **0.89** | **0.67** |
| with TRANSFER_SRC, before | 0.81 | 0.83 | 0.84 | 0.85 | 1.38 | 1.08 |
| after | **0.62** | **0.79** | **0.41** | **0.69** | **0.98** | **0.80** |

- BC4 and BC5 also got a palette with fewer steps (`bcn_rgtc.h`); `bcn_magic.py` proves it for every pair of end values, all four kinds. BC7 makes all weights of a block at once (`bcn_bc7_tiled.comp`).
- **Where the limit is:** a shader that only writes the same bytes needs 0.33 to 0.36 ms for the 16 MiB of a 2048x2048 level (50 to 58 GB/s). BC1 (0.33), BC3 (0.36) and BC5 (0.36) are there, BC4 (0.19) and BC7 (0.41) within 10 %. BC6H (0.70, floor 0.63) was the last one with arithmetic left; E4 took a quarter of its bytes.
- **Tried, no gain:** sorting the blocks by mode first (sorted blocks are only 5 to 9 % faster, less than the sorting costs), BC7's new way with image stores, all weights at once in BC6H, the order of lanes in the lowmem transcoders.
- In the packed mode only BC4 and BC7 use it. The others got 1 to 8 % slower: there the decode overlaps with the render pass and the pack shader, all three wait for memory, and a faster decode only takes it from the other two.

### E4: small gains without a catch, 2026-12-23 (in the exact mode, on by default)
- **BC6H and BC1 without alpha lose the fourth channel**, which was always 1: R16G16B16_SFLOAT and R8G8B8. The GPU cannot store to these formats with image stores, but E5 writes memory, so it does not have to. ARM's own driver for this GPU lists both as sampled with filtering (`cmd gpu vkjson`).

| 2048x2048 with mips | Before | After |
|---|---|---|
| Memory with / without TRANSFER_SRC, times the blocks | 9.00 / 8.00 | **7.00 / 6.00** |
| Upload BC1 without alpha, no TRANSFER_SRC / with | 0.56 / 0.70 ms | **0.41 / 0.47 ms** |
| Upload BC6H | 0.90 / 1.15 ms | **0.89 / 0.98 ms** |
| D3D11 scene BC6H | 44.9 fps | **59.5 fps** |
| D3D11 scene mix (one BC6H texture in it) | 95.0 fps | **99.4 fps** |
| Reading BC1 without alpha, dense / scattered | 25.6 / 0.40 Gtexel/s | **30.7** / 0.41 |
| Reading BC6H, dense / scattered | **8.8** / 0.22 Gtexel/s | 8.2 / **0.28** |

- This is better than hiding the blocks in the unused alpha (8x instead of 9x), so that was not built. DXVK always takes BC1 with alpha, so only native Vulkan programs gain from the BC1 part.
- The packed mode keeps four channels: AFBC has no R16G16B16_SFLOAT, and R8G8B8 was only 1.2 % smaller there.
- **Border colours, a bug found on the way:** outside of a BC1_RGB or BC6H image a transparent border gave alpha 0, Vulkan wants 1 (all modes, also the installed driver). Fixed with the view's swizzle, new test `tools/bcn-test/bcn_border.c`: 12 formats, 3 border colours, 4 wrong before, 0 now in every mode.
- **Checks after E4 and E5:** `bcn_upload` in four ways and packed: 0 wrong. CTS 6,389 cases: exact 0 failed, packed 0 failed, lowmem 511 as before. `dxbc11 check` PASS, `dxbc12` PASS with the same texels as before in every mode.

### Step 6: 0 A.D., 2026-12-23
`tools/bcn-test/game-0ad.sh`, map arcadia, camera still, its own 60 fps limit lifted, seconds 20 to 42, every way three times in turns, the third time in the opposite order (the old driver once).

| Way | fps | Of the fair reference | 1 % low | p99 | BC memory, settled / peak |
|---|---|---|---|---|---|
| Exact, before | 87.0 | | 41 | 21.2 ms | 426 / 466 MiB |
| **Exact** | 86.0, 87.4, 85.8 | 107 % | 43 to 45 | 21.0 to 21.7 ms | 400 / 404 MiB |
| **Exact, packed** | 83.6, 84.7, 84.8 | 105 % | 42 to 45 | 21.0 to 22.0 ms | **163** / 318 MiB |
| Lowmem, before | 82.6 | | 40 | 22.8 ms | 128 / 145 MiB |
| **Lowmem** | 82.2, 82.4, 82.5 | 102 % | 41 to 43 | 22.1 to 22.4 ms | 138 / 168 MiB |
| Lowmem, only ASTC (`panvk_bcn_afrc_bpp=0`) | 81.8, 81.7, 81.3 | 101 % | 40 to 42 | 21.7 to 22.3 ms | **64** / 116 MiB |
| Fair reference | 81.2, 80.2, 80.5 | 100 % | 41 to 43 | 22.3 to 23.0 ms | |
| Raw reference (92 fps, on another run) | 92.6, 91.8 | | 45 | 21.3 ms | |

No frame over 50 ms in the window of any run, 5 to 7 while the map loads, also with the references. When the phone is hot all ways lose about 20 % (exact 69, lowmem 64, raw reference 72).

**Why lowmem looked slower than native.** Against the raw reference lowmem has 89 %, just under the goal of 90 %. That reference draws another scene:
- It reads the blocks of BC3 as ASTC. They are mostly not legal, and the GPU gives opaque magenta: 99 to 100 % of the texels of every tree and palm tested, where 38 to 77 % should be transparent. Leaves become solid quads and hide what is behind them. BC1 without alpha was read as a format with holes.
- **The fair reference** (now part of the measuring switch, together with `panvk_bcn_lowmem=true`) reads only the formats without alpha raw. It is as fast as lowmem.
- Its limit: BC3 goes through the same ASTC blocks in both, so for BC3 it is equal by design. The raw reference samples BC3 as ASTC too, there is no faster format of that size to compare with.

**Why exact is 5 % faster than all compressed formats here.** Not the reading of textures: eight images per pixel, between mips, at an angle, 2x anisotropic, ASTC needs 16.5 ms, native 16.4 ms and exact 62 ms (BC3, `tools/bcn-test/sample.sh`; 20 seconds of load change nothing). The GPU is 100 % busy in every way (`tools/bcn-test/gpu_clock.py`). In the hot runs the GPU clock was 631 to 666 MHz with ASTC and with the native format against 662 to 668 with exact, and a frame took about 2 to 3 % more cycles. It is the same with a format the hardware knows, so it is not the transcoding. The reason behind it is **not found**.

**Tried for it, no gain:**
- ASTC blocks in Mali's U-interleaved tiles instead of rows: 0 A.D. 81.6 and 82.1 against 82.0 and 82.1 fps, reading at random places 60 % slower.
- Writing the blocks of BC1 and BC4 by address: 26 % and 10 % faster in four measurements in a row, then 0 % in seven others on the same phone with the same files. Not kept. In the first four the untouched driver was slow too (0.67 to 0.76 instead of 0.42 ms), so the phone's memory was in another state then. Uploads are only compared when the old driver gives its usual time.
- GPU timestamps while a game runs are of no use (0.00 ms for a whole upload).

### E0.1, E1, E3 and E6: textures nobody looks at, 2026-12-23 (not built)
- **E0.1:** with a still camera 0 A.D. reads 50.5 of its 85.3 MiB of BC blocks per frame (59 %; 205 of 359 images), the same ones for 10 seconds.
- **E1 (decode only what is used) and E3 (fold what is not used any more):** the driver would have to know what a submit reads. All three ways to DirectX and 0 A.D. bind through descriptor buffers or descriptor indexing (E0.3), which it cannot see. A wrong guess reads memory that is gone, a GPU fault or a wrong picture. So the 41 % of this scene stay out of reach without help from the programs, and without TRANSFER_SRC the blocks would have to be kept for it (1x more).
- What is left of the idea is E2: packing takes more than that (60 %) and needs no guess.
- **E6 (the shader reads the blocks itself):** an estimate only: every filtered read becomes 4 to 8 block decodes in the shader, at least 5 times slower than today. Not built.
- **Where the limit of the exact mode is:** time: BC1, BC3 and BC5 decode as fast as the GPU can write the bytes, BC4 and BC7 within 10 %. Memory: AFBC packed to the byte is the smallest exact form this GPU can sample; 32x8 and split blocks gave 0 to 0.5 %. No step of 5 % or more is known that does not need E1 or E3.
