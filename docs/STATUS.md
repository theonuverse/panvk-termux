# Status and handoff

## Next session: start here (written 2026-12-13, evening)
**Next step: D-0007, PanVK's CSF code uses the kmod primitives** (plan §6.6): split the kernel-ring submit path into `csf/panvk_vX_queue_submit_kernel.c`, chosen at queue init by `pan_kmod_csf_submit_model()`. Then D-0008 to D-0010. Opus at high or xhigh. D-0006 (patch 0007) already routes every panthor call in PanVK through `pan_kmod_csf_*`; read its note in the plan before starting. D-0005's box stays open until its CTS check (needs D-0009 and D-0010).

Build trees in the guest: `~/build/mesa-dev` (`panthor,kbase`, the one to install), `~/build/mesa-panthor` (`panthor` only) and `~/build/mesa-kbase` (`kbase` only, made for D-0006). After `phone-sync.sh`, `ninja -C` each one that the change touches (about 5 minutes each when a meson file changed).

Throwaway programs in `build/handoff/`: `kbase_probe.c` (D-0004's test), `sync_probe.c` (D-0005's test), `kbase_raw.c` and `kcpu_raw.c` (raw ioctls). To run one on the phone: `scripts/driver/phone-sync.sh`, then `PW_SSH=... build/handoff/probe.sh <name>` (copies it, adds the target, builds, runs). By hand: copy the `.c` to the guest's `src/panfrost/lib/kmod/`, append `build/handoff/probe.meson` (rename the target for `kbase_raw`) to `src/panfrost/lib/meson.build`, then `ninja -C ~/build/mesa-dev src/panfrost/lib/kbase_probe`. Run it with `stdbuf -o0` so output survives a crash. Never commit either. phone-sync resets the guest tree, so copy them again after each sync.

Still open in Phase 0: P0.2 (`pave status` needs the CLI, 7.8), P0.3 (runtime directory, comes with the CLI), P0.5 (Plasma numbers, Phase 4).

`PW_SSH=<ask the owner> scripts/phone/guest.sh '<cmd>'` (`-d` for long jobs). Never write the password anywhere. No AI co-author on commits; Mesa patches end with `Generated-by: LLM`. Ask before installing packages. Stop only processes you started.

