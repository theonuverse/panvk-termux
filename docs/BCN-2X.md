# BC textures at 2x: work log

Task: [PROMPT-BCN-2X.md](PROMPT-BCN-2X.md). Mesa branch `pave/bcn-2x` (on `pave/bcn-native`, 83 patches). Nothing installed, nothing pushed.
Read this file first when you continue in a new chat; it is updated after every step.

- **Goal 1, lowmem:** every BC format at most 2.05x of its blocks with TRANSFER_SRC, the blocks readable bit for bit.
- **Goal 2, exact mode:** as little memory and GPU time as possible, not one pixel changed.

## State
- **Done:** steps 0, 1 and 2; E0.3 and E0.4.
- **Next step:** 3, the shaders in GLSL (first on the PC with lavapipe, judged with `astc4x4.h`), then the driver. E0.1 and E0.2 are still open.
- **For the owner to decide at the end:** BC5, BC6H UFLOAT and hard-edged BC4 masks are at 2x with a worse picture than today's lowmem.

## Per format (lowmem, with TRANSFER_SRC)
| Format | Before | Way chosen | Memory now | Quality before (mean / worst) | Quality now | State |
|---|---|---|---|---|---|---|
| BC1 | 3x | reversible ASTC | 2.0x | 57.6 / 54.0 dB | 59.6 / 55.3 dB | proven on the PC |
| BC2, BC3 | 2.5x | blocks + ASTC | 2.0x | 45.5 / 36.4 dB | about 47.5 / 39.2 dB | upper bound known |
| BC4 | 3x | reversible ASTC | 2.0x | 69.9 / 61.7 dB | 68.5 / 57.3 dB | proven on the PC |
| BC4 SNORM | 3x | blocks + EAC R11 SNORM | 2.0x | | | |
| BC5 | 3x | blocks + EAC RG11 | 2.0x | 62.1 / 61.6 dB | 52.8 / 47.3 dB | CPU encoder exists |
| BC6H UFLOAT | 5x | blocks + ASTC HDR | 2.0x | 71.8 / 70.2 dB | about 50 / 43 dB | upper bound known |
| BC6H SFLOAT | 9x | stays exact | 9x | exact | exact | no way known |
| BC7 | 2.5x | blocks + ASTC | 2.0x | 54.8 / 40.2 dB | about 54.4 / 39.5 dB | upper bound known |

The numbers are from the 0 A.D. textures, as in the prompt. Photos, normal maps, text and masks are in the log.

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
- Works on the memory PanVK already uses (SAME_VA, CPU and GPU mapped): a region shrinks to any size, 0 included, and grows back at the same address. What stays committed keeps its contents, what comes back is zero.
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
