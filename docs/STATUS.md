# Status and handoff

## Next session: start here (written 2026-12-13, about 04:20)
**Next step: make D-0004 (kbase memory) pass on the phone.** The code is patch 0005 (`WIP`, in `build/mesa` and `driver/patches`). The 2026-12-13 run had 10 failures:
- `MEM_ALLOC` with `COHERENT_SYSTEM | COHERENT_SYSTEM_REQUIRED` returns ENOMEM; without them (GPU_UNCACHED) it works. Suspect `is_io_coherent`: zenithblue always reports false for kbase.
- `MEM_IMPORT` of a dma-heap buffer returns ENOTTY. Cause unknown.
- A GPU_UNCACHED region reads back wrong through the CPU. Cause unknown.

**First thing to run:** `build/handoff/kbase_raw.c`, a raw-ioctl program that tries each flag on its own and prints the kernel's coherency mode. It has not run yet (one compile error, since removed). To build it: `scripts/driver/phone-sync.sh`, copy it to the guest's `src/panfrost/lib/kmod/`, append `build/handoff/probe.meson` with `kbase_probe` renamed to `kbase_raw` to `src/panfrost/lib/meson.build`, then `ninja -C ~/build/mesa-dev src/panfrost/lib/kbase_raw`. `kbase_probe.c` next to it is the D-0004 "Done when" test. Never commit either.

Then:
- Reword patch 0005 (drop `WIP`, fix `Tested:`), `scripts/driver/export.sh`, tick D-0004.
- **P0.7:** the CTS build was at 1395 of 1544 (log `~/logs/cts-build.log`, then `ALLDONE` in `~/logs/d0001.log`; a watcher releases the Termux wake lock when `ninja` ends). Run `deqp-vk --deqp-case=dEQP-VK.api.info.instance.extensions` with `VK_DRIVER_FILES=/usr/share/vulkan/icd.d/lvp_icd.aarch64.json`, then tick it.
- **P0.6:** write the dev ICD, check that `vulkaninfo` loads the dev library, record the build times.
- **D-0005 and later need Opus at high or xhigh:** tell the owner before starting.

The owner wants one session to do its own share of the plan, write it down and leave the rest to the next one.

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
- D-0004 open 2026-12-13: written (patches 0004 and 0005), builds on the phone, fails there (see the top section). Differs from the plan: no `ALLOC_ON_FAULT` (PanVK only asks for it on v9 and older).
- 7.2 code 2026-12-13: a dma-buf commit waits for its implicit fence (`DMA_BUF_IOCTL_EXPORT_SYNC_FILE`), later commits queue behind it; host tests `tests/dmabuf_fence.rs`. Open: the phone check (needs our driver as the dma-buf producer). `TWL_GL_FLUSH_SYNC` stays for Termux-native sessions until 7.9 / Phase 9. Subsurface sync mode is still treated as desync, as before.
- PC build tools reinstalled 2026-12-13 in `~/android` only (`wayland/setup.sh`); the APK builds and installs.
- P0.6 partly 2026-12-13: `scripts/phone/guest.sh` runs commands (stdin passes, `-d` for long jobs). Meson setup of upstream Mesa e925789d72 works in the guest (crate wraps downloaded once); first full build running.
- P0.7 open: CTS still building (1395 of 1544).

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
