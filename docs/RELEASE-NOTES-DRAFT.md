# Release notes (DRAFT, not published; no tag yet)

The old `0.1.7` release stays as it is until the cut-over. Written 2026-12-19.

## pave-mesa-vulkan-panvk (Fedora 45, aarch64)
- File: `pave-mesa-vulkan-panvk-27.0.0~git20261212.e925789d72d-1.pave1.fc45.aarch64.rpm`
- SHA-256: `a8a1a559bbe0978e4a677b698f8347ed824e8a430c8999eb742980d179a9d828` (the RPM built by CI, `driver-rpm` run 50523622014; this is the file that was tested below).
- A first RPM built on the phone (`d8cedd8b0cfe7b66a659d2a65c56d4bc6ce8bf49065e679f57929e37d884adc0`) differs by 1,808 bytes, all in `libvulkan_panfrost.so` (code generation: `.text` 4.5 KB apart; same file list, same metadata apart from build host and time). It passed the same tests, but it is not the release file.
- Vulkan 1.4.370, Mesa 27.0.0-devel on upstream `e925789d72d`, patches 0001 to 0041 (`driver/patches`).
- Target: Mali-G1-Ultra MC12 (Dimensity 9500, arch v14) on the vendor kbase kernel driver.
- Installs `/usr/lib64/pave-mesa/libvulkan_panfrost.so` and `pave_panvk.aarch64.json`; Fedora's Mesa is left alone.

## What is new
- One kernel group per queue group on kbase uAPI 1.35 and later (16-byte USER_IO stride, tiler OOM handler per group). `PANVK_KBASE_SPLIT=1` brings the old split layout back; kernels older than 1.35 use it.
- Incremental rendering works: a render pass larger than the tiler heap no longer kills the device. Heaps need at least 2 chunks (`PANVK_TILER_MAX_CHUNKS` below 2 is raised to 2).
- Debug aids: `PANVK_HANG_WATCH=<s>`, `PANVK_HEAP_STATS=1` (heap size and peak through the uAPI 1.34 ioctl).

## Tested (2026-12-19, Xiaomi 17T Pro, Fedora 45 guest, the CI RPM above installed, no `VK_*` overrides)
- glmark2 (Zink) full run: score 284; vkmark score 761 (vertex 762, cube 760); no error, logcat clean, SystemUI 462 MB.
- Vulkan CTS 1.4.7.2, 1/16 sample, 196 groups: pass 62,988, fail 0, crashed 0, not supported 160,636 (the same counts as the phone-built RPM and the dev build).

## Caveats
- Observation, not investigated: Android SystemUI memory was 439 MB after the first smoke run and 462 MB after the CI RPM's runs (425 to 451 MB in earlier runs, so within the usual range; no leak check was done). The earlier 8.5 GB growth (2026-12-16) has not been reproduced and its cause is unknown.
- The RPM is **unsigned** (`dnf` skips the OpenPGP check).
- **Conformance version is 0.0.0.0**: this is not a conformant implementation.
- **Issue #1** (reboot or kernel panic on a Mali-G615 tablet under sustained Zink load) is not settled; no 30-minute stress run has been done.
- `vkCmdWaitEvents` with only `HOST` in `srcStageMask` does not wait.
- 17 `query_pool.occlusion_query.copy_reset_results_*size_64*with_availability*` CTS failures predate this series (not in the 1/16 sample).
- **Patch 0037 (`egl/wayland`) is not in this RPM.** It ships in the rebuilt Fedora `mesa*` packages (`mesa/`, `mesa-26.3.2-2.fc45.pave1`).
- Only a 1/16 CTS sample was run, not the full list.