## Fedora + PanVK plan (`docs/PLAN-FEDORA-PANVK.md`)
- P0.1 done 2026-12-13: C1 kbase CSF 1.38, GPU 0xe8800010 (arch 14); C2 dma-heap `system` 248:0 and `system-uncached` OK; C3 sync_file export and import OK; C4 `wayland-0`, `termux-wayland.ctl` visible; C5 Pave starts from the guest (needs `am start --user 0` and Android variables, plan §3.2); C6 45 globals, `zwp_linux_dmabuf_v1` v4; C7 socket in `/tmp/pave-runtime-<uid>` binds (64-byte host path); C8 guest processes are in `top-app`, 8 CPUs, with Pave in front.
- P0.2 open: `scripts/guest/pave` is installed in Termux; `pave status` needs the guest CLI (7.8).
- P0.3 partly 2026-12-13: guest user `pave` with sudo (`sudo -n id -u` = 0). `/etc/localtime` = Europe/Berlin and `LANG=en_US.UTF-8` set. The runtime directory comes with the CLI.
- P0.4 done 2026-12-13: all three groups installed (owner's yes), 1257 RPMs. `vulkaninfo` shows llvmpipe only; `wayland-info` reaches Pave (`zwp_linux_dmabuf_v1` v4, main device 0xE280 = 226:128). rustc 1.100.0, bindgen 0.72.1, gcc 16.2.1, meson 1.12.1, KWin 6.8.4, Mesa 26.2.8.
- P0.5 partly 2026-12-13: 1000x `stat /` from `sh`: guest 14.4 s, Termux 10.2 s (mostly process start). Guest `free -m`: 11236 MB total, 5237 available (5544 after the installs). `ls -R /usr/share/icons`: 0.8 s. Open: memory with Plasma running and its start time (Phase 4).
- 7.1 partly 2026-12-13: `main_device` is the dma-heap; host tests 237 pass; on the phone `wayland-info` in Fedora shows main device 0xF800 (248:0). Open: `vkcube` presenting through dma-buf with our driver (needs D-0010..D-0012). Termux-native shim sessions no longer match (owner: fine).
- Driver series 2026-12-13: owner decided it is written by AI despite Mesa's `AGENTS.md`, for this repo only, never submitted upstream.
- D-0001 done 2026-12-13: default build differs from upstream only in assert line numbers; `-Dpanfrost-kmds=panthor` builds; a PanVK build without panthor is refused.
- D-0002 done 2026-12-13: `meson test pan_kmod_kbase_uapi` OK (gcc 16.2.1); clang `-Wall -Wextra -Werror` OK. Headers are from the Pixel 9 kernel (r52p0, uAPI 1.33), not developer.arm.com.
- D-0003 done 2026-12-13: on the phone pan_kmod opens kbase 1.38: Mali-G1-Ultra, 12 cores, 8 CSGs of 8 streams, 128 CS registers, 16 scoreboard slots, IO coherent (now doubted, see D-0004), 1 GHz timestamp. `libvulkan_panfrost.so` with kbase enabled builds.
- D-0004 done 2026-12-13: `kbase_probe` 0 failures on the phone (private, shareable export and re-import, executable, eviction, handle reuse). Fixes: no `COHERENT_LOCAL` together with `COHERENT_SYSTEM`; MediaTek's 40-byte `MEM_IMPORT` on ENOTTY; CPU maps a dma-buf through its own fd (LESSONS). The device stays IO coherent (ACE-Lite); GPU-side coherency is unproven until D-0009. Differs from the plan: no `ALLOC_ON_FAULT` (PanVK only asks for it on v9 and older).
- D-0005 written 2026-12-13 (patch 0006): `sync_probe` 0 failures in 6 runs on the phone, with the CPU playing the GPU (store, then `CS_EVENT_SIGNAL`): binary and timeline semantics, WAIT_FOR_SUBMIT/AVAILABLE, export and import, transfer, ANY and ALL, timeouts, fd leaks, 6 threads. Differs from the plan: 16-byte objects, host signal without KCPU, one command per enqueue (see the plan's D-0005 note). Open: the CTS groups (need D-0009, D-0010). For D-0009: GPU signals of an object with a queued KCPU write are not ordered behind it; the CS sync update must wake the kernel (zenithblue 077: system scope).
- D-0006 done 2026-12-13 (patch 0007): `pan_kmod_csf_ops` (csif info, flush id, groups, group state, tiler heaps, kernel-ring submit); panthor implements them with the ioctl code moved out of `panvk_vX_gpu_queue.c`, and PanVK calls them. PanVK no longer needs panthor in meson. Built on the phone with `panthor,kbase`, `panthor` and `kbase`, without warnings. Not run: there is no panthor hardware, and kbase gets its CSF ops in D-0008. Differences from the plan are in its D-0006 note (no user-ring ops yet, per-stream syncs, const csif pointer).
- 7.2 code 2026-12-13: a dma-buf commit waits for its implicit fence (`DMA_BUF_IOCTL_EXPORT_SYNC_FILE`), later commits queue behind it; host tests `tests/dmabuf_fence.rs`. Open: the phone check (needs our driver as the dma-buf producer). `TWL_GL_FLUSH_SYNC` stays for Termux-native sessions until 7.9 / Phase 9. Subsurface sync mode is still treated as desync, as before.
- PC build tools reinstalled 2026-12-13 in `~/android` only (`wayland/setup.sh`); the APK builds and installs.
- P0.6 done 2026-12-13: `scripts/phone/guest.sh` runs commands (stdin passes, `-d` for long jobs). Full dev build 848 s; sync plus an incremental build after a kmod change 26 s. `VK_DRIVER_FILES=~/.local/share/pave-dev/icd.json vulkaninfo` loads the dev library (no device yet, as expected before D-0010).
- P0.7 done 2026-12-13: CTS 1.4.7.2 built in 2584 s (`~/cts`, target `pave`). Against lavapipe: `api.device_init.create_instance_unsupported_extensions.basic`, `api.info.vulkan1p2.feature_extensions_consistency` and `api.smoke.*` (8/8) pass; the plan's `api.info.instance.extensions` does not exist in this version. Runner: `tools/cts/run_all.sh --guest`.

## Pave (the app): how to work
- Host tests: `scripts/test.sh` (full) or `--quick` (skips tests named `gpu_`, which need lavapipe): Rust, Kotlin logic (`wayland/app/test/`), Android cross-check (must be warning free), shim, smoke-runner self tests, clippy (informational).
- APK: `cd wayland && KEY=testkey.jks TWL_KS_PASS=<password> ./build.sh`. The password of Termux's public test key is in termux-app's `app/build.gradle`; never commit it. Tools come from `wayland/setup.sh` (into `~/android`).
- Device tests: `python3 wayland/smoke/run.py` (`wayland/smoke/README.md`); phone access is in the memory `phone-test-workflow`.
- Debug broadcasts (`am broadcast -a com.termux.pave.<X> -p com.termux.pave`): CLIP_SET/CLIP_SET_HTML/CLIP_GET, WM (`--es cmd mode:floating`), LAYOUT, KEYBOARD_TOGGLE, IME_*, TOUCH_MODE (`--es mode trackpad|direct`), EXTRA_KEYS (`--ez on true`), SCALE (`--ei scale120 240`, 0 = automatic).
- Conventions: one module per protocol group in `wayland/core/src`, a global in `EXPECTED_GLOBALS` (`tests/common/mod.rs`), a behaviour test per protocol, a row in the `wayland/README.md` matrix, one commit per sub-step (no AI co-author line). `Draw.uv` is `u0, v0, du, dv`, not corners.

## Pave: open items
- The CI and release workflows have never run; the release one needs the secrets `TWL_KEYSTORE_B64` and `TWL_KS_PASS`.
- Not done: `xdg-toplevel-drag`, window and dma-buf capture, Android-side drag and drop (`text/uri-list`), primary selection in data-control, external display, explicit sync, damage tracking.
- Known quirks: the soft keyboard pops up on the first key typed into a terminal and can reorder the first keys; a session lock whose locker died stays locked (`session:unlock`).

Older history (the Termux-native stack, up to 2026-12-06) is in git: `git show 2779093:docs/STATUS.md`.
