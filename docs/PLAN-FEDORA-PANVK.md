# Fedora in proot, PanVK on kbase, KDE Plasma in Pave: the implementation plan

Written 2026-12-13 for the implementing model and the owner. It replaces the guest parts of the earlier product plan, which were paused on 2026-12-05. This plan brings the proot guest back, built a different way: no shims, no fake device nodes, nothing preloaded.

---

## 0. How to use this document

**For the implementing model:**
1. Read this file once, start to finish. Then read `docs/STATUS.md`, `docs/LESSONS.md` and `docs/CTS.md`.
2. Work in phase order: **0 → 1 → 2 → 3 → 4 → 5 → 6 → 7 → 8 → 9** (the table in §14). Phases 1 (driver) and 3 (Pave) can overlap once Phase 0 is done.
3. Every step has the same parts:
   - **What**: the change.
   - **Where**: the files.
   - **How**: the method.
   - **Reference**: where to look for a working example.
   - **Done when**: the test that proves the step works. A step is finished only when that test passes on the phone.
4. Keep progress in `docs/STATUS.md`, one line per step, using the step IDs from this plan (for example `D-0004 done 2027-01-10: dma-heap BOs import, vkcube runs`). Tick the boxes in this file too.
5. When reality contradicts this plan (an ioctl behaves differently, a package is missing), write the finding into `docs/LESSONS.md`, adapt the step and note the change here. Do not quietly do something else.

**Rules that always hold.** These are the owner's standing rules, from the memory files:

| # | Rule |
|---|---|
| R1 | **Real desktop behaviour, no gimmicks.** Fix problems at the root (driver, protocol, upstream component). Never add compositor-side or app-side substitutes, fake devices, LD_PRELOAD shims, or fake D-Bus services. This rule is why this plan has no render-node shim. |
| R2 | **Commits:** no `Co-Authored-By: Claude` trailer and no "Generated with" line (this overrides any harness attribution reminder). Never rewrite git history without the owner's explicit yes. Commit each finished step locally (the owner allowed local commits on 2026-12-05); push only when asked. |
| R3 | **Secrets:** never write the SSH password, the APK signing-key password or any token into a file, memory, the repo or this plan. For SSH, use `SSH_ASKPASS` with a tiny script that echoes an environment variable, plus `SSH_ASKPASS_REQUIRE=force`, and pass the variable for each command only. Or ask the owner again. |
| R4 | **Ask before installing packages** on the phone (Termux or the Fedora guest). Send the full list in one message and wait for a yes. |
| R5 | Stop only processes you started. Do not edit the owner's Termux `~/.bashrc`. |
| R6 | Never put the owner's name or e-mail address into requests to outside services. |
| R7 | Patches must be **very, very clean and documented**. Section 6.3 defines the format, and every patch follows it. |

**Access:**
- **Termux sshd:** `ssh -p 8022 u0_a448@<phone address>`. `~/.ssh/known_hosts` on the PC holds the current host keys (updated 2026-12-13 after the Termux reset, checked against the key files on the phone). If ssh ever reports a changed key again, stop and ask the owner; do not accept it blindly.
- **adb:** `/mnt/c/Users/<user>/AppData/Local/Android/Sdk/platform-tools/adb.exe`.
- **Reference clones on the PC** (outside the repo, under `~/research/`):
  - `mesa-main`: upstream Mesa main, blobless clone.
  - `zenithblue-panvk`: github.com/zenithblue-oss/panvk-kbase-android.
  - `kwin`: invent.kde.org, master plus tag `v6.8.1`.
  - `plasma-workspace`: tag `v6.8.1`.
  - `dxvk` and `vkd3d-proton`.
- **kvmdroid** (the owner's app, the model for the new floating controls): `/mnt/c/Users/<user>/Documents/kvmdroid/avfvm`.

---

## 1. The goal

**The owner's vision, in short:**
- Fedora is installed in a Termux proot-distro container.
- Inside Fedora, our PanVK Vulkan driver (Mesa, kbase backend) is built with meson from very clean, documented patches and installed cleanly.
- KDE Plasma is installed in full and runs as a real Wayland desktop shown by **Pave**. Pave is the owner's Android app and Wayland compositor, and it owns the display, touch, mouse, keyboard, IME and clipboard.
- From inside Fedora, the `pave` command starts everything.
- The driver emulates BCn textures and transcodes textures the way PC drivers do.
- The driver aims at Vulkan 1.4 conformance, so that Steam, Proton and FEX-Emu can run Windows games: DX11 through DXVK, and DX12 through vkd3d-proton as far as the hardware allows.
- Pave's floating button and panel look and behave like kvmdroid's.

**End state: the acceptance checks.** Every item must be shown on the phone.

| ID | Check |
|---|---|
| E1 | `pave` in Termux (one command) opens a Fedora 45 shell, and `pave <args>` runs our glibc CLI inside it. Inside Fedora the command is also `pave`. (Owner, 2026-12-13: the command is `pave` on both sides, not `pave-fedora`.) |
| E2 | Inside Fedora, `pave start plasma` brings up the Pave app if it is not running, then starts a full KDE Plasma session that fills Pave's display. Touch, trackpad, keyboard, IME and clipboard all work through Pave. `pave stop` ends it cleanly. |
| E3 | The driver is our own patch series on pinned upstream Mesa, built with meson, packaged as an RPM (`pave-mesa-vulkan-panvk`). `dnf install` and `dnf remove` work cleanly. It does not touch Fedora's own Mesa packages. |
| E4 | `vulkaninfo --summary` shows the Mali GPU on PanVK with `apiVersion` 1.4.x, plus `textureCompressionBC`, `geometryShader`, `tessellationShader`, `fillModeNonSolid`, `multiViewport` and `shaderCullDistance` all true. |
| E5 | `vkcube --wsi wayland` and `vkcube` under Xwayland run at the display rate with no tearing or flicker. `eglgears_wayland`, `glmark2-wayland` and Firefox WebGL render on the GPU through Zink. |
| E6 | KWin composites on the GPU: `qdbus-qt6 org.kde.KWin /KWin org.kde.KWin.supportInformation` shows the OpenGL renderer as `zink Vulkan 1.4(Mali-… (PanVK))`, not llvmpipe. | (in the guest, set `DBUS_SESSION_BUS_ADDRESS` from KWin's `/proc/<pid>/environ` first)
| E7 | Dolphin, Konsole, Kate, System Settings, Firefox and an X11 app (xterm, or Steam's UI) work as on a real Plasma desktop. |
| E8 | BC1–BC7 textures decode exactly (CTS `dEQP-VK.texture.compressed.*bc*` passes). DXVK games show correct textures. |
| E9 | In a sampled Vulkan CTS run (1 test in 16 from the full `vk-default` list), at least 99.5 % of executed tests pass, with no device loss or crash. Remaining failures are listed in `docs/CTS.md`. |
| E10 | Windows games run through Wine/Proton ARM64EC with FEX: one DX11 title (DXVK) and one DX12 title (vkd3d-proton). A Steam client runs (see Phase 8 for which one). |
| E11 | `grep -r LD_PRELOAD`, `ls /dev/dri` and a search for shim libraries in the guest and the session environment find nothing of ours. No fake device nodes, shims or wrapper libraries remain. |
| E12 | Pave's floating controls match kvmdroid's `DisplayControls`: a 44 dp handle, a 3×2 tile panel, the same colours, motion, drag and back behaviour. There are no L/R mouse buttons. |

---

## 2. Assumptions and decisions

| # | Assumption or decision | Why |
|---|---|---|
| A1 | **"Pave as a program inside proot" means:** a glibc build of the existing `pave` CLI (`wayland/cli`) runs inside Fedora. It starts the Pave Android app (through Termux's `am`, which a non-isolated proot-distro container can run), waits for its control socket, and starts sessions. The compositor itself stays in the Android app, because only an Android app can own an Android display surface, touch input and the IME. | Only an app can draw to the Android screen. Everything else (sessions, settings, the TUI) works from Fedora. |
| A2 | **No DRM device.** `/dev/dri/card0` is not accessible and there is no render node. The stack therefore uses only mechanisms that do not need DRM: Vulkan `enumerate` (as Turnip does for KGSL), dma-heaps for shareable buffers, the EGL software device (`EGL_MESA_device_software`) running Zink, and KWin's software render device. | R1 forbids fake nodes, and every one of these is an upstream mechanism. |
| A3 | **A fresh driver series on upstream Mesa main**, pinned (first pin: `e925789d72`, 2026-12-12, 27.0.0-devel; re-pin when work starts). zenithblue's tree is a reference for kbase ioctl behaviour only. Nothing is copied wholesale: its `csf-v11` family is about 150 000 lines marked "Generated-by: LLM". | The owner asked to start fresh, with clean patches. |
| A4 | **Scope is CSF GPUs, arch v10–v14**, with the phone's v14 as the primary target. JM (v6–v9) is out of scope. The meson option still lets someone add it later. | The phone is CSF. Upstream PanVK supports v10–v14. |
| A5 | **The target is Fedora 45.** Packages as of 2026-12-13: kwin 6.8.1, plasma-workspace 6.8.1, Mesa 26.3.2, Xwayland 24.1.15, Wine 11.23, vulkan-loader 1.4.363, meson 1.12.1, rust 1.100.1, bindgen-cli 0.72.1, LLVM 23.1.1, box64 0.3.6. | The container already exists. Fedora carries current Plasma and Mesa. |
| A6 | **The driver lives at its own install path** (`/usr/lib64/pave-mesa/`) with its own ICD file (`/usr/share/vulkan/icd.d/pave_panvk.aarch64.json`). The driver package never touches Fedora's Mesa. **Revised 2026-12-18:** Fedora's `mesa*` packages are not unmodified any more. They supply EGL, Zink and the GL front ends, but Fedora's Wayland EGL drops Zink when there is no render node (patch 0037, 7.9c). Until upstream Mesa merges 0037, Pave installs Fedora's own `mesa` source package rebuilt in CI with that one patch and release `.pave1`, the same way as KWin (A10): `mesa/`, `.github/workflows/mesa-rpm.yml`, `scripts/ci/mesa-rebuild.sh`. All installed `mesa*` packages are replaced together (they require each other at the exact release) and `excludepkgs=mesa*` goes into the guest's `dnf.conf`; `pave-mesa-vulkan-panvk` does not match it and updates normally. 0037 is **not** in `pave-mesa-vulkan-panvk` (`-Dgallium-drivers= -Degl=disabled` builds no EGL). | The Vulkan driver stays a clean install and removal. The EGL fix is a small, temporary, documented patch to Fedora's package. |
| A7 | **"Vulkan 1.4 compliant" means** sampled CTS runs show it, and the series fixes the failures it finds. A formal Khronos submission is not a goal. | The owner said "test only if you need to". |
| A8 | **DX12 realism.** Sparse residency is not possible on kbase without a kernel that can bind ranges. vkd3d-proton therefore reports a lower feature level by default. Most DX12 games start with `VKD3D_FEATURE_LEVEL=12_0`, because vkd3d-proton honours that override. A later, optional patch (D-0026) adds sparse through kbase "fixed-address" memory. | Facts: Arm's own driver has no sparse on any Mali. vkd3d-proton gates TiledResourcesTier on `sparseResidencyAliased`. |
| A9 | **Games go through Wine/Proton ARM64EC with FEX running inside Wine as its emulator DLLs.** The FEX Linux-syscall layer is not used. Box64 (packaged in Fedora 45) is the fallback for the x86 Linux Steam client. | The phone's kernel has a **39-bit** user VA. Linux-mode FEX running x86-64 Proton currently fails on 39-bit hosts with "Failed to initialize Wine helper buffer". The ARM64EC route is what Android projects such as GameNative ship today. §3.6 and §17 have the sources. |
| A10 | **Plasma comes from Fedora packages unchanged, except KWin.** KWin is rebuilt from Fedora's own source RPM with one small patch: a dma-heap buffer allocator for its software render device. The patch is written to be sent upstream to KDE. | `/dev/udmabuf` exists on the phone, but the app uid gets "Permission denied". KWin's software render device needs some buffer allocator, and dma-heap is the one we may use. |

---

## 3. Facts this plan is built on

Checked on the phone and in the sources on 2026-12-12 and 2026-12-13. If something here turns out wrong, fix it here first.

### 3.1 The phone
- Model 2602EPTC0G, Android 16, MediaTek `mt6993`.
- GPU: Mali with the kbase driver, CSF, arch **v14** (Mali-G1-Ultra class). Phase 0 confirms the exact GPU id. Vendor Vulkan and EGL: `mali`.
- Kernel `6.12.38-android16-5` (GKI), 4 KiB pages, **39-bit user VA** (top of stack `0x7ff9fc7000`), seccomp filter mode 2, NoNewPrivs 0.
- CPU: 8 cores with SVE2, SME2, i8mm, bf16, LRCPC3, LSE atomics, BTI and PAC.
- Memory: 11.2 GB RAM, about 4.4 GB of it available, plus 12 GB swap. `/data` has 328 GB free.
- Device nodes, as the Termux app uid `u0_a448` (SELinux `untrusted_app_27`) sees them:

| Node | Mode | Usable | Notes |
|---|---|---|---|
| `/dev/mali0` | `crw-rw-rw-` 10,94 | **yes** | the kbase GPU device |
| `/dev/dma_heap/system` | `cr--r--r--` 248,0 | **yes** | `DMA_HEAP_IOCTL_ALLOC` works on an `O_RDONLY` fd |
| `/dev/dma_heap/system-uncached` | present | check in Phase 0 | write-combined CPU mappings |
| `/dev/dma_heap/mtk_*` | present | no | vendor and protected heaps |
| `/dev/udmabuf` | present | **no** | EACCES for the app uid |
| `/dev/dri/card0` | `crw-rw----` system | **no** | no render node exists at all |

### 3.2 Termux and proot-distro
- Termux was reset and now has 144 packages: `proot` 5.1.107.105 and `proot-distro` 5.11.0. proot-distro 5.11 is written in Python and stores OCI containers under `$PREFIX/var/lib/proot-distro/containers/<name>/{rootfs,manifest.json,sysdata}`.
- **What a non-isolated `proot-distro login` binds** (`session_bindings.py`, `session_command.py`):
  - `$PREFIX`, read-write, at its real path `/data/data/com.termux/files/usr`.
  - `/apex`, `/odm`, `/product`, `/system`, `/system_ext`, `/vendor`, the linkerconfig files, and the property contexts.
  - `/storage` and `/sdcard`.
  - `/dev`, `/proc` and `/sys` always.
- **Extra proot flags it adds:**
  - `--kill-on-exit` (`--no-kill-on-exit` turns it off).
  - `--link2symlink`.
  - `--sysvipc` (left out with `--minimal`).
  - `-L`.
  - `--kernel-release=…`.
- The guest PATH ends with `$PREFIX/bin:/system/bin`.
- Termux's `am` is `termux-am` 0.8.1, a shell script that runs `am.apk` through `/system/bin/app_process` (checked 2026-12-13; an earlier version of this plan said it used a socket).
- **From the guest, `am` only works like this** (C5, 2026-12-13):
  - `am start --user 0 …`: proot reports uid 0, so without it Android gets "current user" and throws `SecurityException`.
  - The environment must have `ANDROID_ART_ROOT`, `ANDROID_I18N_ROOT`, `ANDROID_TZDATA_ROOT`, `BOOTCLASSPATH` and `DEX2OATBOOTCLASSPATH` (proot-distro sets them in the guest). Without them `am` prints nothing and exits 0, or aborts.
  - Android starts the activity only when Termux or Pave is in front (background activity start rules).
- **Consequences:**
  - Pave's sockets in `$PREFIX/tmp` (`wayland-0`, `termux-wayland.ctl`) are visible inside the guest at the same paths.
  - `/dev/mali0` and `/dev/dma_heap/*` are visible.
  - The guest can run Termux's `am` to start the Pave app. Phase 0 check C5 confirms this.
- A Fedora 45 container (`fedora`, OCI image `fedora:45` aarch64, created 2026-11-02, 215 MB) exists. Nothing is installed in it yet.
- Installed Android apps: `com.termux`, `com.termux.x11`, `com.termux.pave`, `com.termux.styling`, `com.theonuverse.kvmdroid`.

### 3.3 Upstream Mesa (main `e925789d72`, 2026-12-12)

**The kernel abstraction, `src/panfrost/lib/kmod/`:**
- `pan_kmod.c` holds a `backends[]` table: `panfrost`, `panthor`, and, with virtio, `panfrost_virtio_gpu` and `panfrost_vpipe`.
- `pan_kmod_dev_create(fd)` calls each backend's `dev_create(fd)` in turn and keeps the first that succeeds. Each backend checks the fd itself; panthor does it with `pan_kmod_drm_drv_match(fd, "panthor")`.
- The environment variable `PAN_KMOD_RESTRICT_TO_BACKENDS` limits which backends are tried.
- `struct pan_kmod_ops` has:
  - `dev_create`, `dev_destroy` and `dev_query_user_va_range`.
  - `bo_alloc`, `bo_free`, `bo_import`, `bo_export`, `bo_mmap`, `bo_wait`, `bo_make_evictable` and `bo_make_unevictable`.
  - `flush_bo_map_syncs`.
  - `vm_create`, `vm_destroy`, `vm_bind` and `vm_query_state`.
  - `query_timestamp` and `bo_set_label`.
  - `perf_create`, `perf_enable`, `perf_disable`, `perf_dump` and `perf_destroy`.
- Device properties live in `struct pan_kmod_dev_props`: `gpu_id`, `gpu_variant`, `shader_present`, the tiler, memory, MMU, texture, L2 and AFBC feature words, thread limits, and the timestamp flags.
- `struct pan_kmod_dev` has `sync_ops`, a `struct util_sync_provider` (`src/util/u_sync_provider.h`): a syncobj-shaped interface. PanVK turns it into its Vulkan sync type with `vk_drm_syncobj_get_type_from_provider(device->kmod.dev->sync_ops)` (`panvk_physical_device.c:319`). The feature bits come from which provider ops exist: timeline support needs `timeline_wait` (`vk_drm_syncobj.c:663–698`).
- **Kernel-chosen GPU addresses already work:** `PAN_KMOD_VM_FLAG_AUTO_VA` (`pan_kmod.h:59`). PanVK handles it in `panvk_device_memory.c` and `panvk_priv_bo.c`, but only turns it on for arch < 10 (`panvk_vX_device.c:536`).

**Device enumeration:**
- PanVK registers only `try_create_for_drm` (`panvk_instance.c:258`).
- `vk_instance` calls `physical_devices.enumerate` first if it is set. If that returns `VK_ERROR_INCOMPATIBLE_DRIVER`, it falls back to DRM enumeration (`vk_instance.c:447–455`).
- Turnip uses this for `/dev/kgsl-3d0`: `tu_enumerate_devices` in `tu_knl.cc:365`, wired up in `tu_device.cc:2041`.

**The CSF queue code calls panthor ioctls directly.** In `src/panfrost/vulkan/csf/panvk_vX_gpu_queue.c` (1549 lines):

| Ioctl | Lines |
|---|---|
| `GROUP_SUBMIT` | 564, 1252 |
| `GROUP_CREATE` | 693 |
| `GROUP_DESTROY` | 711 |
| `TILER_HEAP_CREATE` | 772 |
| `TILER_HEAP_DESTROY` | 808 |
| `GROUP_GET_STATE` | 1536 |

**Window system integration (WSI):**
- `panvk_wsi_init` passes display fd `-1` and sets `supports_modifiers = true`. `panvk_can_present_on_device` uses `drmGetDevice2`.
- `EXT_physical_device_drm` is always advertised (`panvk_vX_physical_device.c:196`).
- Mesa's Wayland WSI sets `same_gpu = true` when the driver reports neither a DRM render node nor a primary node (`wsi_common_wayland.c:1721–1775`). It then shares dma-bufs directly.
- Mesa's WSI implicit sync uses `DMA_BUF_IOCTL_IMPORT_SYNC_FILE` and `DMA_BUF_IOCTL_EXPORT_SYNC_FILE`, with SYNC_FD semaphores (`wsi_common_drm.c`).
- Mesa's X11 WSI refuses non-software drivers when the X server has no DRI3 (`wsi_common_x11.c:677, 752`). `MESA_VK_WSI_DEBUG=sw` forces the software (MIT-SHM) present path (`wsi_common.c:90`).

**Zink:**
- With no DRM device, Zink takes the first Vulkan device that is not a CPU device.
- Its dma-buf support needs `KHR_external_memory_fd`, `EXT_external_memory_dma_buf` and `EXT_queue_family_foreign`.
- Zink does implicit sync on dma-bufs itself through `DMA_BUF_IOCTL_EXPORT_SYNC_FILE` and `DMA_BUF_IOCTL_IMPORT_SYNC_FILE` (`zink_screen.c:2597, 2647`). This needs SYNC_FD semaphore import and export in the driver.

**PanVK features today** (`panvk_vX_physical_device.c`):
- **Vulkan version:** 1.4 on v10+. Only v10 is marked conformant; every other arch prints the non-conformant warning (`panvk_physical_device.c:453`).
- **Behind options:**
  - Geometry shaders and transform feedback come from the shared `src/poly` library, behind the drirc option `panvk_enable_gs_xfb` (on by default on v10+ since patch 0062, 2026-12-20).
  - `vertexPipelineStoresAndAtomics` is on for v13+ only, behind the drirc option `pan_enable_vertex_pipeline_stores_atomics`.
- **Present:**
  - Sparse binding on v10+, through panthor `VM_BIND`.
  - Graphics pipeline libraries.
  - Mutable descriptors on v9+.
  - `robustBufferAccess2` on v11+ and `nullDescriptor` on v10+.
  - `KHR_maintenance5` and `KHR_maintenance6`, push descriptors, and descriptor buffers on v9+.
  - `logicOp`, `dualSrcBlend`, `sampleRateShading`, `independentBlend` and `depthClipEnable`.
  - Cooperative matrix on v11+.
- **Missing:**
  - `tessellationShader`, `fillModeNonSolid`, `multiViewport`, `depthBounds`, `shaderCullDistance` and `shaderFloat64`.
  - `textureCompressionBC` exists only where the hardware decodes BC natively.
- **Arches built:** 6, 7, 10, 11, 12, 13 and 14. `pan_model.c` lists the v14 Mali-G1-Ultra, and genxml already has v15.

**Compiler:**
- Upstream now has **Kraid**, a Rust compiler backend for v9+ (`src/panfrost/compiler/kraid`). It is used by default when `-Dpanfrost-rust=true`, which is the default. `PAN_USE_KRAID` picks stages.
- Kraid needs rustc ≥ 1.85 and bindgen ≥ 0.71.1, excluding bindgen 0.72.0, 0.73.0 and 0.73.1. Fedora 45's 0.72.1 is fine.
- It also needs the crates `bitflags`, `paste`, `rustc-hash` and `xml`.
- The CL helpers need `mesa-clc`: LLVM, Clang, libclc and SPIRV-LLVM-Translator.

**Shared emulation code:** `src/poly` provides geometry shader and tessellation emulation in NIR plus OpenCL C (`poly_nir_lower_gs/tess/vs`, `cl/geometry.cl`, `cl/tessellation.cl`). Asahi's Honeykrisp (`src/asahi/vulkan/hk_physical_device.c`) uses it for geometry shaders and to expose `tessellationShader`. This is the reference for adding tessellation to PanVK. Honeykrisp's `fillModeNonSolid` and `multiViewport` are hardware features on AGX, so for those it is a reference for the Vulkan state handling only.

### 3.4 KWin 6.8.1, the version Fedora 45 ships
- **The software render device** (`src/core/gpumanager.cpp`):
  - `GpuManager` opens `/dev/udmabuf` (line 80). If that works, it calls `RenderDevice::createSoftwareDevice(udmabuf dev_t)` (line 88).
  - That device is an EGL display built with `EGL_MESA_device_software` plus a `UDmabufAllocator`.
  - The device map is keyed by the udmabuf `dev_t` (line 136).
- **The nested Wayland backend:**
  - It is chosen automatically when `WAYLAND_DISPLAY` is set (`main_wayland.cpp:513`).
  - It picks `GpuManager::compatibleRenderDevice(dmabuf->mainDevice())` (`wayland_backend.cpp:449`), so the `main_device` the host compositor advertises decides which device KWin uses.
  - Swapchain buffers come from `device->allocator()` (`eglswapchain.cpp:184`).
  - At present time KWin calls `glFlush()` and attaches the dma-buf. It relies on **implicit sync**: there is no fence in the protocol unless the host offers `linux-drm-syncobj` (`wayland_egl_backend.cpp:118–138`).
- **`UDmabufAllocator`** (`src/core/udmabufallocator.cpp`):
  - LINEAR modifier only.
  - Width padded to 64 px (a workaround for llvmpipe).
  - Stride and size alignment.
  - CPU mapping with `DMA_BUF_IOCTL_SYNC` around each access.
- **KWin's own Vulkan device:** for a device without DRM it accepts only a CPU-type Vulkan device, i.e. lavapipe (`renderdevice.cpp`, `openVulkanDevice`). `KWIN_DISABLE_VULKAN=1` turns it off.
- **Session start:**
  - `startplasma-wayland` runs `kwin_wayland_wrapper --xwayland` and blocks until KWin exports `WAYLAND_DISPLAY` and `DISPLAY` (`plasma-session/startup.cpp:143–145`).
  - The wrapper restarts KWin up to 10 times after a crash.
  - A systemd-based start is used only when a systemd user manager answers on D-Bus (`startplasma.cpp:608–640`). proot has no systemd, so Plasma uses the classic `plasma_session` path.

### 3.5 What DXVK and vkd3d-proton need, against PanVK upstream

**DXVK master: hard-required features that PanVK lacks today**

| Feature | PanVK upstream | How this plan provides it |
|---|---|---|
| `textureCompressionBC` | native only | D-0015/D-0016: exact emulation |
| `fillModeNonSolid` | no | D-0019 |
| `multiViewport` | no | D-0021 |
| `shaderCullDistance` | no | D-0020 |
| `geometryShader` | on by default on v10+ (drirc `panvk_enable_gs_xfb`) | D-0018 done 2026-12-20 |
| `depthBounds` | no | optional in DXVK; D-0023 |
| `tessellationShader` | no | optional, but needed for FL 11_0: D-0022 |

Every other hard requirement is already exposed upstream, at least on v10+:
- Core features: `depthBiasClamp`, `depthClamp`, `dualSrcBlend`, `fragmentStoresAndAtomics`, `fullDrawIndexUint32`, `imageCubeArray`, `independentBlend`, `multiDrawIndirect`, `occlusionQueryPrecise`, `robustBufferAccess`, `sampleRateShading`, `samplerAnisotropy`, `shaderClipDistance`, `shaderImageGatherExtended`, `shaderInt16` and `shaderInt64`.
- Vulkan 1.1–1.3 features: `bufferDeviceAddress`, descriptor indexing, `scalarBlockLayout`, `timelineSemaphore`, `vulkanMemoryModel`, `inlineUniformBlock`, `dynamicRendering`, `synchronization2` and `maintenance4`.
- Extensions: `robustness2` with `nullDescriptor`, `maintenance5` and `maintenance6`.

Each is checked in Phase 6.

**vkd3d-proton, hard requirements:**
- `samplerMirrorClampToEdge`.
- `robustness2` (`robustBufferAccess2`, `robustImageAccess2`, `nullDescriptor`).
- `shaderDrawParameters`.
- Push descriptors.
- `maintenance5` and `maintenance6`.

**Its feature levels:**
- FL 11_1 needs `logicOp`, `vertexPipelineStoresAndAtomics`, and at least 64 storage buffers and images per stage.
- FL 12_0 also needs ResourceBindingTier 2 or higher and `TypedUAVLoadAdditionalFormats`.
- `VKD3D_FEATURE_LEVEL=12_0` forces the level (`libs/vkd3d/device.c`, around line 10133).

**Arm's driver on v14** (r54, gpuinfo report 52849, Mali-G1-Ultra MC12):
- Has geometry shaders, tessellation, `logicOp` and `multiViewport`.
- Lacks `fillModeNonSolid`, `depthBounds`, BC, cull distance, float64 and sparse.

So the hardware can likely do viewport arrays. genxml agrees: v10–v14 have a `Scissor array enable` primitive flag (D-0021). The rest we emulate.

### 3.6 Games: FEX, Proton and Steam (December 2026)
- **FEX FAQ:** Android "is not a target". Android's seccomp disables some syscalls, and SysV IPC is missing (proot emulates it with `--sysvipc`).
- **FEX 2611.1, Linux mode:** "Kernels with 39-bit VA (Meta Quest 3, many Android phones) currently stop at 'Failed to initialize Wine helper buffer'; 48-bit VA kernels (Steam Frame) work". The cause given is that Valve's Wine and EAC expect addresses above `0x7000_0000_0000`. Fixes are "being worked on elsewhere" (source: StonkGuy/eac-arm64-emulation-poc).
- **Proton 11 Beta** added "FEX-2604 for ARM64EC builds". Valve ships ARM64 Proton for the Steam Frame.
- **GameNative** ships ARM64EC Proton for Android: `proton-11.0-3-arm64ec.wcp`, 2026-12-08, based on Valve's `proton_11.0` Wine. Its notes list a "FEX unixlib loader", a "`WINEVMEMMAXSIZE` virtual-address cap for FEX environments", and FEX integration "via bylaws' arm64ec patches". So the ARM64EC + FEX route **does run on Android kernels**, including 39-bit ones.
- **Hangover 11.0** (January 2026) pairs Wine with FEX or Box64.
- **Fedora:**
  - The Changes/FEX page says FEX is packaged (`fex-emu`, `fex-emu-rootfs-fedora`) for 4 KiB-page kernels. Phase 8 checks it with `dnf search fex` in the guest.
  - Fedora's Wine aarch64 builds were disabled in rawhide (RH bug 2339001).
  - The COPR `lacamar/wine-arm64ec` builds Wine ARM64EC with FEX for F42–F44 and rawhide.
  - Box64 0.3.6 is in Fedora 45.
- **Native arm64 Steam client:** Canonical's arm64 Steam snap bundles the x86 Steam client with FEX. Valve's own arm64 Linux client is not public yet.

---

## 4. Architecture

### 4.1 The picture

```
Android
├─ Pave app (com.termux.pave)                 owns the screen, touch, mouse, keyboard, IME, clipboard
│    Rust core (wayland/core): Wayland compositor, linux-dmabuf v4, xdg-shell, layer-shell ...
│    composites with Android's Vulkan (Arm driver), presents to SurfaceFlinger
│    sockets: $PREFIX/tmp/wayland-0, $PREFIX/tmp/termux-wayland.ctl
│
└─ Termux (com.termux, uid u0_a448)
     └─ proot-distro login fedora   ($PREFIX, /system, /apex, /dev, /proc, /sys are bound in)
          └─ Fedora 45 (glibc)
               pave (glibc CLI)  → starts the Pave app (Termux am), waits for the ctl socket, starts the session
               startplasma-wayland
                 └─ kwin_wayland_wrapper --xwayland
                      └─ kwin_wayland (nested Wayland backend, client of Pave)
                           EGL: EGL_MESA_device_software → Zink → our PanVK
                           buffers: DmaHeapAllocator (/dev/dma_heap/system, LINEAR)
                           Xwayland (rootless, no glamor) for X11 apps
                      plasmashell, kded6, ksmserver, xdg-desktop-portal-kde, apps …
               apps: Qt/GTK (EGL Wayland → Zink/kopper → PanVK WSI), Vulkan apps (PanVK WSI),
                     Wine/Proton ARM64EC + FEX + DXVK/vkd3d-proton → PanVK
               our driver: libvulkan_panfrost.so (PanVK, kbase backend) → /dev/mali0, /dev/dma_heap/system
```

### 4.2 How a frame moves, and how it stays in sync

1. **A Plasma app draws.**
   - A GL app renders through Zink into a buffer that PanVK allocated. If the buffer is shared, the memory comes from `/dev/dma_heap/system`, imported into kbase as UMM memory.
   - It presents through Mesa's Wayland WSI (Vulkan, or Zink's kopper) to **KWin**, using `zwp_linux_dmabuf_v1`.
   - Mesa's WSI attaches the render fence to the dma-buf (`DMA_BUF_IOCTL_IMPORT_SYNC_FILE`). The fence is a SYNC_FD that our kbase sync provider exported.
2. **KWin composites.**
   - It imports the client's dma-buf through EGL (Zink → PanVK UMM import). Zink waits on the dma-buf's implicit fence (`EXPORT_SYNC_FILE`, then a semaphore).
   - It renders into its own swapchain buffer, which the new `DmaHeapAllocator` allocated as LINEAR XRGB8888.
   - It calls `glFlush()`. Zink attaches its render fence to that dma-buf.
3. **KWin presents to Pave**: `wl_surface.attach` + `commit` of the dma-buf `wl_buffer`. Pave advertised that buffer's format and modifier.
4. **Pave latches the buffer only when it is ready.**
   - It calls `DMA_BUF_IOCTL_EXPORT_SYNC_FILE` (read) on the dma-buf, then polls the sync_file in its event loop. Only once it signals is the surface state applied. KWin, wlroots and Mutter do the same: they never stall the GPU waiting for a client.
   - It then imports the dma-buf into the Arm Vulkan driver, composites, and presents to SurfaceFlinger.
5. **Pave releases the buffer** (`wl_buffer.release`) only after its own GPU read has finished. KWin reuses the buffer after the release.

**Requirements this puts on the driver:**
- `VK_KHR_external_memory_fd` and `VK_EXT_external_memory_dma_buf`, with export and import.
- `VK_EXT_image_drm_format_modifier` with at least LINEAR.
- `VK_EXT_queue_family_foreign`.
- `VK_KHR_external_semaphore_fd` and `VK_KHR_external_fence_fd` with **SYNC_FD**, import and export.
- On kbase, SYNC_FD export means a KCPU `FENCE_SIGNAL`, and import means a KCPU `FENCE_WAIT`.

### 4.3 How devices are found, with no DRM anywhere

| Component | Mechanism (all upstream) |
|---|---|
| **PanVK** | `vk_instance.physical_devices.enumerate` opens `/dev/mali0`, the way Turnip opens `/dev/kgsl-3d0`. It does not advertise `VK_EXT_physical_device_drm`. |
| **Mesa Wayland WSI** | With no DRM info, `same_gpu = true`, so it shares dma-bufs with the modifiers from the compositor's feedback. |
| **Zink** | Takes the first Vulkan device that is not a CPU device. With `VK_DRIVER_FILES` limited to our ICD, PanVK is the only device. |
| **EGL for KWin** | `EGL_MESA_device_software` with `MESA_LOADER_DRIVER_OVERRIDE=zink`, so the software device runs Zink. |
| **EGL for apps** | Wayland platform, swrast path with kopper. `MESA_LOADER_DRIVER_OVERRIDE=zink`, plus `GALLIUM_DRIVER=zink` if Phase 4 shows it is needed. |
| **KWin** | Software render device keyed by the dma-heap `dev_t`. Pave advertises that same `dev_t` as the linux-dmabuf `main_device`, so `compatibleRenderDevice(main_device)` finds it. |
| **Xwayland** | Started by KWin with no glamor (there is no GBM). X11 apps use SHM. X11 Vulkan apps use Mesa's X11 WSI software-present path (D-0030). |

**New code needed for all of this:**
- The PanVK kbase backend (like Turnip's KGSL backend).
- One KWin allocator (like its own `UDmabufAllocator`).
- Pave changes.
- One Mesa WSI patch for X11 without DRI3.

There are no shims.

### 4.4 Repository layout after this plan

```
driver/                      NEW: the Mesa patch series and how to build it
  README.md                  what every patch does (table), how to build, how to rebase
  mesa.lock                  upstream URL, commit, date, and the reason for the pin
  patches/NNNN-*.patch       git format-patch output, one logical change per patch
  rpm/pave-mesa-vulkan-panvk.spec
kwin/                        NEW: the KWin patch for Fedora's kwin
  0001-core-add-a-dma-heap-allocator-for-the-software-render-device.patch
  README.md                  how to rebuild Fedora's kwin SRPM with it, upstream MR link
scripts/driver/              NEW: fetch.sh apply.sh export.sh build.sh rpm.sh test.sh
scripts/guest/               NEW: fedora-setup.sh (prints the dnf lists), pave (Termux launcher)
wayland/core                 Pave compositor (changes: §7.1–7.4)
wayland/app                  Pave app (changes: §7.5–7.7)
wayland/cli                  pave CLI (changes: §7.8–7.10), now also built for glibc aarch64
tools/cts                    CTS build and runners (adds the Fedora/glibc runner)
patches/mesa                 OLD series for the Termux (bionic) package; retired in Phase 9
```

---

## 5. Phase 0: prepare the phone and Fedora

Phase 0 changes nothing on the phone except the package installs (which need the owner's yes, R4), the launcher script and the guest user.

### P0.1 Confirm the facts (checks C1–C8)

Run from the PC over SSH, then inside the guest. Record every result in `docs/STATUS.md`.

| ID | Check | Command | Expect |
|---|---|---|---|
| C1 | GPU id and the kbase CSF uAPI version | Inside the guest, once D-0010 is in: `PANVK_DEBUG=startup vulkaninfo --summary`. Before that, run a 30-line throwaway C program in the guest that does `KBASE_IOCTL_VERSION_CHECK_CSF` and prints the GPU id. Do not commit it. | CSF 1.x, arch 14 |
| C2 | dma-heap allocation works from the guest | A throwaway C program: open `/dev/dma_heap/system` `O_RDONLY`, `DMA_HEAP_IOCTL_ALLOC` 1 MiB, mmap, write, read back. Repeat with `system-uncached`. | both work. Record whether `system-uncached` exists. |
| C3 | Implicit fences on a system-heap dma-buf | Same program: `DMA_BUF_IOCTL_EXPORT_SYNC_FILE`, then `IMPORT_SYNC_FILE` with a sync_file. | both ioctls succeed (GKI 6.12 has them) |
| C4 | Pave sockets are visible in the guest | `ls -l /data/data/com.termux/files/usr/tmp/` while Pave runs | `wayland-0`, `termux-wayland.ctl` |
| C5 | Termux `am` works from the guest | `am start --user 0 -n com.termux.pave/.MainActivity` with the environment of §3.2, Termux in front | Pave comes to the front |
| C6 | A Wayland client in the guest reaches Pave | `WAYLAND_DISPLAY=/data/data/com.termux/files/usr/tmp/wayland-0 wayland-info` | the global list is printed, with `zwp_linux_dmabuf_v1` version 4 |
| C7 | Unix socket path limits | Create a socket under `$XDG_RUNTIME_DIR` as chosen in P0.3. | it binds, and the host path is shorter than 108 bytes |
| C8 | CPU placement of guest processes while Pave is in front | `cat /proc/<kwin pid>/cgroup` and `/proc/<pid>/cpuset`, and `taskset -p <pid>` | record it. It matters for Phase 7. |

### P0.2 The Termux-side launcher, `pave`

**What:** one command in Termux that enters Fedora the same way every time.

**Where:** `scripts/guest/pave`. The installer copies it to `$PREFIX/bin/pave`.

**How:**
```sh
#!/data/data/com.termux/files/usr/bin/sh
# Enter the Fedora guest with the options Pave needs.
# No arguments: a login shell. With arguments: run `pave <args>` inside the guest.
set -e
user="${PAVE_GUEST_USER:-$(cat "$HOME/.config/pave/guest-user" 2>/dev/null || echo pave)}"
if [ $# -eq 0 ]; then
    exec proot-distro login fedora --user "$user" --shared-tmp --no-kill-on-exit
fi
exec proot-distro login fedora --user "$user" --shared-tmp --no-kill-on-exit -- pave "$@"
```

**Notes:**
- Root tasks (dnf) do not go through this script. They use `proot-distro login fedora --shared-tmp -- <command>` directly; root is proot-distro's default user.
- **`--shared-tmp` is required** (checked 2026-12-13: without it the guest has its own `/tmp`, whatever `--help` says): the guest's `/tmp` becomes Termux's `$PREFIX/tmp`. Pave's `wayland-0` is then also `/tmp/wayland-0`, and the guest runtime directory sits on a short host path, which keeps Unix socket paths under 108 bytes.
- **`--no-kill-on-exit`:** keeps a desktop started with `pave start` alive, but the login **does not return** until every process in it has exited (checked 2026-12-13). §7.8 must decide how `pave start` gives the shell back (`--detach` sends the output to `/dev/null`).
- Do **not** use `--isolated`: it drops the `$PREFIX`, `/system` and `/apex` binds that C4 and C5 need.
- Do **not** use `--minimal` either, for the same reason.

**Done when:** `pave` opens a shell, and `pave status` prints Pave's status from inside Fedora.

### P0.3 The guest user and the runtime directory

- **User:** `useradd -m -G wheel pave` (or a name the owner picks). Allow sudo without a password for that user. proot already fakes root, so this is only convenience.
  - The sudo rule names the user (`pave ALL=(ALL) NOPASSWD: ALL`): `proot-distro login --user` adds no supplementary groups, so a `%wheel` rule never matches.
  - `chmod u+r /usr/bin/sudo`: proot cannot execute Fedora's execute-only binary. A `sudo` update undoes it.
- **Runtime directory:** `XDG_RUNTIME_DIR=/tmp/pave-runtime-$(id -u)`, mode 0700, created by the `pave` CLI.
  - It holds KWin's socket (`wayland-k`), D-Bus, PipeWire and the portals.
  - **The guest never reuses Pave's own runtime directory for its own sockets.** It talks to Pave only through `WAYLAND_DISPLAY=/tmp/wayland-0`, an absolute path that libwayland accepts.
- **Time zone:** set `TZ` (or `/etc/localtime`) from Android's `persist.sys.timezone`. The `pave` CLI reads it with `getprop` through Termux, once at session start. If it cannot, it uses UTC and warns.
- **Locale:** `glibc-langpack-en` plus the owner's language pack. Set `LANG` in `/etc/locale.conf`.

### P0.4 Packages (ask the owner first: R4)

Install in this order. Send the owner the exact `dnf install` lines below in one message and wait for a yes.

**1. Base and tools**
```
dnf install -y sudo passwd procps-ng psmisc which file findutils diffutils patch git curl tar xz zstd \
  glibc-langpack-en vulkan-tools vulkan-loader mesa-demos wayland-utils strace gdb htop
```

**2. Driver build** (for the on-phone build; the CI builds RPMs too, see D-BUILD)
```
dnf install -y gcc gcc-c++ clang lld meson ninja-build pkgconf-pkg-config cmake bison flex \
  python3-mako python3-pyyaml python3-ply python3-packaging \
  llvm-devel clang-devel libclc spirv-llvm-translator-devel spirv-tools spirv-tools-devel \
  spirv-headers-devel glslang \
  rust cargo bindgen-cli rust-bitflags-devel rust-paste-devel rust-rustc-hash-devel rust-xml-devel rust-xml-rs-devel \
  libdrm-devel wayland-devel wayland-protocols-devel libxcb-devel libX11-devel libxshmfence-devel \
  libXrandr-devel libXext-devel libXfixes-devel libzstd-devel zlib-ng-compat-devel expat-devel \
  vulkan-headers vulkan-loader-devel rpm-build rpmdevtools ccache
```
- Check that the `xml` crate version meets Mesa's `subprojects/xml*.wrap`. Fedora ships both `rust-xml-devel` 1.4.0 and `rust-xml-rs-devel` 0.8.29.
- If neither matches, let meson download the wrap. The build then needs network once; record the wrap hash.

**3. Desktop** (explicit packages, not a group: `@kde-desktop-environment` requires `networkmanager-submodules` and pulls in LibreOffice, printing and x86 emulation)
```
dnf install -y plasma-workspace plasma-desktop kwin kscreen powerdevil plasma-breeze breeze-gtk \
  xorg-x11-server-Xwayland konsole dolphin kate firefox pipewire wireplumber pipewire-pulseaudio \
  xdg-desktop-portal-kde --exclude='plasma-discover*,PackageKit,NetworkManager,plasma-nm*,sddm*'
```
- Leave out what can never work in proot:
  - NetworkManager and `plasma-nm`: Android owns the network.
  - sddm and plasma-login-manager: Pave is the display.
  - The PackageKit daemon and Discover. The `PackageKit-Qt6` library has to stay: `plasma-workspace`, `plasma-desktop` and `dolphin` require it.
- Keep `kscreen` and `powerdevil`. They start, find little to manage and stay quiet, as on real hardware without those devices. Check the logs for crash loops.
- Sizes on 2026-12-13 (nothing installed yet): group 1 is 363 packages, 234 MiB download, 1 GiB installed. Groups 1+2: 531, 590 MiB, 3 GiB. All three: 1111, about 1 GiB, 5 GiB.

**4. Games** (Phase 8, later): box64, and Wine ARM64EC from the `lacamar/wine-arm64ec` COPR or a rebuild of it for Fedora 45. Phase 8 has the details.

Fedora 45 had moved on when they were installed (2026-12-13): KWin and plasma-workspace 6.8.4, guest Mesa 26.2.8. §3.4 and §8 were written against KWin 6.8.1: re-check the line references and patch against the installed version.

**Done when:** every package is installed, `vulkaninfo` runs (it shows only llvmpipe until our driver is in), and `wayland-info` reaches Pave (C6).

### P0.5 Baselines (record them in `docs/STATUS.md`)

- **proot syscall cost:**
  - `time sh -c 'for i in $(seq 1000); do stat / >/dev/null; done'` inside the guest, against the same loop in Termux.
  - `time ls -R /usr/share/icons >/dev/null`.
- **Memory:** `free -m` in the guest, then again with Plasma running.
- **Plasma start time:** from `pave start plasma` until the panel is drawn. Measured later, in Phase 4.

### P0.6 The development loop: build, deploy, test

Set this up before Phase 1. Every later step relies on it.

**Decision: the driver is built natively on the phone, inside Fedora.**
- Cross-compiling for glibc aarch64 on the PC would need a Fedora sysroot, native host builds of `mesa_clc`, `vtn_bindgen2` and `panfrost_compile`, and a Rust cross target with bindgen for Kraid. That is more moving parts than it saves.
- The first full build is slow (expect 1–3 hours at `-j3`; the phone has about 4.4 GB free RAM plus swap). Later builds recompile only what changed.
- Release RPMs come from CI (D-BUILD), not from this loop.

**1. Two trees.**
- The **PC** holds the source of truth: `build/mesa`, made by `scripts/driver/fetch.sh`. Edit and commit there.
- The **guest** has `~/src/mesa`, cloned once at the `mesa.lock` commit (`git clone --filter=blob:none https://gitlab.freedesktop.org/mesa/mesa.git`, then `git checkout <lock>`).

**2. `scripts/phone/guest.sh`** runs one command in the guest from the PC. The command travels base64-encoded, so no quoting can break it:
```sh
#!/bin/sh
# Run one shell command inside the Fedora guest on the phone, as the guest user.
# The SSH password comes from PW_SSH, set for this one command only (R3);
# askpass.sh next to this script only prints "$PW_SSH". Neither file holds a secret.
set -e
here=$(cd "$(dirname "$0")" && pwd)
b64=$(printf '%s' "$*" | base64 -w0)
exec env SSH_ASKPASS="$here/askpass.sh" SSH_ASKPASS_REQUIRE=force \
  ssh -o ConnectTimeout=10 -o ServerAliveInterval=15 -p 8022 u0_a448@<phone address> \
  "proot-distro login fedora --user pave --shared-tmp --no-kill-on-exit -- bash -lc \"\$(echo $b64 | base64 -d)\""
```
- `scripts/phone/askpass.sh` is `#!/bin/sh` plus `printf '%s\n' "$PW_SSH"`.
- Usage: `PW_SSH=<from the owner> scripts/phone/guest.sh 'vulkaninfo --summary'`.
- Check once that stdin reaches the guest command: `echo hi | scripts/phone/guest.sh cat` prints `hi`. The sync step depends on it.

**3. `scripts/driver/phone-sync.sh`** copies the PC tree's state to the guest as one binary diff against the lock commit, applied to a clean checkout:
```sh
#!/bin/sh
set -e
lock=$(cat driver/mesa.lock)
d=$(mktemp)
git -C build/mesa add -A
git -C build/mesa diff --cached --binary "$lock" > "$d"
if [ ! -s "$d" ]; then echo "no changes against $lock"; rm -f "$d"; exit 0; fi
scripts/phone/guest.sh "cd ~/src/mesa && git reset -q --hard $lock && git clean -fdq && git apply --index" < "$d"
rm -f "$d"
```

**4. The dev build in the guest** (`~/build/mesa-dev`):
- The meson options from §6.4, except `--buildtype=debugoptimized -Db_ndebug=false --prefix=$HOME/.local/pave-dev`, with `CC='ccache gcc' CXX='ccache g++'`.
- `-Dpanfrost-kmds=…` exists only after D-0001. Before that, leave it out.
- Build only the driver: `ninja -C ~/build/mesa-dev -j3 src/panfrost/vulkan/libvulkan_panfrost.so`.
- Run the first build in the background (see 6). Record the full and the incremental build time in `docs/STATUS.md`.

**5. The dev ICD.** `~/.local/share/pave-dev/icd.json`:
```json
{ "file_format_version": "1.0.1",
  "ICD": { "library_path": "/home/pave/build/mesa-dev/src/panfrost/vulkan/libvulkan_panfrost.so",
           "api_version": "<the api_version Mesa writes into its own panfrost_icd json>" } }
```
- Every test runs with `VK_DRIVER_FILES=$HOME/.local/share/pave-dev/icd.json`.
- Dev builds are never installed system-wide. Only the RPM is (Phase 2).

**6. Rules for every test run on the phone:**
- **Timeouts:** wrap every GPU test in `timeout -s KILL <s>` (60 s for one test). A hung queue blocks the process; kbase cleans up the context when the process dies.
- **Long jobs** (builds, CTS): `guest.sh -d '<cmd> > ~/logs/<name>.log 2>&1'` (a detached proot-distro session; `nohup … &` keeps the ssh call open until the job ends), then poll with `tail -n 20` every few minutes. Never keep one ssh call open for an hour.
- **Wake lock:** run `termux-wake-lock` in Termux before long jobs, so Android does not freeze Termux when the screen goes off. Release it with `termux-wake-unlock` afterwards.
- **Window-system tests** (vkcube on Pave, Plasma): Pave only draws while it is in front, with the screen on.
  - `adb shell input keyevent KEYCODE_WAKEUP`, then bring Pave to the front (`pave front`, or C5's `am start`).
  - If the phone shows a lock screen, ask the owner to unlock it. Do not change screen-timeout or other settings without asking.
- **Looking at results:** `adb exec-out screencap -p > <scratch>/shot.png` on the PC, then open the PNG with the Read tool. For motion: `adb shell screenrecord --time-limit 5 /data/local/tmp/r.mp4` and `adb pull`.
- **Cleanup:** stop only what you started, by PID (R5).

**7. A known-good comparison.**
- The repo's previous driver (zenithblue base plus `patches/mesa`) works on this phone in Termux (bionic).
- When a kbase ioctl misbehaves:
  1. Build that driver with `scripts/build-package.sh`.
  2. Install it and `strace` in Termux. Ask first (R4).
  3. Compare `strace -f -e trace=ioctl,mmap -X raw` of the same small test under both drivers.
- This is the fastest way to find a wrong struct, flag, size or order.

**Done when:** `guest.sh` runs a command; a sync plus an incremental build works; `VK_DRIVER_FILES=<dev icd> vulkaninfo --summary` loads the dev library. The upstream library finds no device yet, which is expected before D-0010.

### P0.7 The Vulkan CTS for the guest

Phase 1's Done-when tests already use the CTS, so build it now.
- **Where:** natively in the guest. Alternatively build it in the CI container (`fedora:45` on arm64, as in D-BUILD) and download the artifact; ask the owner which one.
- **Source:** the newest `vulkan-cts-1.4.x.y` tag of `https://github.com/KhronosGroup/VK-GL-CTS`.
- **Commands:**
```
git clone --depth 1 -b vulkan-cts-1.4.<x>.<y> https://github.com/KhronosGroup/VK-GL-CTS.git ~/src/cts
cd ~/src/cts && python3 external/fetch_sources.py
cmake -S ~/src/cts -B ~/build/cts -G Ninja -DCMAKE_BUILD_TYPE=Release -DSELECTED_BUILD_TARGETS=deqp-vk
nohup ninja -C ~/build/cts -j3 deqp-vk > ~/logs/cts-build.log 2>&1 &
```
- Use the Linux default target, so `dEQP-VK.wsi.wayland.*` and `wsi.xcb.*` are built (`wayland-devel` and `libxcb-devel` are in P0.4). Check `targets/` in the CTS tree if CMake picks another one.
- Expect several hours. Record the time.
- **Runner:** give `tools/cts/run.sh` a `--guest` mode. It keeps the same sampler and adds the glibc binary, `VK_DRIVER_FILES`, `--deqp-log-images=disable` and a per-test `timeout`.
- **Done when:** `deqp-vk --deqp-case=dEQP-VK.api.info.instance.extensions` passes (that case does not exist in 1.4.7.2; used instead on 2026-12-13: `api.device_init.create_instance_unsupported_extensions.basic`, `api.info.vulkan1p2.feature_extensions_consistency`, `api.smoke.*`) against Fedora's lavapipe (`VK_DRIVER_FILES=/usr/share/vulkan/icd.d/lvp_icd.aarch64.json`). That proves the CTS binary works before our driver exists.

---

## 6. Phase 1: the driver (PanVK on kbase), a fresh and clean patch series

### 6.1 Principles for the series

1. **Upstream structure, Turnip as the model.**
   - Turnip has one `struct tu_knl` vtable with back-ends for msm, kgsl, virtio and wsl, chosen with the meson option `freedreno-kmds`. Panfrost already has the same shape in `pan_kmod`. We add **kbase as one more `pan_kmod` back-end** and add a `panfrost-kmds` meson option that mirrors `freedreno-kmds`.
   - **Device discovery:** Turnip's `tu_enumerate_devices` opens `/dev/kgsl-3d0`. We add `panvk_enumerate_devices`, which opens `/dev/mali0`.
   - **Shareable memory:** Turnip's KGSL back-end allocates it from `/dev/dma_heap/system` and imports it into the GPU (`IOCTL_KGSL_GPUOBJ_IMPORT`). We do the same with `KBASE_IOCTL_MEM_IMPORT`, type UMM.
   - **Sync:** Turnip KGSL has its own `vk_kgsl_sync_type`. PanVK already uses the generic `util_sync_provider`, so we write **a kbase sync provider** instead of a new `vk_sync` type. This is less code and the cleaner fit.
2. **The panthor build must not change** unless a patch says so. Every refactoring patch states "no functional change on panthor" and is checked by building with `-Dpanfrost-kmds=panfrost,panthor`. We have no panthor hardware, so refactors must be mechanical and easy to review.
3. **Each patch builds and runs on its own** (bisectable). A feature is exposed only in the patch that completes it.
4. **No environment-variable knobs in production paths.** The exceptions are the upstream-style debug flags (`PANVK_DEBUG=…`, `PAN_KMOD_RESTRICT_TO_BACKENDS`) and drirc options. zenithblue's `PANVK_KBASE_*` variables are not carried over.
5. **Mesa code style:** `src/panfrost/.clang-format`, 3-space indent, `snake_case`, a `SPDX-License-Identifier: MIT` header on new files, and a copyright line with the owner's name (theonuverse), in the style of the existing panfrost files. The vendored kbase uAPI headers keep `GPL-2.0 WITH Linux-syscall-note` and their Arm copyright, unchanged.
6. **zenithblue is a reference, not a source.**
   - When a step says "reference: zenithblue `kbase_kmod.c:1130–1330`", read it to learn the ioctl order and the pitfalls, then write our own code.
   - Credit it in the commit message: `Reference: zenithblue-oss/panvk-kbase-android kbase_kmod.c (MIT)`.
   - Its patches carry Mesa's MIT licence. Its `csf-v11` family is marked "Generated-by: LLM". Never paste that in bulk.

### 6.2 The workflow (scripts in `scripts/driver/`)

| Script | What it does |
|---|---|
| `fetch.sh` | Clones `https://gitlab.freedesktop.org/mesa/mesa.git` with `--filter=blob:none` into `build/mesa`, checks out `mesa.lock`'s commit, and creates the branch `pave/<lock-date>`. |
| `apply.sh` | `git am --3way driver/patches/*.patch` onto that branch. It stops at the first failure and prints which patch failed and why. |
| `export.sh` | `git format-patch --no-signature --zero-commit -o driver/patches <base>..HEAD`, then regenerates the patch table in `driver/README.md` from the commit subjects. |
| `rpm.sh` | `rpmbuild -bb driver/rpm/pave-mesa-vulkan-panvk.spec`, with the tarball made by `git archive` of the patched tree's index (`MESA=` picks the tree). |
| `test.sh` | Smoke tests: `vulkaninfo --summary`, `dEQP-VK.api.smoke.*`, `vkcube --wsi wayland --c 300` (needs Pave), the `tools/cts` sample, `glmark2-wayland` through Zink. |

**Rebasing:**
1. `fetch.sh` with the new commit, then `apply.sh`, fix conflicts in the commits, `export.sh`.
2. Bump `mesa.lock` with a one-line reason.
3. Rebase once a month at most, unless upstream fixes something we need.

### 6.3 The format of every patch (R7)

Commit message template. `export.sh` refuses a patch whose message lacks these headers.
```
panfrost/kmod: add the kbase device back-end

What: <one paragraph: the change>
Why: <one paragraph: the problem and why this is the right layer>
How: <bullets: the design, the ioctl sequence, the edge cases>
Reference: <files/lines in Turnip, Honeykrisp, RADV, zenithblue, Linux panthor/kbase>
Tested: <device, test names and results, e.g. "Mali-G1-Ultra (kbase CSF 1.x): dEQP-VK.api.smoke.* 7/7 pass">
No functional change on: <panthor|panfrost|n/a>
Signed-off-by: theonuverse <…>
```
In the code:
- Every new function gets a short comment saying *why*. The *what* is left to the code.
- Every ioctl call site names the kernel behaviour it relies on. Example: "SAME_VA: the mmap() below assigns the GPU VA; CPU VA == GPU VA".

### 6.4 Meson: the configure command

Used both for the RPM build and for `build.sh`:
```
meson setup build/mesa-build build/mesa \
  --prefix=/usr --libdir=lib64/pave-mesa --datadir=share/pave-mesa --sysconfdir=/etc \
  --buildtype=release -Db_ndebug=true -Db_lto=false \
  -Dplatforms=wayland,x11 \
  -Dvulkan-drivers=panfrost \
  -Dpanfrost-kmds=panthor,kbase \
  -Dgallium-drivers= -Dopengl=false -Degl=disabled -Dgles1=disabled -Dgles2=disabled \
  -Dglx=disabled -Dgbm=disabled -Dllvm=enabled -Dshared-llvm=enabled \
  -Dmesa-clc=enabled -Dinstall-mesa-clc=false -Dprecomp-compiler=enabled -Dinstall-precomp-compiler=false \
  -Dpanfrost-rust=true \
  -Dvulkan-layers= -Dtools= -Dvideo-codecs= -Dbuild-tests=false \
  -Dzstd=enabled -Dlibunwind=disabled -Dvalgrind=disabled -Dlmsensors=disabled
meson compile -C build/mesa-build -j"$(nproc_mem)"
meson install -C build/mesa-build --destdir "$DESTDIR"
```
- **`nproc_mem`** = min(nproc, available RAM in GB / 1.5). On the phone that comes to about 3–4 jobs. Linking LLVM and Kraid uses a lot of memory.
- **`--libdir=lib64/pave-mesa`** installs `libvulkan_panfrost.so` to `/usr/lib64/pave-mesa/`, so it never collides with Fedora's `/usr/lib64/libvulkan_panfrost.so`.
- **The ICD file.**
  - Mesa writes `share/pave-mesa/vulkan/icd.d/panfrost_icd.aarch64.json`. The RPM does **not** ship it.
  - Instead the RPM installs `/usr/share/vulkan/icd.d/pave_panvk.aarch64.json`, with `library_path` set to `/usr/lib64/pave-mesa/libvulkan_panfrost.so` and `api_version` 1.4.x.
  - Fedora's own `panfrost_icd.aarch64.json` stays. Its PanVK only looks at DRM devices, finds none and reports 0 devices, which is harmless.
  - lavapipe, from Fedora's `mesa-vulkan-drivers`, would show up as a CPU device. The session sets `VK_DRIVER_FILES=/usr/share/vulkan/icd.d/pave_panvk.aarch64.json` (§9.3). That is the documented loader mechanism for choosing drivers.
- **`-Dpanfrost-kmds=panthor,kbase`:** the same binary also works on a Linux machine with panthor. That costs nothing and keeps us honest about the panthor paths.
- **`-Dpanfrost-rust=true`:** upstream's direction, since Kraid is the default compiler for v9+. If Kraid has a bug on v14, `PAN_USE_KRAID=` (empty) is the upstream switch for comparing against the C backend. Use it for diagnosis only.

**As built (2026-12-15), where it differs from the above and below:**
- There is no `build.sh`: the meson command lives in the spec (release) and in `scripts/guest/mesa-dev.sh` (dev).
- `libclc`, not `libclc-devel`. No `rust-*-devel` crates: Meson builds the crates Mesa wraps and never looks at Fedora's, so `%build` needs network (hashes are in `subprojects/*.wrap`).
- `ExclusiveArch: aarch64`: `kbase_kmod.c` uses arm64 instructions. `-Dpanfrost-rust=true` and the rest of the options are as above.
- CI fetches only the locked Mesa commit (`SHALLOW=1 fetch.sh`): the blobless clone with full history took 43 minutes on the runner, the build 3.5.
- No source RPM and no debuginfo. `N` in `1.pave<N>` is the `# release:` line of `driver/mesa.lock`.

**D-BUILD: CI build** (optional but strongly recommended):
- A GitHub Actions job runs on `ubuntu-24.04-arm` with `container: fedora:45`. It runs `fetch.sh`, `apply.sh` and `build.sh --rpm`, and uploads `pave-mesa-vulkan-panvk-*.aarch64.rpm` plus a `SHA256SUMS`.
- It builds in about 10 minutes, against 1–2 hours under proot on the phone.
- Check first that the repository may use free arm64 runners (public repositories can). Ask the owner before adding the workflow.
- The phone build stays documented and must also work.

**The RPM spec**, `driver/rpm/pave-mesa-vulkan-panvk.spec`:
- `Name: pave-mesa-vulkan-panvk`, `Version: <mesa version>~git<date>.<shortsha>`, `Release: 1.pave<N>%{?dist}`.
- `BuildRequires`: everything in P0.4 group 2.
- `%build`: the meson command above, with `%meson` macros where they fit. Keep `--libdir` exactly as above.
- `%install`: install the library, then write the ICD JSON. Remove Mesa's unshipped files: the `share/pave-mesa` ICD and any headers.
- `%files`: `/usr/lib64/pave-mesa/libvulkan_panfrost.so`, `/usr/share/vulkan/icd.d/pave_panvk.aarch64.json`, and `/usr/share/doc/pave-mesa-vulkan-panvk/{README.md,patches.txt}` (the patch list).
- `Requires: vulkan-loader`. No `Conflicts` with Fedora's Mesa.

### 6.5 The patch series

Every row becomes one patch, sometimes two. IDs are `D-NNNN`, and the patch file is `NNNN-<area>-<slug>.patch`.

**Group A: build, kernel back-end, a working device (target: `vkcube` on Pave)**

| ID | Title | Size (approx.) |
|---|---|---|
| D-0001 | meson: add the `panfrost-kmds` option (panfrost, panthor) | 60 lines |
| D-0002 | panfrost/kmod: import the kbase CSF uAPI headers | headers + README |
| D-0003 | panfrost/kmod: kbase back-end, part 1: device, properties, timestamps | 700 |
| D-0004 | panfrost/kmod: kbase back-end, part 2: memory (native, dma-heap, import/export, eviction) | 600 |
| D-0005 | panfrost/kmod: kbase sync provider (CQS objects + KCPU sync_file) | 900 |
| D-0006 | panfrost/kmod: generic CSF queue primitives; panthor implementation | 400 |
| D-0007 | panvk/csf: use the kmod CSF primitives; split panthor submission into its own file | 500 (moves) |
| D-0008 | panfrost/kmod: kbase CSF primitives (groups, queues, doorbell, tiler heap, events) | 800 |
| D-0009 | panvk/csf: user-ring submission back-end (used by kbase) | 700 |
| D-0010 | panvk: enumerate kbase devices; physical devices without DRM | 300 |
| D-0011 | panvk: kernel-assigned GPU VAs on v10+ when the kmod requires them | 200 |
| D-0012 | panvk: external memory and SYNC_FD semaphores/fences on kbase | 250 |
| D-0013 | panvk: memory heaps and EXT_memory_budget on kbase | 150 |
| D-0014 | panvk: device loss and group state on kbase | 150 |

**Group B: features for the desktop and for games**

| ID | Title |
|---|---|
| D-0015 | vulkan/runtime: common compute decoder for BC1–BC7 (`vk_texcompress_bcn`) |
| D-0016 | panvk: BCn emulation with a hidden decoded plane; expose `textureCompressionBC` |
| D-0017 | panvk: decode BCn into AFBC (lossless) and optional lossy transcode (ASTC), behind drirc |
| D-0018 | panvk: enable geometry shaders and transform feedback by default on v10+ |
| D-0019 | panvk: `fillModeNonSolid` through a passthrough geometry stage |
| D-0020 | nir: common `nir_lower_cull_distance_to_discard` (from AGX); panvk: `shaderCullDistance` |
| D-0021 | panvk: `multiViewport` with the hardware scissor array (v10+) |
| D-0022 | panvk: tessellation through `src/poly`, as Honeykrisp does |
| D-0023 | panvk: `depthBounds` (fragment test emulation) |
| D-0024 | panvk: `vertexPipelineStoresAndAtomics` on by default for v10+ (FL 11_1) |
| D-0025 | panvk: `shaderFloat64` via soft-fp64 (optional; behind drirc until the CTS is clean) |
| D-0026 | panfrost/kmod + panvk: sparse binding and residency on kbase (optional, late) |

**Group C: window system**

| ID | Title |
|---|---|
| D-0030 | vulkan/wsi/x11: present through MIT-SHM when the X server has no DRI3 |

**Group D: conformance fixes**
- D-0100 onwards: one patch per root cause found by the CTS. Each names the CTS tests it fixes.
- Start with the open failures from `docs/CTS.md`: GS imageLoad sync, fast-linked GPL multisample, renderpass resolve, and the WSI crash. Check whether each still exists on the fresh series.

### 6.6 Group A in detail

#### D-0001: meson, the `panfrost-kmds` option
- **Where:**
  - `meson.options`: a new `option('panfrost-kmds', type : 'array', value : ['panfrost', 'panthor'], choices : ['panfrost', 'panthor'], description : 'Kernel interfaces the Panfrost drivers (PanVK, Gallium) support')`.
  - `meson.build`: `panfrost_kmds = get_option('panfrost-kmds')`, plus `pre_args += '-DHAVE_PAN_KMOD_' + kmd.to_upper()` for each entry. Put it near the `freedreno_kmds` block (meson.build:332).
  - `src/panfrost/lib/kmod/meson.build`: add `panfrost_kmod.c` and `panthor_kmod.c` only when selected.
  - `src/panfrost/lib/kmod/pan_kmod.c`: guard the `backends[]` entries with `#ifdef HAVE_PAN_KMOD_PANFROST` and `#ifdef HAVE_PAN_KMOD_PANTHOR`.
- **Also check:**
  - Code outside kmod that calls panthor- or panfrost-specific helpers, such as `panthor_kmod_get_csif_props`. List each call site in the commit message. D-0006 moves them behind generic accessors.
  - Until D-0006 lands, PanVK v10+ requires `panthor`: meson errors out with a clear message if PanVK is built without it.
- **Reference:** `meson.build:332–345` (freedreno-kmds), `src/freedreno/vulkan/meson.build:130`.
- **Done when:** the default build gives a byte-identical `libvulkan_panfrost.so` (compare with `cmp` after `strip`). `-Dpanfrost-kmds=panthor` builds.

#### D-0002: the kbase uAPI headers
- **Where:** `src/panfrost/lib/kmod/kbase/` containing:
  - `mali_kbase_ioctl.h` (the CSF variant).
  - `mali_kbase_csf_ioctl.h`, `mali_base_kernel.h`, `mali_base_csf_kernel.h`, `mali_base_common_kernel.h`, `mali_gpu_mem_trace.h`.
  - Only the files these include. Nothing else.
- **Source:** Arm's public "Mali Valhall / 5th Gen GPU Architecture Kernel Driver" release that matches the phone's kernel. Find it on developer.arm.com, under "Mali GPU Kernel Device Drivers". The phone's kbase reports its uAPI version in C1, and r54 matches Arm's userspace on this phone.
  - If the exact release cannot be found, use zenithblue's vendored copy (`patches/kbase-common/files/…/kbase/`) and say so in the README.
- **`README.md`** next to the headers states:
  - The source URL, the release (rXpY), and the sha256 of the tarball.
  - The licence: GPL-2.0 WITH Linux-syscall-note, which permits userspace use, just like `include/drm-uapi`.
  - The CSF uAPI version range we support. Minimum: CSF 1.6, for `QUEUE_GROUP_CREATE_1_6`.
  - An exact list of any local edits. Only include paths may change.
- **Done when:** a compile-only meson test includes all headers with `-Wall -Wextra -Werror` under GCC and Clang.

#### D-0003: the kbase back-end, part 1 (the device)
- **Where:** `src/panfrost/lib/kmod/kbase_kmod.c` and `kbase_kmod.h`. Add `kbase` to the `panfrost-kmds` choices and to `backends[]`, after panthor.
- **`dev_create(fd, flags, allocator)` in this exact order** (the kernel enforces it):
  1. `KBASE_IOCTL_VERSION_CHECK_CSF` (nr 52) with `{0,0}`. The kernel answers with its version. If that fails, try `KBASE_IOCTL_VERSION_CHECK_JM` (nr 0) only to log "kbase JM is not supported", then return NULL. Any other error means this is not kbase: return NULL quietly, because that is the normal result when probing a DRM fd.
     - Each flavour rejects the other's number with EPERM. All other ioctls return EPERM until the handshake succeeds.
  2. `KBASE_IOCTL_SET_FLAGS {create_flags = 0}`. This creates the kernel context.
  3. `mmap(NULL, 4096, PROT_NONE, MAP_SHARED, fd, BASE_MEM_MAP_TRACKING_HANDLE)`. The kernel requires the tracking page before any memory operation.
  4. `KBASE_IOCTL_GET_GPUPROPS`: first call with size 0 to learn the size, second call to fill the buffer. Parse the key/value stream:
     - `KBASE_GPUPROP_RAW_GPU_ID` → `props.gpu_id`, the same raw register layout panthor reports, so `pan_arch()` keeps working.
     - `RAW_SHADER_PRESENT` → `shader_present`.
     - `RAW_L2_FEATURES`, `RAW_TILER_FEATURES`, `RAW_MEM_FEATURES`, `RAW_MMU_FEATURES`.
     - `RAW_TEXTURE_FEATURES_0..3`, `RAW_THREAD_MAX_THREADS`, `RAW_THREAD_MAX_WORKGROUP_SIZE`, `RAW_THREAD_FEATURES`.
     - The coherency mode → `is_io_coherent`, true for ACE-Lite.
     - AFBC and AFRC features, where present.
     - Write each mapping as a table in the code and comment the panthor equivalent.
  5. `KBASE_IOCTL_MEM_JIT_INIT {va_pages = 1<<25, max_allocations = 255, phys_pages = 1<<25}`. On 64-bit clients this is what creates the CUSTOM_VA zone. Without it `CS_TILER_HEAP_INIT` fails with ENOMEM. Learned from zenithblue: a failure here is fatal on CSF.
  6. `KBASE_IOCTL_MEM_EXEC_INIT {va_pages = 0x100000}`, giving 4 GiB of executable VA for shaders. It is a no-op on CSF uAPI ≥ 1.9; ignore EINVAL there.
  7. `KBASE_IOCTL_CS_GET_GLB_IFACE`, twice: first for the counts, then for the group and stream control arrays. Fill a `pan_kmod_csif_info`, introduced in D-0006; here it is an internal struct. It has: group slots, streams per group, scoreboard slots, unpreserved CS registers, and the CS feature bits.
  8. `mmap(NULL, 4096, PROT_READ, MAP_SHARED, fd, BASEP_MEM_CSF_USER_REG_PAGE_HANDLE)`: the USER register page with `LATEST_FLUSH`, which flush-id tracking reads.
  9. `open("/dev/dma_heap/system", O_RDONLY | O_CLOEXEC)` and keep the fd. Missing is not fatal: exportable memory then reports unsupported.
  10. Create the sync provider (D-0005) and set `dev->sync_ops`.
- **`dev_query_user_va_range`:**
  - Returns the range kbase hands out. With SAME_VA, GPU VA equals CPU VA, so the range is bounded by the **process** address space: 39 bits on this phone.
  - Report `[KBASE_VA_RESERVE, 1 << (va_bits - 1))` with `va_bits = min(MMU VA bits, CPU VA bits)`. The CPU VA bits come from the highest mapped address in `/proc/self/maps`, rounded up to a power of two, or from `getauxval(AT_…)` if one exists.
  - Comment that on 39-bit kernels this is 256 GiB.
- **`query_timestamp`:** `KBASE_IOCTL_GET_CPU_GPU_TIMEINFO` with `BASE_TIMEINFO_TIMESTAMP_FLAG`.
- **Timestamp frequency:**
  - On CSF Mali the GPU timestamp is the system counter, so its frequency is `CNTFRQ_EL0`, read with `mrs`.
  - Check once at `dev_create`: take two `GET_CPU_GPU_TIMEINFO` samples 5 ms apart against `CLOCK_MONOTONIC_RAW`. If the ratio is more than 1 % from `CNTFRQ_EL0`, use the measured value and log it.
  - Set `props.timestamp_frequency`, `gpu_can_query_timestamp` and `timestamp_device_coherent = true`.
- **Allowed priorities:** low and medium always. High only if the kernel accepts it, so probe it in D-0008 and cache the result.
- **Reference:** zenithblue `kbase_kmod.c:1126–1336` (the order and pitfalls); `panthor_kmod.c` `panthor_dev_query_props` (which fields PanVK needs); Turnip `tu_knl_kgsl.cc` `tu_knl_kgsl_load` (structure).
- **Done when:** with D-0010 applied, `PAN_KMOD_RESTRICT_TO_BACKENDS=kbase vulkaninfo --summary` lists the GPU with the right name, core count and timestamp period. Until then, a throwaway program prints the props, and its output goes into the commit's `Tested:` line.

#### D-0004: the kbase back-end, part 2 (memory)
- **`bo_alloc(dev, exclusive_vm, size, flags)`**:
  - **`exclusive_vm != NULL`** (private, never exported): `KBASE_IOCTL_MEM_ALLOC` with `va_pages = commit_pages = size / 4096` and flags `PROT_CPU_RD|PROT_CPU_WR|PROT_GPU_RD|PROT_GPU_WR|SAME_VA|COHERENT_LOCAL`. Then:
    - `EXECUTABLE`: add `PROT_GPU_EX`, remove `PROT_GPU_WR` (the kernel enforces W^X) and remove `SAME_VA`, because executable memory comes from the EXEC_VA zone.
    - `WB_MMAP`: add `CACHED_CPU`.
    - `GPU_UNCACHED`: add `UNCACHED_GPU`.
    - `IO_COHERENT`: add `COHERENT_SYSTEM` (with `_REQUIRED`) **instead of** `COHERENT_LOCAL`: kbase refuses the two together (found 2026-12-13, `docs/LESSONS.md`).
    - `ALLOC_ON_FAULT`: add `GROW_ON_GPF`, with `commit_pages = 0` and `extension = 512 pages`, through `KBASE_IOCTL_MEM_ALLOC_EX` when uAPI ≥ 1.20 (check the exact minor in the headers), otherwise `MEM_ALLOC`.
    - Then `mmap(NULL, size, PROT_READ|PROT_WRITE, MAP_SHARED, fd, out.gpu_va)`. For SAME_VA, `out.gpu_va` is a *cookie*, and this mmap assigns the VA: GPU VA = CPU pointer. For EXEC_VA, `out.gpu_va` is the real VA and doubles as the mmap offset.
    - The mapping lives as long as the BO, so `bo_mmap` returns it. BOs flagged `NO_MMAP` still need this mmap on SAME_VA; map them `PROT_NONE` if that works (test it), otherwise RW.
  - **`exclusive_vm == NULL`** (shareable): allocate from the dma-heap exactly as Turnip's KGSL back-end does.
    - `DMA_HEAP_IOCTL_ALLOC {len = align(size, 4096), fd_flags = O_RDWR|O_CLOEXEC}` on `/dev/dma_heap/system`.
    - Then `KBASE_IOCTL_MEM_IMPORT {type = BASE_MEM_IMPORT_TYPE_UMM, phandle = &fd, flags = PROT_CPU_RD|PROT_CPU_WR|PROT_GPU_RD|PROT_GPU_WR|SAME_VA}`, then mmap through the mali fd at the returned cookie. That gives the GPU VA only: the CPU view is a mapping of the dma-buf fd (the kbase mapping raises SIGBUS). On ENOTTY retry with MediaTek's 40-byte request (found 2026-12-13, `docs/LESSONS.md`).
    - Keep the dma-buf fd for export.
    - **Coherency:** if `is_io_coherent`, the system heap's cached pages are coherent for GPU reads. Otherwise use `/dev/dma_heap/system-uncached` when it exists, or bracket CPU access with `DMA_BUF_IOCTL_SYNC` in `flush_bo_map_syncs`.
    - Write the decision table into the code comment.
- **`bo_import(dev, fd)`:** `MEM_IMPORT` (UMM) plus mmap, as above. The size comes from `lseek(fd, 0, SEEK_END)`. Each import gets a new handle from a per-device `util_idalloc`. `handle_to_bo` is a sparse array indexed by handle, so handles must stay small.
- **`bo_export(bo)`:** `fcntl(dmabuf_fd, F_DUPFD_CLOEXEC, 3)` for dma-heap and imported BOs. For native BOs, return `-ENOTSUP`. PanVK only exports memory it allocated with `exclusive_vm == NULL`.
- **`bo_free`:**
  - `munmap`, then `KBASE_IOCTL_MEM_FREE {gpu_addr = VA}`, then close the dma-buf fd if there is one.
  - Free only when no queued GPU work can still use the BO. PanVK's own lifetime rules already ensure this. Add an assert in debug builds that the device's last-submitted point has completed if `bo->flags` say "transient".
- **`bo_wait`:** kbase cannot wait per BO. Wait for every queue's progress timeline to reach the last submitted point, using the D-0005 primitives. Comment that this is coarser than panthor, and that PanVK on CSF only calls it on teardown and on host-side copies.
- **`bo_make_evictable` and `bo_make_unevictable`:** `KBASE_IOCTL_MEM_FLAGS_CHANGE` with `BASE_MEM_DONT_NEED` set or cleared. `make_unevictable` returns false if the kernel reclaimed the pages; check it with `KBASE_IOCTL_MEM_QUERY` and `KBASE_MEM_QUERY_COMMIT_SIZE == 0`. This is kbase's real purgeable-memory feature.
- **`flush_bo_map_syncs`:** `KBASE_IOCTL_MEM_SYNC` for `CACHED_CPU` BOs that are not coherent, and `DMA_BUF_IOCTL_SYNC` for dma-heap BOs. Batch them per submit.
- **`vm_create`, `vm_bind`, `vm_destroy`, `vm_query_state`:**
  - There is one GPU address space per kbase context, which means per open fd.
  - `vm_create` returns a VM with `PAN_KMOD_VM_FLAG_AUTO_VA` forced, and fails a second VM on the same fd.
  - `vm_bind` MAP with `PAN_KMOD_VM_MAP_AUTO_VA` reports `bo->gpu_va + offset`. An explicit VA that differs is an error (`-EINVAL`, logged).
  - UNMAP and SYNC_ONLY are no-ops, because unmapping happens at free time.
  - `vm_query_state` returns USABLE; faults surface as group errors (D-0014).
- **Reference:** zenithblue `kbase_kmod.c:1438–1900`; Turnip `tu_knl_kgsl.cc` (dma-heap + `GPUOBJ_IMPORT`); kbase's `mali_kbase_ioctl.h` comments.
- **Done when:** a throwaway test (do not commit it) covers all four cases: allocate private memory and write and read it through the CPU; allocate shareable memory, export it, re-import it, and see the same bytes; executable allocation succeeds; evict, then unevict, reports the right state.

#### D-0005: the kbase sync provider
- **Where:** `src/panfrost/lib/kmod/kbase_sync.c` and `kbase_sync.h`. It implements `struct util_sync_provider` (`src/util/u_sync_provider.h`).
- **Model:**
  - A **syncobj** is a 64-bit timeline value in GPU-visible memory: a CQS object. Pool BOs are allocated with `BASE_MEM_CSF_EVENT`, the flag for memory that holds CSF sync objects, without `COHERENT_LOCAL`. Each object is 8 bytes, aligned to 8.
  - Each syncobj has host-side state:
    - `uint32_t handle`
    - `uint64_t gpu_va`
    - `volatile uint64_t *cpu`
    - `uint64_t pending_point`, the highest point a submit has promised to signal (for WAIT_FOR_SUBMIT)
    - a `mtx`/`cnd` pair
  - **Binary syncobjs** live on the same counter: "signalled" means `*cpu >= binary_target`. `reset` sets `binary_target = *cpu + 1`. A GPU signal of a binary object writes `binary_target` at submit time.
  - **Timeline syncobjs** use the value directly.
- **The ops:**

| Op | Implementation |
|---|---|
| `create(flags)` | Allocate a slot. `SIGNALED` means writing the target value. |
| `destroy` | Free the slot after all KCPU operations that use it have retired. Track this with a per-slot use count. |
| `wait(handles, n, timeout, flags)` and `timeline_wait(…, points)` | Fast path: read the values. Slow path: for each unsignalled object, on a KCPU queue, enqueue `CQS_WAIT_OPERATION {addr, val = point - 1, op = GT, data_type = U64}` then `FENCE_SIGNAL`, and `poll()` the resulting sync_file fds. **ALL** waits on each in turn; **ANY** polls the set. `WAIT_FOR_SUBMIT` first waits on the host condvar until `pending_point >= point`. All submits come from this process, so a condvar is enough. |
| `signal(handles)` and `timeline_signal(handles, points)` | On a KCPU queue, enqueue `CQS_SET_OPERATION {addr, val = point, op = SET, U64}`. This wakes GPU-side waiters; a plain CPU store would not notify the firmware. Then update `pending_point`. |
| `export_sync_file(handle)` (binary) and `export_sync_file` at a timeline point | KCPU: `CQS_WAIT_OPERATION(addr GT point - 1)`, then `FENCE_SIGNAL`. Returns the sync_file fd. Already-signalled objects still go through this path, so the fence comes back already signalled. |
| `import_sync_file(handle, fd)` (binary, or at a point through `transfer`) | KCPU: `FENCE_WAIT(fd)`, then `CQS_SET_OPERATION(addr = target)`. Mark `pending_point`. |
| `transfer(dst, dst_point, src, src_point)` | KCPU: `CQS_WAIT_OPERATION(src GT src_point - 1)`, then `CQS_SET_OPERATION(dst = dst_point)`. |
| `query(handles, points)` | Read the values. Binary objects report 0 or 1. |
| `reset` | Host-side retarget, as above. |
| `handle_to_fd` and `fd_to_handle` | **NULL.** Opaque syncobj fds are not possible with userspace objects. `vk_drm_syncobj` then advertises SYNC_FD only, which is what every consumer here needs: Mesa WSI, Zink and Pave. |

- **The KCPU queue pool:**
  - KCPU commands run **in order per queue**. One blocking `CQS_WAIT` would therefore hold back unrelated commands queued behind it.
  - Keep a pool of 8 KCPU queues (`KBASE_IOCTL_KCPU_QUEUE_CREATE`). Pick one whose last fence has signalled; if all are busy, round-robin. Every enqueue is one `KBASE_IOCTL_KCPU_QUEUE_ENQUEUE`, with all of its commands in a single call.
  - Comment on this head-of-line blocking in the code.
- **Errors:** a KCPU fence with an error status (`sync_file_info.status < 0`) means device loss. Report it through the provider's return code. D-0014 maps it to `vk_device_set_lost`.
- **`/dev/sw_sync` does not exist on GKI.** All sync_file creation goes through KCPU `FENCE_SIGNAL`, which zenithblue's patch 075 proved works.
- **Reference:** `vk_drm_syncobj.c` (exact semantics: WAIT_FOR_SUBMIT, ANY/ALL); `drm_syncobj` kernel semantics; zenithblue `kbase_kmod.c:777–990` (`wait_event`, KCPU fence poll); the kbase KCPU documentation in `mali_base_csf_kernel.h`.
- **Changed on 2026-12-13 (facts in `docs/LESSONS.md`):** objects are 16 bytes (value and error word), 16-aligned. A host signal is a CPU store plus `KBASE_IOCTL_CS_EVENT_SIGNAL`, not a KCPU `CQS_SET`, unless a deferred KCPU write to the object is still queued (then it goes behind it). kbase takes one command per enqueue. The pool grows on demand to 64 queues. A CPU wait reserves a queue and deletes it on timeout. ANY waits use one queue per object, up to 16, and beyond that look again every 2 ms. Patch 0006, tested by a throwaway program with the CPU as the GPU; the CTS part below is still open.
- **Done when:**
  - The CTS groups pass: `dEQP-VK.synchronization.basic.*`, `dEQP-VK.synchronization.timeline_semaphore.*`, `dEQP-VK.api.external.semaphore.sync_fd.*`, `dEQP-VK.api.external.fence.sync_fd.*`, `dEQP-VK.synchronization2.*` (sample 1/4).
  - This needs D-0009 and D-0010 for submissions. Develop D-0005 to D-0010 together, but commit them as separate patches.
- **Done 2026-12-14** (after D-0012's patches 0023–0027): `synchronization.basic.*` 24 pass, `synchronization.timeline_semaphore.*` 363 pass, `api.external.semaphore.sync_fd.*` and `fence.sync_fd.*` 14/14 each, `synchronization2.*` (1/4) 1825 pass, 18292 not supported, 0 fail.

#### D-0006: generic CSF primitives in `pan_kmod`, with panthor implementing them
- **Why:** PanVK's CSF code calls panthor ioctls and panthor-only helpers directly. kbase needs the same operations behind one interface. The kernel-ring and user-ring models really differ, though, so submission is **not** forced into one op (see D-0009).
- **New in `pan_kmod.h`**: a `struct pan_kmod_csf_ops *csf` pointer in `struct pan_kmod_ops`, NULL for JM back-ends. It holds:
  - `get_csif_info(dev, struct pan_kmod_csif_info *out)`. This replaces `panthor_kmod_get_csif_props`; move the struct out of panthor's header.
  - `get_flush_id(dev)`. This replaces the panthor helper, which reads the `LATEST_FLUSH` page.
  - `group_create(dev, vm, const struct pan_kmod_group_info *info, uint32_t *handle)`.
    - `info` holds the compute, fragment and tiler core masks and maximum core counts, the priority, and the queue count and per-queue priorities.
    - On panthor it also carries the ring sizes; on kbase it carries the ring BO VAs and sizes (see D-0008).
  - `group_destroy(dev, handle)`.
  - `group_get_state(dev, handle, struct pan_kmod_group_state *out)`, with the fields `{fatal_queues, timedout, innocent}`.
  - `tiler_heap_create(dev, vm, const struct pan_kmod_tiler_heap_info *in, struct pan_kmod_tiler_heap *out)` and `tiler_heap_destroy`. The fields are chunk size, initial and maximum chunks, the target number of in-flight render passes, and the returned heap context VA and first chunk VA.
  - `submit_model`: an enum, either `PAN_KMOD_CSF_SUBMIT_KERNEL_RING` (panthor) or `PAN_KMOD_CSF_SUBMIT_USER_RING` (kbase).
  - `kernel_ring_submit(dev, group, const struct pan_kmod_queue_submit *, n, const struct pan_kmod_sync_op *, nsync)`: panthor only. It is a thin wrapper over `DRM_IOCTL_PANTHOR_GROUP_SUBMIT`.
  - User-ring only: `queue_ring_info(dev, group, queue, struct pan_kmod_user_ring *out)` returns the CPU mapping of the input and output pages and the ring BO; `queue_kick(dev, group, queue)`.
- **panthor implements every op** by moving the existing ioctl code out of `panvk_vX_gpu_queue.c` into `panthor_kmod.c`. Line references: `GROUP_CREATE` 693, `GROUP_DESTROY` 711, `TILER_HEAP_CREATE` 772, `TILER_HEAP_DESTROY` 808, `GROUP_GET_STATE` 1536, `GROUP_SUBMIT` 564 and 1252.
- **No functional change on panthor.** Review it as a move: diff the moved blocks with `git diff --color-moved`.
- **Done when:** the build is clean with `panthor` alone and with `panthor,kbase`; `git diff --color-moved` shows only moves plus the new wrappers.
- **Changed on 2026-12-13 (patch 0007):**
  - PanVK already calls the new ops in this patch, because moving the ioctl code out of `panvk_vX_gpu_queue.c` needs a caller. D-0007 keeps the split into `panvk_vX_queue_submit_kernel.c` and the choice by `submit_model`.
  - `get_csif_info` returns a const pointer that lives as long as the device. Its struct is `pan_kmod_csif_info` (`csg_slot_count`, `cs_slot_count`, `cs_reg_count`, `scoreboard_slot_count`, `unpreserved_cs_reg_count`, `cs_features`), and kbase uses it too now.
  - `kernel_ring_submit(dev, group, submits, n)`: each `pan_kmod_queue_submit` carries its own `pan_kmod_csf_sync_op` array (wait or signal, binary or timeline), because panthor attaches syncs per stream.
  - `group_get_state` fills `{flags, fatal_queues}`; the flags are `PAN_KMOD_GROUP_STATE_TIMEDOUT/FATAL_FAULT/INNOCENT`. A group's queues are `{priority, ring_size}`; kbase allocates its rings from `ring_size` in D-0008.
  - The user-ring ops (`queue_ring_info`, `queue_kick`) are not declared yet. They come with their kbase implementation in D-0008. `PAN_KMOD_CSF_SUBMIT_USER_RING` exists already.
  - meson: PanVK no longer needs panthor. Kraid's hardware runner (tests only) is built only with panthor. Gallium keeps its check and still calls the panthor helpers (`src/gallium/drivers/panfrost` is not ours to change).
  - Built on the phone with `panthor,kbase`, `panthor` and `kbase`. The moved blocks show as fragments under `--color-moved`, because they now read the generic arguments.

#### D-0007: PanVK CSF uses the kmod primitives
- `csf/panvk_vX_gpu_queue.c` keeps the queue logic that does not depend on the kernel: subqueues, CS chunk setup, sync point bookkeeping, and the debug dump.
- `csf/panvk_vX_queue_submit_kernel.c` (new): the existing `GROUP_SUBMIT` path, now calling `pan_kmod_csf_kernel_ring_submit`.
- Selection happens at queue init, by `dev->ops->csf->submit_model`.
- **No functional change on panthor.**
- **Done 2026-12-13 (patch 0008):**
  - Moved unchanged into `panvk_vX_queue_submit_kernel.c`: `struct panvk_queue_submit` and its helpers, and the `driver_submit` entry point, renamed `queue_kernel_submit` (it still handles device loss and sparse binds first; D-0009 can lift those into a shared prologue).
  - The setup stream that `init_subqueue` runs and waits for is kernel-ring specific too: it became `queue_kernel_run_stream(queue, subqueue, addr, size)`. `init_subqueue` picks it with a `switch` on the model; D-0009 adds the user-ring case there and in `create_gpu_queue`.
  - `create_gpu_queue` refuses a user-ring back-end before creating any kernel object (none exists until D-0008/D-0009).
  - `get_resource_mask` is shared, now `panvk_per_arch(queue_get_resource_mask)`.
  - Built on the phone with `panthor,kbase`, `panthor` and `kbase`, no warnings. Not run (no panthor hardware; kbase reaches PanVK only with D-0010). `--color-moved` shows the submit path as one move.

#### D-0008: the kbase CSF primitives
- **`group_create`:**
  1. **Ring buffers first, one per queue:**
     - A private BO, 64 KiB by default. Make the size a drirc option in case it needs tuning.
     - Flags: `PROT_CPU_WR | PROT_GPU_RD | GPU_UNCACHED`. The firmware reads it, so a write-combined CPU mapping plus a barrier before publishing the insert pointer is enough.
     - Register it with `KBASE_IOCTL_CS_QUEUE_REGISTER` (or `REGISTER_EX`): buffer VA, size, and queue priority.
  2. **Then the group:** `KBASE_IOCTL_CS_QUEUE_GROUP_CREATE`, using the struct variant that matches the uAPI minor (`_1_6`, `_1_18`, current), with:
     - Tiler, fragment and compute masks from `shader_present` and the tiler.
     - Maximum counts.
     - `cs_min = queue count`.
     - Priority.
     - `csi_handlers = BASE_CSF_TILER_OOM_EXCEPTION_FLAG` if the kernel wants it.
     - It returns a group handle.
  3. **Then bind each queue:** `KBASE_IOCTL_CS_QUEUE_BIND {buffer_gpu_addr, group_handle, csi_index}` returns an mmap cookie. `mmap(NULL, 3*4096, PROT_READ|PROT_WRITE, MAP_SHARED, fd, cookie)` maps three pages (this is what works on the phone, zenithblue `007-gpu-queue-kbase.patch:707–738`):
     - page 0, the **doorbell**: writing `1` at offset 0 rings it;
     - page 1, the **input page**: `CS_INSERT` (u64, offset 0x0) and `CS_EXTRACT_INIT` (u64, 0x8);
     - page 2, the **output page**: `CS_EXTRACT` (u64, 0x0) and `CS_ACTIVE` (u32, 0x8).
     - The offsets are in zenithblue's vendored `mali_kbase_ioctl.h:398–401`. Check them against the headers from D-0002.
- **`queue_kick`:** a fast path and a slow path, exactly as zenithblue's `kbase_subqueue_publish` does it. If `CS_ACTIVE` is set, write 1 to the doorbell page, issue `dsb sy`, and read `CS_ACTIVE` again; if it is still set, you are done. Otherwise (the group was suspended, or the race lost) call `KBASE_IOCTL_CS_QUEUE_KICK {buffer_gpu_addr}`, which makes the scheduler resume the group.
- **`group_destroy`:** first terminate the queues (`CS_QUEUE_TERMINATE`), then the group (`CS_QUEUE_GROUP_TERMINATE`), then unmap the IO pages and free the rings.
- **`tiler_heap_create`:** `KBASE_IOCTL_CS_TILER_HEAP_INIT {chunk_size, initial_chunks, max_chunks, target_in_flight, group_id = 0}` returns `gpu_heap_va` and `first_chunk_va`. **This needs D-0003 step 5 (JIT init).** `tiler_heap_destroy` uses `CS_TILER_HEAP_TERM`.
- **Events and errors:**
  - kbase delivers CSF notifications through `read(fd, struct base_csf_notification[], …)`, and `poll(fd)` reports POLLIN when one is pending. The types:
    - `BASE_CSF_NOTIFICATION_EVENT`: something progressed.
    - `GPU_QUEUES_ERROR`, carrying the error type and fatal status per queue.
    - `CPU_QUEUE_ERROR`, for a KCPU error.
  - Implement `kbase_kmod_drain_events(dev)`, which reads all pending notifications and updates per-group state: fatal queue mask, timed out, guilty. `group_get_state` drains first, then reports.
  - Call the drain from every blocking wait in D-0005, so that errors surface while the app waits.
- **Tiler heap growth and reuse (a known pitfall on this phone):**
  - The kernel grows the heap on tiler OOM, and at `max_chunks` the firmware falls back to incremental rendering, which PanVK supports on CSF. **Not true on the split-group layout (patch 0022): there is no incremental rendering on kbase. See D-0027.**
  - On panthor, chunks are recycled when PanVK's command stream issues heap operations (`cs_heap_operation(..., FRAGMENT_COMPLETED)` and the vertex/tiler counterpart). zenithblue had to **disarm** that recycling on kbase, so its heap only grew. It works around this by **renewing** the heap context: after 128 submits, or earlier after a command buffer with a lot of tiler work (`007-gpu-queue-kbase.patch:62–122`).
  - **First** find out whether recycling really fails on kbase. Run a long `vkcube` and a heavy draw test with the heap operations left in, and watch `CS_TILER_HEAP_INIT`'s chunk count with a debug print. If recycling works, nothing more is needed. Write the answer in `docs/LESSONS.md`.
  - **If renewal is needed**, copy zenithblue's safety rule exactly (`007:1630–1700`). Every ring entry re-issues `HEAP_SET` before its `CALL`. A retired heap context may be destroyed only after **both** the vertex/tiler and the fragment subqueue have executed a ring entry emitted after the retirement. Destroying it earlier lets kbase reuse the chunk VAs while the firmware still walks them; on this phone that showed up as a CSG fatal with exception 0xc0 at a wild address.
- **Reference:** zenithblue `kbase_kmod.c:510–1045`; Linux `drivers/gpu/arm/midgard/csf/mali_kbase_csf.c` (Arm's kbase source, which matches the headers); panthor `panthor_sched.c` for the meaning of each field.
- **Done when:** a group with 3 queues is created and destroyed 1000 times without leaking (`/proc/<pid>/maps` stays the same size), and a tiler heap is created.
- **Done 2026-12-13 (patches 0009, 0010), with these differences:**
  - **One kernel group per queue.** A pan_kmod group of N queues is N kbase groups (`cs_min = 1`, each queue at stream 0). On this kernel the IO-page mappings of all queues of one kbase group show the last-mapped queue's pages (`docs/LESSONS.md`). For D-0009: sync between subqueues must use system scope, and a fatal error kills one subqueue's kernel group, not all three (the group state still reports it, with that queue's bit).
  - **Destruction order:** the kernel group first, then the queue, then the IO pages and the ring. Terminating a bound queue first waits for it to drain; terminating the group cancels its work, which is what `group_destroy` promises.
  - The ring size comes from PanVK (`pan_kmod_group_queue_info.ring_size`, 64 KiB), so the drirc option belongs to D-0009.
  - No `BASE_CSF_TILER_OOM_EXCEPTION_FLAG`: the kernel grows the heap itself (zenithblue found the flag had no effect here).
  - Ops: `queue_ring_info` returns the ring BO, its CPU mapping (write-combined) and GPU VA, and pointers to `pan_kmod_csf_ring_input {insert, extract_init}` and `pan_kmod_csf_ring_output {extract, active}`. `queue_kick` issues `dsb sy` first, so the caller's stores need no barrier of their own before it (the ring must still be written before `insert`).
  - Every blocking wait of the sync provider also polls the kbase fd (drains notifications) and an eventfd that is readable while a group is dead; then the wait fails with EIO. D-0009 maps that to device loss.
  - Ring entries must be padded to 64 bytes (found here, needed by D-0009).
  - Patch 0009 fixes a D-0005 bug the new wakeups exposed: a negative `ppoll` timeout from a double clock read.
  - Open: tiler heap recycling on kbase (needs a draw, so D-0009/D-0010).

#### D-0009: the user-ring submission back-end in PanVK
- **Where:** `csf/panvk_vX_queue_submit_ring.c`, a per-arch file so it can use `cs_builder.h` and genxml for the instruction encodings.
- **What one submit writes into the queue's ring**, mirroring what the panthor kernel writes in `drivers/gpu/drm/panthor/panthor_sched.c` `queue_run_job()`, which is the reference sequence:
  1. For each **wait**: every wait is on a CQS address, because the sync provider turned sync_file waits into CQS waits through KCPU. Emit `cs_sync64_wait(addr, GT, point - 1)`.
  2. Load the job's command-stream address and size into registers, then emit `CALL`.
  3. Emit `FLUSH_CACHE2`: L2 clean+invalidate, LSC clean+invalidate, other invalidate. Then emit `WAIT` on the flush scoreboard, as panthor does at the end of a job.
  4. For each **signal**: `cs_sync64_set(addr, point)` with system scope, or `cs_sync64_add` where panthor uses add semantics. After that, increment the queue's **progress object**, the per-queue CQS that `bo_wait` and device idle use.
  5. Pad to 64 bytes if the uAPI requires alignment (check the headers).
- **Publishing** (the order matters; this is what works on the phone):
  1. Write the instructions into the ring at `insert % size`.
  2. Clean the written cache lines to the point of coherency: `dc cvac` on each 64-byte line, then **`dsb sy`**. A `dmb`, or the inner-shareable barrier that `__sync_synchronize()` emits, is **not enough**. The GPU sits in the outer shareable domain, and without `dsb sy` the firmware read zeros (NOPs) from the ring and went idle (zenithblue `007:151–211`, `kbase_gpu_wmb` and `kbase_cache_clean_range`). Use the same clean for any other CPU-written memory the firmware reads directly: the sync object pages and the IO pages.
  3. Store the new 64-bit `CS_INSERT` in the input page, then `dsb sy`.
  4. `queue_kick` (D-0008: the doorbell fast path, else the kick ioctl).
- **Back-pressure:** `space = size - (insert - *CS_EXTRACT)`, with `CS_EXTRACT` rounded down to 64 bytes (D-0012 found that the firmware counts whole lines). If a submit does not fit, wait on the progress object until there is room. That is a CPU wait through D-0005, with a bounded timeout, after which report device loss.
- **Profiling:** if timestamp queries need per-job begin and end stamps (`VK_KHR_performance_query`, or PanVK's internal job timestamps), add `STORE_STATE` timestamp instructions around the `CALL`, the way panthor does.
- **Reference:**
  - `panthor_sched.c` `queue_run_job`, the sequence to mirror.
  - `src/panfrost/genxml/cs_builder.h`: `cs_builder_init` (236), `cs_move64_to` (1487), `cs_call` (2237), `cs_flush_caches` (2272), `cs_wait_slots` (934), `cs_store_state` (2333), `cs_heap_set` (2383), `cs_nop` (2582), and the `cs_sync64_*` helpers (search for `SYNC_ADD64`, `SYNC_SET64` and `SYNC_WAIT64`; names change between Mesa versions).
  - zenithblue `patches/csf/007-gpu-queue-kbase.patch`, which runs on this phone. Read it for behaviour, then write your own code:
    - `kbase_subqueue_reserve_ring` (442), with the back-pressure math;
    - `kbase_subqueue_emit_job` (475–706): cache clean, `CALL`, then `SYNC_ADD64` on the subqueue's sequence-number cell, deferred on all scoreboard slots. Only the top 4 registers (not preserved by the firmware) are clobbered. Worst-case entry size: 512 bytes;
    - `kbase_subqueue_publish` (707–738);
    - `kbase_log_subqueue_state` (331–389), the model for the hang diagnostics in §6.10.
- **Bring-up ladder.** Do these in order, each as a throwaway test program or a `PANVK_DEBUG` path. Each rung must pass before the next one. A failing rung tells you exactly which layer is wrong:
  1. **Empty ring entry:** a ring with only `SYNC_ADD64 +1` on a CQS object, published and kicked. The CPU sees the value go from 0 to 1 within 1 ms. This proves group, bind, IO pages, barrier and kick.
  2. **CALL an empty stream:** a 1-instruction CS buffer (`cs_nop`) behind a `CALL`, then the `SYNC_ADD64`. This proves CALL and the register use.
  3. **A write from a stream:** a CS that stores an immediate with `cs_store_state` or a `STORE_MULTIPLE` into a BO. The CPU reads it back after the sync. This proves GPU write visibility (cache flush ordering).
  4. **Wait on a CQS:** entry A waits with `SYNC_WAIT64` for a value the CPU later sets through KCPU `CQS_SET` (D-0005). It must stay blocked, then run once the value is set. This proves cross-queue sync.
  5. **`vkCmdFillBuffer`** through PanVK (`dEQP-VK.api.fill_buffer.*`, one case). First real compute dispatch.
  6. **`dEQP-VK.api.smoke.triangle`.** First draw, including the tiler heap and the fragment subqueue.
  7. **The Done-when list below.**
- **Done when:**
  - `dEQP-VK.api.smoke.*` and `dEQP-VK.draw.renderpass.simple_draw.*` all pass. These need no window system.
  - `vkcube --wsi wayland --c 1000` completes on Pave, once §7.1 is in.
  - 10 000 empty submits run without a hang.
- **Written 2026-12-13 (patches 0011–0015); rungs 1–4 pass, rungs 5–7 and the Done-when list are open.** Differences from the above, and what the rungs found (facts in `docs/LESSONS.md`):
  - **Rung 3 failed first: a coherency bug from D-0004.** With ACE-Lite, a value a stream stores into a GPU-cached BO reaches memory, but the CPU keeps reading its stale cached line (kbase maps `COHERENT_SYSTEM` memory CPU-cached). Patch 0011: kbase counts as IO coherent only with full ACE, so BOs are `COHERENT_LOCAL` and write-combined, as on any non-coherent Mali. CQS objects in event memory were never affected.
  - **A full ring is a `CS_CONFIG_FAULT`** (exception 0x40) once `insert - extract == size`. The back-end keeps at least one line free. 10 000 entries on one queue, one or 100 per publish, run without a fault (about 6 µs each back to back). **Corrected 2026-12-14 (patch 0026):** extract can stop in the middle of a line (a stream blocked in a `SYNC_WAIT64`), and the firmware counts from the start of that line, so the room is measured from extract rounded down to 64 bytes.
  - **One entry per subqueue and submit**, not one per stream: waits (`SYNC_WAIT64 GREATER value - 1`), then for each stream `FLUSH_CACHE2` with its flush ID and `CALL`, then the progress `SYNC_ADD64`, `ERROR_BARRIER` and NOP padding. Entries wrap around the ring end; the copy splits.
  - **Signals:** the last subqueue in `signal_queue_mask` waits (`SYNC_WAIT64`) for the progress of the other signalling subqueues, then `SYNC_SET64`s every semaphore. No KCPU on the submit path.
  - **Sync object addresses** come from a new op, `pan_kmod_csf_sync_ref()` (patch 0012). A timeline wait ref no longer needs its signal submitted (WAIT_PENDING), and a binary signal replaces a payload already promised or reached, as `drm_syncobj_replace_fence` does.
  - **The planning is shared** (patch 0013, `panvk_vX_queue_submit.c`), as D-0007 suggested; the ring back-end uses the kernel path's plan and ignores its syncobj-specific signals.
  - **System scope** for every cross-subqueue sync in PanVK's command streams on user-ring back-ends (patch 0014, `panvk_cs_sync_scope()`). Rung 4 shows a system-scope `SYNC_SET64` waking a `SYNC_WAIT64` in another kernel group in 2.6 ms.
  - Every entry with a stream sets the scoreboard state, the context register, `HEAP_SET` and `REQ_RESOURCE` again, like zenithblue's.
  - The ring size stays a constant (64 KiB); no drirc option yet.
  - Tested by the throwaway `build/handoff/ring_probe.c` (cs_builder, v14), not through Vulkan. **Rungs 5–7 need D-0010 and D-0011:** PanVK on v10+ picks GPU VAs itself (and maps the descriptor ring twice, back to back), which kbase cannot honour.
  - **Through Vulkan (2026-12-13, patches 0020–0022):** rungs 5–7 pass; `api.smoke` 8/8, `draw.renderpass.simple_draw` 4/4; 10 000 submits of an empty command buffer on one queue in 0.39 s without a hang (throwaway program). Open: `vkcube` (needs §7.1 and D-0012).
  - **Only the vertex/tiler group may use the tiler heap** (patch 0022). The firmware keeps a copy of a heap context per group and writes it back over the other's (`docs/LESSONS.md`, "Heavy frames lost the device"). The fragment stream passes the chunk ranges of finished passes through a FIFO; the vertex/tiler stream releases them and counts the passes at its next render pass. No incremental rendering on this layout; the heap may grow to 512 chunks.
  - **Every sync object a stream waits on is CSF event memory** (patches 0020, 0021: `PAN_KMOD_BO_FLAG_CS_SYNC`), and `vkSetEvent()` signals the kernel, or a group the kernel suspended while it waited is never resumed.
  - **Found under D-0012 (2026-12-14):** ring entries read sync objects by address, so the submit holds them until the entry's progress seqno (patches 0024, 0025; the runtime destroys temporary payloads right after the submit), and sync values of 2^48 or more are loaded with two `MOVE32` on the ring registers (patch 0027; `cs_move64_to()` refuses those registers). With these, `synchronization.basic.*` 24 pass, `synchronization2.basic.*` 18 pass, `synchronization{,2}.timeline_semaphore.*` 363 and 361 pass, 0 fail.
  - Not done: per-job timestamps (profiling), and the cross-subqueue syncobjs still live in ordinary memory, not CSF event memory. zenithblue (`csf-v11/082`, `085`) found kbase needs event memory to resume a group that was evicted while waiting; it matters once more than 8 groups compete for the CSG slots.

#### D-0010: enumeration and DRM-less physical devices
- **`panvk_instance.c`:** `instance->vk.physical_devices.enumerate = panvk_enumerate_devices` when `HAVE_PAN_KMOD_KBASE`. Keep `try_create_for_drm` for panthor and panfrost.
- **`panvk_enumerate_devices`:**
  - `open("/dev/mali0", O_RDWR | O_CLOEXEC)`. ENOENT returns `VK_ERROR_INCOMPATIBLE_DRIVER`, so the runtime falls back to DRM enumeration. EACCES returns `INITIALIZATION_FAILED` with a clear message.
  - Then `panvk_physical_device_create_kbase(instance, fd)` and `list_addtail(&pdev->vk.link, &instance->vk.physical_devices.list)`, as `tu_knl_kgsl_load` does.
- **Split `panvk_physical_device_init`** into `init_common(pdev, kmod_dev)` and two front ends: `init_drm(drmDevicePtr)`, the current code, and `init_kbase(fd)`.
- **`create_kmod_dev`:** takes an fd and an optional `drmDevicePtr`. With kbase, `drm.primary_rdev = drm.render_rdev = 0`.
- **`EXT_physical_device_drm`:** advertised only when `drm.render_rdev != 0`.
- **`panvk_can_present_on_device`:** if `drmGetDevice2(fd)` fails, or the device is not ours, return false. This is the X11 DRI3 path only; D-0030 covers X11 without DRI3.
- **Logical devices:** every `VkDevice` needs **its own kbase context**. The `VkDevice` creation path must `open("/dev/mali0")` again rather than `dup()` the physical device's fd, because a dup shares the context.
  - Check how `panvk_vX_device.c` creates `device->kmod.dev` today (it re-opens the DRM node by path for panthor), and give kbase the same path.
  - Store the device path in the physical device.
- **Device UUID and driver UUID:** keep upstream's blake3 of the GPU id plus the build id.
  - For `deviceLUID`: none.
  - For `pciBusInfo`: not advertised.
- **Reference:** Turnip `tu_knl.cc:365–395`, `tu_device.cc:2039–2042`; `vk_instance.c:440–475`.
- **Done when:** `vulkaninfo --summary` in Fedora shows `PanVK (Mali-G1-Ultra …)`, apiVersion 1.4.x, the conformance warning (expected on v14 until the CTS work), and no DRM properties.

- **Written 2026-12-13 (patch 0016); the Done-when is open until D-0011.** Differences from the above:
  - The front ends are `panvk_physical_device_init_drm()` and `panvk_physical_device_init_kbase()`; `init_common()` takes only the physical device, which already holds the kmod device.
  - `kmod.path` in the physical device is what each `VkDevice` reopens. With DRM it is NULL and the fd is duplicated, as upstream does (upstream does not reopen the node by path).
  - A kbase physical device holds two fds of one context: the kmod fd and the sync provider's dup.
  - `panvk_can_present_on_device()` returns false whenever there is no render node.
  - **For D-0011:** the only explicit mapping that device creation reaches is the double mapping of the render descriptor ring (`init_render_desc_ringbuf()`). The ring relies on the second mapping for wraparound, so `AUTO_VA` alone is not enough. `KBASE_IOCTL_MEM_ALIAS` can map one region twice back to back (not tried).
  - The v14 gate (`PAN_I_WANT_A_BROKEN_VULKAN_DRIVER`) still applies; removing it is not part of any step yet.

#### D-0011: kernel-assigned VAs on v10+
- **Why:** upstream turns on `PAN_KMOD_VM_FLAG_AUTO_VA` for arch < 10 only (`panvk_vX_device.c:536`) and assumes explicit VAs on CSF.
- **`pan_kmod_dev_props`:** add `bool has_explicit_va`. It is true for panthor and false for panfrost and kbase.
- **PanVK:**
  - Use AUTO_VA when `!has_explicit_va`.
  - Disable the features that need explicit VAs: `sparseBinding`, `sparseResidency*`, `bufferDeviceAddressCaptureReplay`, `descriptorBufferCaptureReplay`, and `VK_EXT_device_address_binding_report` if it is exposed.
  - Check every `util_vma_heap` user in PanVK for v10+ paths that pick VAs themselves (`panvk_vX_device.c`, `panvk_device_memory.c`, `panvk_priv_bo.c`, and any CS chunk or descriptor pools). Each must take the VA from `vm_bind`'s result.
  - This replaces this repo's commit `11219fe`, which turned off `bufferDeviceAddressCaptureReplay` on kbase.
- **Done when:** `dEQP-VK.memory.*` (sample 1/4) passes, and `dEQP-VK.binding_model.buffer_device_address.*` passes or is not supported.

- **Also, for the owner (2026-12-13):** a plain `vulkaninfo --summary` in Fedora shows the GPU once this step is done: drop the v14 gate (its own patch) and register the dev ICD where the loader finds it without variables.

- **Written 2026-12-13 (patches for `pan_kmod` and PanVK, then the v14 gate).** Differences from the above:
  - The descriptor ring needs more than AUTO_VA: a new VM op flag, `PAN_KMOD_VM_OP_MAP_REPEAT`, maps the whole BO back to back over the VA range. kbase does it with `MEM_ALIAS`; the CPU cannot read the alias (`SIGBUS`), the GPU reads and writes both copies.
  - `VK_EXT_device_address_binding_report` stays exposed: it only reports addresses, it needs none chosen (43/43 pass).
  - `VK_EXT_map_memory_placed` is not exposed either (a kbase BO's CPU address is its GPU address).
  - `descriptorBufferCaptureReplay` was already false. The only `util_vma_heap` users left on the path are `panvk_as_alloc()` for the ring and the trace buffer.
  - The first `dEQP-VK.memory.*` (1/4) run had 12 crashes in `pipeline_barrier.graphics`: the tiler heap, not VAs, fixed under D-0009 (patch 0022).
  - **Done 2026-12-13** (after patches 0020–0022): `memory` (1/4 sample) 1362 pass, 0 fail, 161 not supported, no device loss; `pipeline_barrier.graphics` 104/104 unsampled; `binding_model.buffer_device_address` 1348 pass, 0 fail, 3370 not supported.

#### D-0012: external memory and SYNC_FD
- **Memory types:**
  - Type 0: device-local, host-visible, host-coherent. Non-exportable allocations go to native kbase memory.
  - Exportable allocations (`VkExportMemoryAllocateInfo` with `DMA_BUF_BIT_EXT` or `OPAQUE_FD_BIT`) use `exclusive_vm = NULL`, so they come from the dma-heap.
  - Report `OPAQUE_FD` and `DMA_BUF` as exportable and importable only when the dma-heap fd exists.
- **`VK_EXT_image_drm_format_modifier`:**
  - **LINEAR** for every exported image, for now. Pave's Arm driver imports LINEAR (see `docs/LESSONS.md`).
  - Internal images keep AFBC and U-interleaved.
  - Phase 7 tests AFBC exports once Pave can import AFBC.
- **Semaphores and fences:** `SYNC_FD` import and export through the provider; no `OPAQUE_FD`.
- **`VK_EXT_queue_family_foreign`:** ownership transfers to the foreign queue need no extra work on Mali, apart from the `FLUSH_CACHE2` that every submit already ends with. Write that reasoning into the commit.
- **Done when:**
  - `dEQP-VK.api.external.memory.dma_buf.*` and `dEQP-VK.api.external.memory.opaque_fd.*` pass (or are not supported where expected), and `dEQP-VK.drm_format_modifiers.*` passes.
  - Zink reports `EGL_EXT_image_dma_buf_import` in `eglinfo` on the software device.
- **Done 2026-12-14 (patches 0023–0030).** Differences from the above:
  - Exportable allocations already came from the dma-heap (D-0004). New: `pan_kmod_dev_props::can_export_bos`, false on kbase without the dma-heap, and PanVK then reports neither `OPAQUE_FD` nor `DMA_BUF` (patches 0028, 0029). `DMA_BUF` images still need LINEAR or DRM-modifier tiling, as upstream: the 6 `dma_buf.*.image.*` cases with OPTIMAL tiling are not supported.
  - LINEAR only is done by offering only LINEAR in the DRM-modifier lists and queries on kbase (patch 0030, `linear_shared_images`); OPTIMAL images keep AFBC and U-interleaved.
  - `SYNC_FD` worked already (D-0005). Two bugs blocked it: the runtime advertised `OPAQUE_FD` for every provider and crashed on export (patch 0023), and a destroyed temporary payload's memory went to a new object while a GPU wait was still queued on it, a deadlock (patches 0024, 0025, `sync_hold`).
  - `VK_EXT_queue_family_foreign` was already exposed. The reasoning is in patch 0030's message, corrected: every command buffer stream ends with a `FLUSH_CACHE2` that cleans L2 and the LSC (`finish_cs()`), and every ring entry cleans and invalidates before it calls a stream.
  - Two ring bugs of D-0009 showed up in the sync groups and are fixed here (patches 0026, 0027; see D-0009).
  - Results on the phone (CTS 1.4.7.2): `api.external.memory.dma_buf.*` 44 pass, 6 not supported; `api.external.memory.opaque_fd.*` 46/46; `drm_format_modifiers.*` 969 pass, 603 not supported, 0 fail; `api.external.*` 164 pass, 386 not supported, 0 fail (semaphore and fence `sync_fd` 14/14 each; `opaque_fd` not supported). Zink on the EGL software device runs on PanVK (`zink Vulkan 1.4(Mali-G1-Ultra MC12 (MESA_PANVK))`) and reports `EGL_EXT_image_dma_buf_import`, checked with a throwaway program making `eglinfo -p device`'s calls because `egl-utils` is not installed. Sampled `synchronization` (1/8) 693 pass and `memory` (1/8) 726 pass, 0 fail.

#### D-0013: memory heaps and budget
- **Heap size:** `min(RAM * 3 / 4, user VA range / 2)`. RAM comes from `sysinfo()`. The VA bound matters because of the 39-bit VA with SAME_VA.
- **`VK_EXT_memory_budget`:**
  - `heapUsage` is this process's kbase usage, tracked in the back-end as the sum of live BO sizes. The kernel has no per-context query that works under SELinux.
  - `heapBudget = min(heap size, MemAvailable from /proc/meminfo + heapUsage)`.
  - This replaces this repo's commit `8853530`.
- **Done when:** `dEQP-VK.info.device_memory_budget*` passes.
- **Done 2026-12-15 (patches 0031, 0032).** Differences from the above:
  - Upstream Mesa now counts `VkDeviceMemory` per process (`vk_memory_budget`), which already did what `8853530` did: both CTS cases passed before these patches. New is that `heapUsage` on kbase is the sum of all live BOs (new optional kmod op `query_process_mem_usage`), so it includes what the driver allocates for itself. panthor keeps the upstream count and its 90% budget.
  - RAM is read with `sysconf()` (`os_get_gpu_heap_size()`), and the drirc option `heap_memory_percent` still replaces the 3/4.
  - Not counted in `heapUsage`, because they are not BOs: the sync provider's 4 KiB event memory chunks and the tiler heap chunks the kernel allocates (2 MiB each, up to 512 per heap, so up to 1 GiB per device).
  - Results on the phone (CTS 1.4.7.2): `info.device_memory_budget{,_multi_instance}` 2/2, `api.info.*` 10108 pass, 382 not supported, `api.device_init.*` 244 pass, 8 not supported, `memory.allocation.*` 202/202, 0 fail. Heap 8427 MiB of 11236 MiB RAM; the VA bound (128 GiB) is not reached on this phone and so was not tested.

#### D-0014: device loss
- In every wait (sync provider, ring back-pressure, `vkQueueWaitIdle`) and on every submit, check the group state that D-0008 collects. A fatal queue error or a timeout calls `vk_device_set_lost(&dev->vk, "kbase: group %u queue %u fatal error 0x%x")`.
- Report `VK_EXT_device_fault` data if PanVK supports it upstream: the fault address and error type from the notification.
- **Done when:** a deliberately faulting shader (a throwaway test that reads an unmapped address) gives `VK_ERROR_DEVICE_LOST`, and the process exits cleanly. The phone does not reset the GPU for other apps; check that Pave keeps drawing.
- **Done 2026-12-15 (patches 0033–0036).** Differences from the above:
  - Blocking waits on submitted work, `vkQueueWaitIdle` and the ring back-pressure already reported the loss (D-0008, D-0009). What did not: `vkGetFenceStatus` (a wait with no timeout), `vkGetSemaphoreCounterValue`, `vkGetQueryPoolResults` without WAIT, a wait-for-submit wait, and `vkQueueSubmit`. They looped until the application's own timeout.
  - The sync provider (0033) asks the device whether a group is dead whenever a wait finds its objects unsignalled, or a query finds an object below its promised value, and then fails with EIO; waits that only a submission can end look every 100 ms. The runtime (0034) turns EIO from a provider into device loss, asking the driver's `check_status` first. PanVK checks the group state before each ring submit (0035) and the device status when a query is unavailable (0036).
  - `VK_EXT_device_fault` is not in PanVK upstream, so there is nothing to fill; the kmod logs the exception, status and fault address (sideband) of each notification.
  - Results on the phone: the throwaway `build/handoff/fault_probe.c` (a compute shader reading 0x10000, exception 0xc1 on all three subqueues) gets `VK_ERROR_DEVICE_LOST` within 0.1 s in all seven modes, `vkDeviceWaitIdle` repeats it, teardown takes about 10 ms; the same shader with a valid address writes 42. `vkcube` from Fedora kept drawing on Pave (screenshots a second apart differ) through five faulting runs. CTS 1.4.7.2: `api.smoke` 8/8, `synchronization.basic` 24, `synchronization2.basic` 18, `synchronization.timeline_semaphore` 363, `api.external.{semaphore,fence}.sync_fd` 14/14 each, `api.info` 10108, sampled `synchronization` (1/8) 681 pass, all 0 fail.
  - Found, not caused by this step: `query_pool.*` 456 pass, 17 fail, all `occlusion_query.copy_reset_results_*size_64*with_availability*`, the same 17 without these patches. Run alone, only `copy_reset_results_size_64_stride_8192_with_availability_dstoffset` fails (3 of 3 runs), so the other 16 depend on earlier cases in the process.

### 6.7 Group B in detail: features

#### D-0015: `vk_texcompress_bcn`, a common compute BC decoder
- **Why in common code:** RADV and ANV already decode ETC2 and ASTC on the GPU through `src/vulkan/runtime/vk_texcompress_etc2.c` and `vk_texcompress_astc.c` (users: `radv_meta_etc_decode.c`, `radv_meta_astc_decode.c`, `anv_astc_emu.c`). A BCn twin is the upstream-shaped way to do it, and other non-BC GPUs (Turnip on newer Adreno, Asahi) could use it too.
- **Shaders:** BC1, BC2, BC3, BC4, BC5, BC6H (signed and unsigned) and BC7 compute decoders.
  - Take them from **Granite** (Hans-Kristian Arntzen, MIT). Granite has GPU decoders for BC, ETC and ASTC, and `vk_texcompress_astc` already uses Granite's ASTC decoder.
  - Keep the MIT licence header on each file.
  - The leegao `bcn_layer` shaders, which zenithblue used, come from Granite as well; cite them in the commit.
- **API, the same shape as `vk_texcompress_astc.h`:**
  - `vk_texcompress_bcn_init(device, …)` creates the pipelines lazily, per format class.
  - `vk_texcompress_bcn_decode(cmd, src_view_of_blocks, dst_storage_view, region)`.
  - Output formats:
    - BC1, BC2, BC3, BC7: `R8G8B8A8_UNORM` (SRGB variants: decode, then store the sRGB-encoded values in an `R8G8B8A8_SRGB` image through a UNORM view).
    - BC4: `R16_UNORM` / `R16_SNORM`. BC5: `R16G16_UNORM` / `R16G16_SNORM`. 16 bits, so the decode is **exact**; BC4 and BC5 interpolate with more than 8 bits of precision.
    - BC6H: `R16G16B16A16_SFLOAT`.
- **Exactness:** follow the Vulkan "Compressed Texture Image Formats" (Khronos Data Format spec) rounding rules. The CTS compares against a reference decoder.
- **Done when:** a test program decodes every reference block bit-exact against a spec-exact C reference, on lavapipe and on PanVK, run in the guest. (Amended 2026-12-19 by the owner: no lavapipe build in CI.)
- **Done 2026-12-19, final form 2026-12-20 (Opus 5.5, high):** patch 0042, shaders in `src/vulkan/runtime/bcn/` and helper `vk_texcompress_bcn.{c,h}`, all our own code; nothing calls it yet (D-0016). **History:** the first version (2026-12-19) started from Granite's shaders; on the owner's rule (no code from other projects) every shader was rewritten from the spec, and on 2026-12-20 the owner had the two commits squashed into one patch and the repo's unpushed history rewritten, so no Granite code is in any commit. The notes below of 2026-12-19 describe that first version (what was measured and why it changed). Choices made while coding:
  - The destination is always a UINT view and the shaders write the exact integer encoding (RGBA8; 16 bits for BC4/BC5; half-float bits for BC6H), so no device-specific float to UNORM rounding enters.
  - BC1 to BC5 are integer math in our copy, not Granite's float `mix`: the spec's real mixes rounded exactly, ties up (only BC1's 1/2 mix can tie, e.g. red 15 and 16). This replaces "Granite's float mix, round to nearest" in the findings below. BC4/BC5 SNORM added (-128 reads as -127, the mode is chosen on the raw values).
  - BC6H and BC7 keep Granite's decode; BC6H no longer turns -0.0 into 0.0 (the spec and Mesa's BPTC decoder keep -0.0).
  - Test: `tools/bcn-test/run.sh` (copies `bcn_test.c` to the guest, builds it against `~/src/mesa` and the SPIR-V headers of `~/build/mesa-dev`, runs on Fedora's lavapipe and on the dev PanVK ICD). The reference is spec math in doubles for BC1 to BC5 and `util/format`'s BPTC decoder for BC6H/BC7 (integer and spec-shaped, unlike its RGTC one). 2D array and 3D, three regions per image (partial tiles, row and layer offsets), 34336 texels per case, steered blocks for the edge cases (BC1 three-colour mode and 1/2 tie, RGTC -128 and the five-value mode, every BC7 mode and the reserved one, BC6H -0.0 built in mode 15). A deliberately wrong reference (BC1 tie rounded down, SNORM truncated, BC6H -0.0 as 0.0) makes those cases fail, so the test can catch them. The test uses the same layouts as the helper but does not call `vk_texcompress_bcn_decode()` itself; D-0016 exercises that path.
  - **Speed and memory, measured 2026-12-19** (`tools/bcn-test/run.sh bench`: 2048x2048, 2D, random blocks, GPU timestamps, best of two alternating runs, twice, runs agree within 2 %; Mali-G1-Ultra MC12, dev build). "Floor" is `bcn_floor.comp`: the same block fetch and texel store with no decode. Decode / floor in ms: BC1 2.03 / 0.48, BC2 1.73 / 0.47, BC3 2.05 / 0.48, BC4 0.70 / 0.34, BC5 1.41 (SNORM 1.15) / 0.45, BC6H 1.36 (SFLOAT 1.52) / 0.61, BC7 1.91 / 0.47. **The decoders are compute-bound, 2.0 to 4.3 times the floor**, so up to 2 to 4 times faster decodes are possible; BC1, the simplest format, is as slow as BC7, which points at its exact-rounding math. Kraid: 19 to 28 work registers (full occupancy), no spills. Memory of the decoded image against the blocks: 8x for BC1 and BC6H, 4x for the rest (BC4/BC5 at 16 bits). A first version of the benchmark wrote the start timestamp at `TOP_OF_PIPE` and showed whichever shader ran second 3 to 5 times slower; timestamps must be `BOTTOM_OF_PIPE` on both ends.
  - No native BC on this phone: `textureCompressionBC = false` from the GPU's `TEXTURE_FEATURES_0`; ASTC LDR and HDR are native.
- **Rewritten 2026-12-20 (Opus 5.5, high; owner: "no granite code", best speed):** now part of patch 0042 (the rewrite was patch 0043 and was squashed into 0042 on the owner's yes, 2026-12-20). Every shader is ours, from the Khronos Data Format spec; `bcn_bitextract.h` is gone. What made it fast, all measured on the phone (`tools/bcn-test/run.sh bench|uniform`, 2048x2048, ms):
  - **Layout** (`bcn_common.h`, `BCN_TEXELS` 1/4/8/16 at build time, same decoder source): one block per invocation makes a warp's store touch 16 blocks (store floor 1.07 ms against 0.42 for a warp writing one block); one texel per invocation repeats the block's work 16 times; 4 or 8 texels per invocation (4 or 2 invocations per block) store at the low floor (0.40) and repeat the work only 4 or 2 times. Shared-memory staging was slower (0.76-2.6 ms): shared memory goes through the same load/store unit as the image stores. Per shader: 4 for BC1, BC2, BC4, BC6H; 8 for BC3, BC5, BC7 (BC3 gets its own build of the S3TC shader). `vk_texcompress_bcn.c` dispatches with each shader's workgroup (16x16 or 32x32 texels).
  - **No divisions:** BC1-BC5's exact rounded mixes are `(n * K + 2^(S-1)) >> S`; `tools/bcn-test/bcn_magic.py` checks every numerator of every K and S (and the BPTC weight formula `(i * 4095 / (2^b - 1) + 32) >> 6`).
  - **BC6H/BC7:** `bcn_bptc_tables.py` (build time) reads the tables of Mesa's CPU BPTC decoder and writes packed tables plus one straight-line function per mode; the mode is picked by a tree of `[[dont_flatten]]` ifs, because panfrost's `nir_opt_peephole_select` (limit 64, `bifrost_nir.c`) otherwise flattened all modes into selects (62 registers, spills; BC6H 1.24 -> 0.87 ms). BC7 endpoints are packed RGBA8 words mixed two channels at a time.
  - **Result, random blocks (first version -> rewrite):** BC1 2.03 -> 0.44, BC2 1.73 -> 0.43, BC3 2.05 -> 0.47, BC4 0.70 -> 0.36, BC5 1.41 -> 0.43, BC6H 1.36/1.52 -> 0.96/1.08, BC7 1.91 -> 0.86. **Every block in one mode** (closer to real textures): BC7 0.66-0.69, BC6H 0.74-0.86. BC1-BC5 now run at the fetch-and-store floor; BC6H/BC7 are about 1.3-1.9 times theirs. Kraid: BC1-BC5 28-36 registers; BC6H 55-58, no spills; BC7 64 with 6 spills (its fastest layout anyway).
  - **Tests:** 110 of 110 bit-exact on llvmpipe and Mali-G1 (the shipped SPIR-V and all four layouts, 11 formats, 2D array and 3D, cut-off edge blocks). Wrong K constants (S3TC, RGTC SNORM), a wrong BPTC weight and a wrong BC6H unquantize bias each fail every layout. (A 3-bit weight constant of 584 instead of 585 passes: it gives the same table, checked.)
  - **Left for later:** BC6H/BC7 above the floor: their per-block work is repeated in 4 or 2 lanes. Splitting it across the lanes of a block was measured slower (D-0017 research pass, 2026-12-20).

- **Findings before coding (2026-12-19, read-only; Opus 5.5):**
  - **Source:** Granite, cloned to `~/research/granite` (commit `ba8b472`, 2026-12-18; the clone was deleted on 2026-12-20 at the owner's request, after the rewrite), `assets/shaders/decode/`: `s3tc.comp` (BC1, BC2, BC3 by `BC_VERSION`, `USE_ALPHA`), `rgtc.comp` + `rgtc.h` (BC4, BC5 by `DUAL_COMPONENT`), `bc6.comp` (`SIGNED`), `bc7.comp`, `bitextract.h`. Each carries Granite's MIT header (copyright Hans-Kristian Arntzen); keep it. The same author's ASTC decoder is upstream already (`src/vulkan/runtime/vk_texcompress_astc.c` + `astc_decoder.glsl`).
  - **Do not use** the old series' `panvk_bc_*.comp` (`~/panvk-kvmdroid/work/mesa/src/panfrost/vulkan/bc/`): no licence header, origin undocumented. zenithblue has no decoder of its own (its BCn work is a loader layer, `docs/BCN-INTEGRATION.md`).
  - **Gaps to close in our copy:** (1) 2D only: add the array layer and 3D slice through `gl_WorkGroupID.z` and an offset in the push constants, as `vk_texcompress_astc` does (`utexture2DArray`/`utexture3D`, `image2DArray`/`image3D`); (2) BC4/BC5 SNORM is missing in `rgtc.h` (signed 8-bit endpoints, -128 reads as -127, mix in float); (3) outputs: `s3tc.comp` stores floats to `rgba8`, `rgtc.comp` to a float image (use R16/RG16 UNORM or SNORM per D-0015), `bc6.comp` stores half-float bits to `rgba16ui`, `bc7.comp` to `rgba8ui`: the wrapper binds UINT views of the destination for these two; (4) workgroup 4x4x4 with the z swizzle covering one 8x8 texel tile: keep it.
  - **Build:** like ASTC in `src/vulkan/runtime/meson.build`: compiled with `prog_glslang` into a `*_spv.h` header, only `if prog_glslang.found()` (glslang is in the guest; CI needs `glslang` in the RPM build deps, which `mesa-rpm.yml` already uses for Fedora's mesa: check).
  - **Test reference: not `util/format`.** Mesa's CPU RGTC decoder (`src/util/texcompress_rgtc_tmp.h`, `fetch_texel_rgtc`) works in 8 bits and truncates (`(a0 * (8 - code) + a1 * (code - 1)) / 7` in integers), so it is not what the spec (Khronos Data Format spec, BC4/BC5: the mix in real numbers) or a 16-bit output gives. `util_format_bptc` (BC6H, BC7) and `texcompress_s3tc_tmp.h` need the same check before use. Write a small spec-exact C reference in the test (double math, then round to the output format) and compare bit-exact; for BC1 to BC3 the spec allows implementation-defined rounding of the 1/3 and 2/3 mixes, so state the rule chosen (Granite's float `mix`, round to nearest on store) and test against that rule.
  - **Where the test runs:** the decoder needs a `vk_device`, so the realistic harness is a driver test: a small Vulkan program in `tools/` that loads the same SPIR-V and decodes on lavapipe (Fedora's llvmpipe ICD is in the guest) and on PanVK, compared with the C reference. "meson unit test in CI on lavapipe" in the Done-when needs a lavapipe build in CI that we do not have: change the Done-when to this harness, run in the guest, unless the owner wants the CI build.

#### D-0016: BCn emulation in PanVK with a hidden decoded plane
- **Image layout:** a VkImage with a BC format gets two planes in one memory binding.
  1. A **compressed plane**: the raw blocks in a `R32G32_UINT` (8-byte blocks) or `R32G32B32A32_UINT` (16-byte blocks) layout, w/4 × h/4, with every mip level and array layer. Copies and uploads target this plane.
  2. A **decoded plane** in the output format above, with the same mips and layers.
  - `vkGetImageMemoryRequirements` returns the sum of both planes; the offsets are internal.
- **Views and descriptors:** sampled-image descriptors and image views point at the **decoded** plane. A `VkImageView` of the BC format becomes a view of the decoded plane with the matching swizzle.
  - For BC1 RGB (no alpha), force alpha to 1.
  - For BC4 and BC5, replicate channels as the format defines.
- **When to decode:** after every operation that writes the compressed plane:
  - `vkCmdCopyBufferToImage(2)` and `vkCmdCopyImage(2)` where the destination is BC. Also copies from a BC image *into* a BC image.
  - `vkCopyMemoryToImage` and `vkCopyImageToImage` (`VK_EXT_host_image_copy`, if exposed). There, decode on the CPU with the same reference code (`util/format` has BC decoders, `util_format_bptc`/`rgtc`/`s3tc`) or mark the image dirty and decode on the next use; the CPU route is simpler and exact.
  - `vkCmdClearColorImage` is not allowed on compressed formats, so there is nothing to do.
  - **Record:** a barrier (transfer write → compute read), the decode dispatch over exactly the written region (in blocks, per mip and layer), then a barrier (compute write → whatever the app's next barrier expects; the safe choice is all-commands read).
- **Reads:**
  - `vkCmdCopyImageToBuffer` from a BC image reads the **compressed** plane, so it is exact.
  - `vkCmdBlitImage` from a BC source reads the decoded plane; `VK_FORMAT_FEATURE_BLIT_SRC` is reported.
- **Format features:** BC formats report `SAMPLED_IMAGE`, `SAMPLED_IMAGE_FILTER_LINEAR`, `TRANSFER_SRC`, `TRANSFER_DST` and `BLIT_SRC`. No storage, no attachment, no `MUTABLE_FORMAT` views to non-BC formats beyond what the spec requires for size-compatible views. This matches native BC hardware.
- **Expose** `textureCompressionBC = true` on every arch where the decode path is enabled.
  - Keep native BC where `has_texture_compression_bc` is true; v15 may have it.
  - Add a drirc option `panvk_bcn_emulation` (default true) to switch emulation off for debugging.
- **Reference:**
  - RADV: `radv_image.c` (emulated ETC2/ASTC planes, `radv_is_format_emulated`) and `meta/radv_meta_astc_decode.c`.
  - ANV: `anv_image.c` and `anv_astc_emu.c`.
  - zenithblue `022` (the hidden decoded plane, its decode trigger list and its pitfalls).
  - This repo's patch `0191` (exact by default).
- **Research pass, 2026-12-20 (Opus 5.5, read-only in Mesa; owner's request before coding):**
  - **Decode speed is settled** (D-0015 "Rewritten"): a full 2048x2048 level decodes in 0.36-0.47 ms (BC1-BC5, at the fetch-and-store floor), 0.66-0.87 ms (BC7) and 0.74-1.08 ms (BC6H) on Mali-G1. A whole mip chain is about 1.33 times that. Uploads are not decode-bound; RAM is the cost of the exact path.
  - **Async overlap is already there on CSF:** PanVK (v10+) has one queue family (graphics, compute, transfer) with 2 queues; each queue has a vertex/tiler, a fragment and a compute subqueue, and a barrier makes only the destination subqueue wait (`csf/panvk_vX_cmd_buffer.c`). The decode is a compute dispatch, so it runs on the compute subqueue next to earlier fragment work; it stalls rendering only through the barrier that hands the decoded plane to sampling. **So:** emit the decode's barriers with exact stages (copy -> compute, compute -> the stages the app's next barrier names), never ALL_COMMANDS on the fragment side. A transfer-only queue family to trigger DXVK's async upload path is possible later; whether DXVK uses it with our queue layout is **not checked**.
  - **Fewer passes per upload:** the decode can read the uploaded blocks straight from the copy's source buffer and write both planes (raw blocks as a `R32G32(B32A32)_UINT` storage view, texels to the decoded plane) in one dispatch: one barrier and one read of the raw plane less per upload. Small win (the raw plane is 1/4 to 1/8 of the decoded one); do it after the plain path passes CTS.
  - **Transaction elimination does not apply:** PanVK checksums only single-layer 2D colour attachments, level 0 (`panvk_should_checksum`, `slices[0].crc`), never storage images, and CRC with AFBC is off on v14 (`pan_image_view_can_crc`). A decode writes new texels (a new texture), so a CRC match would be rare anyway.
  - **Recommended design (exact, the default):** as above; decoded plane in the exact formats (RGBA8 for BC1/2/3/7, R16/RG16 UNORM or SNORM for BC4/5, RGBA16F for BC6H), written by `vk_texcompress_bcn` on the compute subqueue after every write to the raw plane, raw plane kept (DXVK sets TRANSFER_SRC). RAM, raw plus decoded per texel: BC1 4.5 B (9x the BC data), BC2/BC3/BC7 5 B (5x), BC4 2.5 B (5x), BC5 5 B (5x), BC6H 9 B (9x); mips add a third. The low-RAM paths are D-0017, behind options, each gated by the GPU's feature bits.
- **Done when:**
  - `dEQP-VK.texture.compressed.*bc*`, `dEQP-VK.image.*bc*` (sample) and `dEQP-VK.api.copy_and_blit.*bc*` (sample) pass.
  - A DXVK game's textures look right (Phase 8).
- **Done 2026-12-20 (Opus 5.5, high):** patch 0043, `panvk: emulate the BC formats with a hidden decoded plane`. The first half of "Done when" holds (CTS below); the DXVK game waits for Phase 8.
  - **Where:** `panvk_bcn.h` (new: the path per format, `PANVK_BCN_EXACT` or `NONE`, the hidden format, which views see the hidden plane, the features and usages an emulated format offers), `panvk_physical_device.c` (`bcn_needs_emulation`: no native BC per `pan_query_compressed_formats`, arch >= 10, drirc `panvk_bcn_emulation`, decoder built), `panvk_image.c` (plane 1 with its own modifier), `panvk_vX_image_view.c` (view redirection), `panvk_vX_device.c` (helper init/finish), `panvk_vX_cmd_meta.c` (`cmd_bcn_refill` after the copies). The decoder is only built with glslang, hence `PANVK_HAVE_BCN_DECODER`; without it BC stays as before.
  - **Choices against the text above:** (1) The raw plane is plane 0 in the BC format itself (the decoder views it as `R32G32(B32A32)_UINT`, as the spec allows for size-compatible views), so copies, `CopyImageToBuffer` and BC-to-BC copies are the driver's existing paths with no change. (2) One barrier, copy write -> compute sampled read, and **none after** the decode: it is recorded inside the copy command, and the application's own barrier from COPY waits for the compute subqueue (the decode included) and invalidates the texture caches (ANV's ASTC order). So fragment work keeps running during uploads, as the research pass asked. (3) No host image copy for emulated formats (RADV's choice for its ETC2/ASTC), so nothing to decode on the CPU; Vulkan 1.4 does not require it for BC (`api.info.format_properties` passes). (4) No 1D, no sparse residency, no block-texel views, no disjoint, no external memory, optimal tiling only (RADV's limits). (5) No swizzle tricks: the decoder stores BC1 RGB with alpha 1 and BC4/BC5 with the format's zero channels, so the views need no swizzle of their own. (6) The plane-1 modifier is U-interleaved when the decoded format allows sampler and storage use, else linear; never AFBC (the decode writes storage). The one-pass "decode from the copy's source buffer" idea is not done: the copy is 0.15-0.29 ms of a 1.1-1.6 ms upload.
  - **Hooks for D-0017:** a new path is an enum value in `panvk_bcn.h`, its hidden format, its view rule and a case in `cmd_bcn_refill()`; the copy hooks, image layout and view code stay.
  - **Test:** `tools/bcn-test/bcn_upload.c` (`run.sh upload-panvk`, `upload-lvp`, `upload-bench`): 16 formats (BC1-BC7, SRGB included), a 61x45 2D array (6 levels, 3 layers) and a 29x21x5 3D image (5 levels). Full upload, then partial updates (longer `bufferRowLength`, a region reaching the edge, an interior region over two layers), a BC-to-BC copy at an offset and a `R32G32(B32A32)_UINT`-to-BC copy into mip 2 past the edge. Every texel of every level read through the BC view (and the SRGB view) against a CPU reference (`bcn_ref.h`, the reference of `bcn_test.c`, now shared), the blocks read back, mip 1 blitted. **PanVK: 0 wrong of 32 images.** lavapipe passes with `approx`: its S3TC/RGTC decoders are 8-bit and truncate (up to 2 steps off; BC6H/BC7 exact), the blocks must still be exact. `bcn_test` 110/110 still bit-exact on both after the refactor.
  - **Memory (measured):** 5.1x to 15x the blocks, by format and size: 2048x2048 mip chain BC1 9.2x (25.7 MB for 2.8 MB of blocks), BC7 5.1x (28.5 MB for 5.6 MB). Small images pay alignment (3D 29x21x5 BC1 15x).
  - **Speed:** `vkCmdCopyBufferToImage` of a 2048x2048 mip chain, 8 images per command buffer (a loading screen's shape), per image: BC1 1.14 ms, BC7 1.60 ms; the copy of the blocks alone 0.15 / 0.29 ms; without emulation (`panvk_bcn_emulation=false`, a measurement only) the copy into a BC image is 0.26 / 0.35 ms. One image per command buffer measures 1.4-3.5 ms, dominated by idle clocks and per-submit cost, not by the decode.
  - **CTS (guest, `vk-default/d0016.txt`):** every vk-default case naming a BC format (1 in 8 of `copy_and_blit`) plus `api.info.format_properties` and `image_format_properties`, 6389 cases: **4659 pass, 16 fail, 1714 not supported**, no crash. Not supported: 1D images, sparse, indirect copies (PanVK has no `COPY_IMAGE_INDIRECT_DST` for any format), `VK_EXT_filter_cubic`, exclusive compute/transfer queues, buffer views of BC. The 16 failures are `memory.zero_initialize_device_memory.image_transition.bc1_rgba_unorm_*`, and they are **not D-0016's**: 241 of the 496 `zero_initialize_device_memory` cases fail on this guest for plain formats and buffers too (depth, R16, RGBA32F, 4 MiB host-visible buffers), so memory PanVK reports as zero-initialized is not zeroed here (open item below). Even with zeroed memory BC1 and BC6H would still fail: a zero BC1 block decodes to opaque black and a zero BC6H block to (0, 0, 0, 1), while a zero hidden plane reads alpha 0 (BC2/BC3/BC7 zero blocks decode to all zeros; BC4/BC5's R16/RG16 planes read alpha 1 anyway). The fix is a decode of the range on a barrier from `VK_IMAGE_LAYOUT_ZERO_INITIALIZED_EXT`.
  - **Open:** (a) `VK_EXT_zero_initialize_device_memory` does not hold on this guest for any format (Sonnet high to find whether kbase, the BO cache or the Pave allocator hands back dirty pages); (b) the BC1/BC6H zero-init decode on the barrier above, after (a); (c) `dEQP-VK.image.*bc*` had no cases in vk-default beyond the ones counted; (d) a full `copy_and_blit` BC pass (19332 cases) when a long run is fine.

#### D-0017: BCn into AFBC (lossless), plus optional lossy transcode
- **State 2026-12-23 (Mesa branch `pave/bcn-2x`, results in [BCN-2X.md](BCN-2X.md)); it replaces what the older notes below say about memory.** Not installed, not pushed.
  - **Lowmem** (opt-in, `panvk_bcn_lowmem`): every BC format but BC6H SFLOAT takes 2.00x of its blocks with TRANSFER_SRC. BC1 and BC4 UNORM become ASTC blocks from which the original comes back bit for bit; the others keep their blocks next to ASTC, EAC or ASTC HDR.
  - **Exact** (default): BC1 without alpha and BC6H take 7x instead of 9x, uploads 16 to 53 % less GPU time, not one texel changed.
  - **Exact and packed** (new, opt-in, `panvk_bcn_pack`): AFBC with repacked storage that the driver owns does work, against the note below. 2 to 5x with the blocks, 1.2 to 2.2 times the frame rate in the D3D11 scene.
  - BC6H UFLOAT in lowmem got a second line of colours per block and lost its wrong colours (still 2.00x); it now adds about the error BC6H itself made.
  - Open for the owner: whether packed becomes the default.
- **AFBC (lossless):**
  - Decode with a **fragment** pass into an AFBC-compressed RGBA8 decoded plane instead of the compute decode into a plain image.
  - AFBC is lossless, so the result is still exact, with less bandwidth when the games sample it. **Not less memory:** the AFBC body is allocated at the full uncompressed size (`src/panfrost/lib/pan_afbc.h`: "The AFBC body is the same size as the original linear resource"), plus the headers; checked 2026-12-19. Saving RAM with AFBC would need driver-owned, repacked storage, which app-bound Vulkan image memory does not allow.
  - PanVK already renders to AFBC. Storage writes to AFBC from compute are not possible, which is why this decode is a fragment pass.
  - Default: on, when the decoded format supports AFBC on the arch (`pan_query_afbc`). Otherwise fall back to D-0016's compute decode.
- **Lossy transcode (opt-in, for memory):** drirc option `panvk_bcn_transcode = none | astc`.
  - The decoded plane becomes ASTC 4x4 (LDR, sRGB where needed), or ASTC 4x4 HDR for BC6H when the GPU supports `textureCompressionASTC_HDR`.
  - This is the inverse of what PC drivers do: Mesa's GL `st_texcompress_compute` turns ASTC into BC. It saves memory on big texture sets at a small quality cost.
  - **Off by default.** Exact is the default (repo patch `0191`).
  - The encoder is our own compute shader (owner's rule, 2026-12-19: no code from other projects, ideas and published numbers only); see the 2026-12-20 research pass below for which formats need one.
- **Research, 2026-12-19 (Opus 5.5, owner's request: least RAM, best performance):**
  - **This GPU (feat_probe, `TEXTURE_FEATURES_0` = `0xc7fe001e`):** no BC at all (bits 7-16 clear, checked per format: PanVK tests each format's bit); native ETC2/EAC (bits 1-4, 17-19), ASTC 2D/3D LDR and HDR (20-23) and **AFRC** (bit 25, `pan_query_afrc` = 1). PanVK does not use AFRC yet.
  - **AFRC is the lossless-looking RAM lever AFBC is not:** fixed-rate, so the allocation really shrinks (16, 12 or 8 bpp instead of 32). zenithblue (`patches/csf-v11/150,151,180,185`, Mali-G615) decodes through a fragment pass into AFRC shadows: at 16 bpp BC1/BC7 PSNR against the source image is unchanged (35.03 -> 35.04 dB, 38.75 -> 38.73 dB); 12 bpp for BC1/BC2, 8 bpp for BC1 RGB and BC7 (BC7 39.82 -> 39.32 dB vs source, max error 40 LSB vs exact). Not bit-exact.
  - **Transcoding to formats Mali samples natively** (RAM equal to the BC data or 2x):
    - zenithblue "lowmem" (`197, 200, 206, 212, 217, 218`, on by default there): BC1-BC5 -> ETC2/EAC (same size as the BC data), palette-based GPU encoders, PSNR -0.1 to -0.7 dB (colour) and up to -4 dB (BC4 SNORM) against the exact decode; BC6H UF16 -> ASTC 4x4 HDR opt-in (own encoder, checked bit for bit against Arm's decoder; ASTC HDR filters at half rate); BC7 stays exact or AFRC. **Their repo has no licence: ideas and numbers only, no code.**
    - JimVulkan/mali-panvk (**MIT**, `src/compiler/glsl/bc_decoder.glsl`, `src/panfrost/vulkan/panvk_bc_emu.c`, commit 8f4647a): one invocation per block; BC1/BC2/BC3 -> ASTC 4x4 by *repacking* (BC1 keeps its endpoints and indices: near-lossless; varying alpha needs a dual plane with coarser endpoints), BC7 -> ASTC 4x4 decode and re-encode (their RADV variant with a mode/endpoint search: 39.1 dB against the exact BC7 decode, astcenc -fastest 38.9, 2.2x the upload time of their BC3 path), BC4/BC5 -> EAC. README: emulated BC7 as ASTC is "visibly lossy" (`PANVK_BC7_COMPACT=1`, off by default).
    - faux123/panvk-faux123-driver-ace: binary releases only, no source.
  - **Generic GPU ASTC encoders:** niepp/astc_encoder (MIT, HLSL, single partition, LDR only) and its GLES port Knifethrower/GPU-ASTC (no licence of its own for the port; within 1-2 dB of astcenc fast on smooth images). No GPU ASTC HDR encoder with a usable licence was found. BC-aware transcoding (JimVulkan, zenithblue) beats a generic encoder: it starts from the BC endpoints instead of searching.
  - **Dropping the raw BC plane:** zenithblue drops it only when the image has no `TRANSFER_SRC` usage. **DXVK sets `TRANSFER_SRC | TRANSFER_DST` on every texture** (`src/d3d11/d3d11_texture.cpp`), so that rule never fires under DXVK. Reads of the raw blocks come from copies out of a BC image (BC to BC copies, BC to buffer readback, BC to uint reinterpretation); BC to BC copies of the same family could copy the decoded planes instead. So dropping it is safe for sampling, not for the spec; it needs a fallback (keep, or re-create on first read) and saves only 1x of 5x-9x.
  - **Owner's rule (2026-12-19): no code from other projects.** Study what they do, then write our own and make it better. The JimVulkan benchmark was dropped (not run); its harness was deleted. Patch 0042's Granite code was rewritten as ours and squashed, 2026-12-20 (D-0015 "Done"): no commit holds it any more.
- **Research pass, 2026-12-20 (Opus 5.5, read-only in Mesa plus one measured test-only prototype; owner's request before coding):**
  - **AFRC from a fragment decode: possible, with rules** (`src/panfrost/lib/pan_afrc.h`, `pan_mod.c`, `pan_desc.c`):
    - AFRC images "can only be rendered or textured from": no storage reads or writes, so the decode into AFRC must be a **fragment pass** (tile writeback compresses). Host-transfer usage is out too.
    - Formats: **8-bit RGB(A) only** (R8, R8G8, R8G8B8, R8G8B8A8, sRGB included) and R10G10B10A10. **No half-float, no 16-bit**: BC6H cannot go to AFRC, nor BC4/BC5 at the exact 16 bits (only as R8/RG8, which is no longer exact).
    - Rates: coding units of 16, 24 or 32 bytes. RGBA8 uses 4x4 clumps, so 8, 12 or 16 bpp; R8 8x8 (2-4 bpp); RG8 8x4 (4-8 bpp). 64 clumps per paging tile ("rot" layout: 32x32 texels for RGBA8, or "scan"); buffer alignment 1024 (16 B), 512 (24 B) or 2048 (32 B); 2D and 3D.
    - v10+ render target: the `AFRC_RGB_RENDER_TARGET` descriptor (block size, AFRC format, writeback/internal format, sRGB, base, row and surface stride), `GENX(pan_emit_afrc_color_attachment)`; textures: `pan_tex_emit_afrc_payload_entry`. Gate on `pan_query_afrc()` (v10+ and `TEXTURE_FEATURES_0` bit 25; set on this phone).
    - **PanVK has no AFRC code at all** (gallium panfrost has the modifier path). D-0017 must add AFRC as a modifier choice for the hidden plane only (never for app images; no `VK_EXT_image_compression_control` needed), a meta fragment pass per mip and layer, and the sampled view on it.
    - **Partial updates:** a render tile that a sub-region upload covers only partly would preload (decompress) and recompress its other texels, lossy each time. So always re-decode whole render tiles from the raw plane (it is kept), never preload an AFRC plane.
    - **Speed:** a fragment shader decodes one texel per invocation, the layout measured at 0.82 ms (BC1) and 1.6-1.8 ms (BC7) per 2048x2048, against 0.44/0.67 with the shipped compute layouts. Two passes (compute decode into a reused scratch image, then a fragment copy into AFRC at about the 0.4 ms floor) may be faster; measure both.
  - **Subgroup-cooperative BC6H/BC7 (measured, `tools/bcn-test/bc7_coop.comp`, test only, bit-exact):** one block per 16-wide warp, lane j < 6 decodes endpoint j, the lanes share them.
    - With `subgroupShuffle(e, 2 * subset)` (per-lane index): 7.0 ms. Mali's CLPER takes only a warp-uniform lane (or xor/rotate/shift), so NIR lowers a per-lane shuffle to a loop over 16 lanes (`pan_nir_lower_subgroups.c`).
    - With six `subgroupBroadcast(e, 0..5)` (one CLPER each): **2.25-2.29 ms; Kraid 37 registers, 470 static cycles**, against the plain one-texel decoder's 1.6-1.8 ms (29-43 registers) and the shipped one-block-per-2-lanes decoder's 0.67-0.87 ms (64 registers). Fewer registers, but slower: in a one-block warp the plain decoder runs only that block's mode, straight-line, which is cheaper than generic field-offset code plus broadcasts. **Not worth it for the compute decode**; it would only matter for a one-texel fragment decode (AFRC), and there it lost too. BC6H was not prototyped (same structure, same verdict expected).
  - **RAM, bandwidth and quality per path** (raw blocks kept in every path: 0.5 B/texel for BC1/BC4, 1 B for the rest; "x" is the total against the BC data alone; sampling bandwidth is the decoded plane's bpp):

    | Path | BC1 | BC2/BC3 | BC4 | BC5 | BC6H | BC7 | Quality |
    |---|---|---|---|---|---|---|---|
    | Exact (D-0016) | 4.5 B, 9x, 32 bpp | 5 B, 5x, 32 bpp | 2.5 B, 5x, 16 bpp | 5 B, 5x, 32 bpp | 9 B, 9x, 64 bpp | 5 B, 5x, 32 bpp | bit-exact |
    | Near-exact 8-bit (R8/RG8 for BC4/BC5 UNORM) | | | 1.5 B, 3x, 8 bpp | 3 B, 3x, 16 bpp | | | at most 1/2 LSB of 8 bits off |
    | AFRC 8 bpp (12/16 bpp for more quality) | 1.5 B, 3x | 2 B, 2x | 0.75 B, 1.5x (R8 2 bpp) | 1.5 B, 1.5x (RG8 4 bpp) | not possible | 2 B, 2x | lossy; zenithblue's numbers: -0.5 dB at 8 bpp (BC7), unchanged at 16 bpp; **measure ours** |
    | Native repack: BC1 -> ASTC 4x4 | 1.5 B, 3x, 8 bpp | | | | | | near-lossless: BC1 endpoints and 2-bit indices kept, weights 21/64 and 43/64 instead of 1/3 and 2/3 (at most about 1.3/255 off); 3-colour blocks with transparent black need a second partition |
    | BC4/BC5 -> EAC R11/RG11 | | | 1 B, 2x, 4 bpp | 2 B, 2x, 8 bpp | | | lossy re-encode (16 tables x multipliers search per block); zenithblue: down to -4 dB for BC4 SNORM; measure |
    | BC7 (and BC2/BC3) -> ASTC 4x4 re-encode | | 2 B, 2x | | | | 2 B, 2x, 8 bpp | lossy; JimVulkan: 39.1 dB vs exact, "visibly lossy"; 2.2x their upload time |
    | BC6H -> ASTC 4x4 HDR | | | | | 2 B, 2x, 8 bpp | | needs our own HDR encoder (none with a usable licence exists); hardest; HDR ASTC filters at half rate |

  - **Owner's decision, 2026-12-20:** agreed to the design below: BC1 -> ASTC, BC4/BC5 -> EAC (or 8-bit R8/RG8 if EAC loses too much quality), BC2/BC3/BC7 -> AFRC (pending our own quality measurement), exact decode stays the default.
  - **Recommended design (exact stays the default):**
    1. D-0016 exact path first (above); it is the reference everything else is measured against.
    2. `panvk_bcn_lowmem` option, per format, each gated by the GPU's feature bits (`pan_query_afrc`, the ASTC LDR/HDR and ETC2/EAC bits of `TEXTURE_FEATURES_0`), falling back to exact:
       - BC1 -> ASTC 4x4 repack (3x instead of 9x, near-lossless, a bit transform about as cheap as the decode): the best RAM for the quality.
       - BC4/BC5 -> R8/RG8 (3x instead of 5x, half an 8-bit LSB) or EAC (2x, lossy): measure EAC's PSNR before choosing.
       - BC2/BC3/BC7 -> AFRC RGBA8 at 12 or 8 bpp (2x instead of 5x) by a fragment pass, if our PSNR measurement matches zenithblue's; otherwise an ASTC re-encode of our own.
       - BC6H: the worst case (9x). Options: B10G11R11 UFLOAT for BC6H_UFLOAT (5x, lossy: 6/5-bit mantissas), or our own ASTC HDR encoder (2x) as a project of its own. No AFRC.
    3. First D-0017 step: a PSNR harness in `tools/bcn-test` (real BC textures, exact decode as the reference) to put our own numbers in the quality column before any path ships.
  - **Not done in this pass:** no AFRC or repack code; AFRC quality not measured on this GPU; DXVK's queue choice not checked; BC6H cooperative not prototyped.
- **First step done, 2026-12-20 (Opus 5.5, high): the quality harness, and the numbers for every path that needs no driver code.**
  - **Tool:** `tools/bcn-test/bcn_psnr.c` with `bcn_lowmem_ref.h` (`PW_SSH=... tools/bcn-test/run.sh psnr`, about 3 minutes in the guest). Four 1024x1024 crops of the guest's wallpapers (`Next` light and dark, Fedora 45 day and night), encoded to BC with Mesa's own util/format encoders. BC4 is their luminance, BC5 a normal map made from it, BC1_RGBA a cut-out (the darker half transparent). Our encoders write the ASTC and EAC blocks. The Mali's texture unit decodes them (`texelFetch` into a float buffer). They are compared with the exact decode (`bcn_ref.h`). `random` adds random BC1 blocks of every kind.
  - **Our blocks mean what we think:** the GPU's decode equals the encoder's own model on every texel of every image and of the random blocks (1-partition, 2-partition with the spec's partition hash, mixed CEM classes 4+8 and 8+12, dual plane, trit weights). So the encoders are the bit-exact reference for the GPU shaders still to write.
  - **ASTC decode mode matters:** with the default FP16 decode, the Mali gives C/65536 truncated to 11 significant bits, so an endpoint of 162 samples as 161.49 and rounds to 161. With `VK_EXT_astc_decode_mode` R8G8B8A8_UNORM, which PanVK has (`astc.narrow`), it gives round(C * 255 / 65535), and the endpoints come back exact. **The hidden ASTC plane's views must set the narrow mode** inside the driver.
  - **BC1 -> ASTC 4x4 repack** (narrow decode, against the exact decode):

    | Image | Four-colour and three-colour blocks | Loss against the source |
    |---|---|---|
    | next / next-dark / f45-day / f45-night | 56.8 / 60.8 / 56.8 / 58.7 dB, **max 1 LSB**, 5-14 % of texels 1 off | 37.71 -> 37.67, 39.71 -> 39.66, 35.36 -> 35.16, 40.23 -> 40.17 dB |

    The 1-LSB step is ASTC's 21/64 and 43/64 instead of 1/3 and 2/3; three-colour blocks without black are exact apart from rounding (weights 0, 32, 64 in trits).
  - **BC1 cut-out blocks (three colours plus transparent black):** 53 to 67 % of the blocks of the cut-out images. Two ways:
    - **Exact for transparent texels (the spec's rule, the default):** a 2-partition block. When one of the 1024 patterns puts exactly the transparent texels in one partition, it is a constant-black CEM 4 partition next to a CEM 8 line with 7-bit endpoints: **max 1 LSB**. That happens in 44 to 96 % of these blocks (fully transparent blocks included). Otherwise the second partition holds black and one more colour, with 5-bit endpoints: 44.6-46.4 dB on those blocks, **max 9 to 30 LSB** on opaque texels next to transparent ones. Whole images, opaque RGB: 49.2-56.0 dB, max 9-30 LSB; alpha and transparent texels exact.
    - **Option, not exact:** only the transparent texels' alpha counts, so a dual-plane block wins at cut-out edges. Opaque RGB: 54.1-57.3 dB, **max 4 LSB**. But transparent texels keep a colour of the line instead of black (up to 229 LSB off), which changes the colour fringe that bilinear filtering pulls in at cut-out edges. `BCN_BC1_FRINGE=1` in the harness. The owner decides whether to offer it.
  - **BC4/BC5 -> EAC R11/RG11 against -> R8/RG8** (errors in steps of 8 bits; R8/RG8 is CPU rounding of the exact 16-bit decode, not a GPU run):

    | Image | BC4 U/S EAC | BC4 R8 | BC5 U/S EAC | BC5 RG8 | Normal angle, EAC mean/max | RG8 mean/max |
    |---|---|---|---|---|---|---|
    | next | 63.9/63.8 dB, max 4.3/6.7 | 66.2-66.6 dB, max 0.43 | 60.2/61.6 dB, max 5.4/11.8 | 63.0-65.1 dB | 0.12/3.2 and 0.07/**18.9** deg | 0.10/0.37 deg |
    | next-dark | 60.1/59.4, max 6.9/18.2 | 68.7-70.5 | 58.9/58.4, max 8.7/17.5 | 64.9-68.1 | 0.11/7.7 and 0.06/**18.8** | 0.08/0.49 |
    | f45-day | 75.6/75.6, max 0.4 | 73.3 | 69.3/81.1, max 2.0/1.0 | 67.2-79.9 | 0.05/0.9 and 0.01/0.5 | 0.06/0.23 |
    | f45-night | 53.3/53.8, max 2.5, **30 % of texels off** | 59.7 | 49.2/49.4, max 5.8, **50 % off** | 59.9 | 0.48/2.9 | 0.15/0.28 |

    Our search tries the 16 tables, the multipliers whose span fits the block's range, and a few base values. Trying every multiplier and more bases (`BCN_EAC_FULL=1`) gains only 0.1-0.4 dB and is 17 times slower, so the loss is EAC's own. EAC beats 8 bits only on images with large flat areas (f45-day). It loses 3 to 10 dB on dark, smooth gradients (night: half the texels off), and it has outliers of up to 18 steps and 19 degrees on SNORM normal maps. R8/RG8 is never more than half a step off. Cost: EAC 1 B per texel for BC5 (2x the BC data with the raw blocks kept), RG8 2 B (3x); BC4 half of that. The CPU search takes 0.4-3.7 s per 1024x1024 channel on one core; a GPU version would need the same pruned search.
  - **Owner's choice needed** (the plan's "or R8/RG8 if EAC loses too much"): **recommended: R8/RG8 for BC4/BC5** (3x instead of 5x, near exact); EAC only if the extra third of RAM matters more than the losses above.
  - **Not measured yet:** AFRC for BC2/BC3/BC7 (needs AFRC in PanVK first: a render target and texture descriptor path for the hidden plane); BC7 -> ASTC re-encode (the fallback if AFRC loses); BC6H.
  - **Owner's choices (2026-12-20):** BC4/BC5 -> **R8/RG8** (not EAC). BC1 cut-outs **exact for transparent texels only**, no dual-plane/fringe option (the option was removed from the harness).
  - **BC1 -> ASTC 4x4 in the driver, done 2026-12-20** (patch 0044, opt-in: drirc/env `panvk_bcn_lowmem=true`; exact stays the default):
    - **Runtime:** `src/vulkan/runtime/bcn/bcn_bc1_astc.comp` (one block per invocation, 8x8 blocks per workgroup, spec constant 0 = BC1 alpha, 2D array and 3D variants) and `bcn_astc_tables.py` (trit packing, the 1024 2-partition patterns, and the search's 876 distinct black-partition sets). `vk_texcompress_bcn_transcode()` beside the decode: same views and push constants, the destination is an `R32G32B32A32_UINT` view of the ASTC plane (one texel per block); `vk_texcompress_bcn_can_transcode()` / `_transcode_format()`.
    - **PanVK:** `pdev->bcn_bc1_astc` (emulation on, `panvk_bcn_lowmem`, ASTC 4x4 LDR UNORM and sRGB supported); path `PANVK_BCN_BC1_ASTC` in `panvk_bcn.h` (hidden format ASTC_4x4_UNORM/SRGB, `panvk_bcn_store_format()`); the hidden ASTC plane is always **linear** (U-interleaved tiles of a compressed format differ from those of its UINT view, as for every compressed image PanVK copies); BC views of it set `astc.narrow` (the RGBA8 decode mode; sRGB is decoded that way anyway); the store view keeps `vk_image_view_init()`'s extent in blocks; `cmd_bcn_fill()` decodes or transcodes per path.
    - **Encoder fixes found on the way** (in `bcn_lowmem_ref.h` and the shader alike): BC1 endpoints expand as round(c * 255 / 31 or 63), not by bit replication (r = 3 is 25, not 24: it cost an LSB); on random blocks, a few transparent texels landed on the line partition (opaque) and opaque texels in the black partition took alpha 0 or 128. Now a transparent texel on the line costs more than any colour error (2^22), and opaque texels in the black partition use X only: **alpha is exact on every texel** (1 M random blocks, every image).
    - **Checks (phone, guest):**
      - `run.sh transcode`: the Mesa-built shader against `lm_bc1_to_astc`, steered random blocks of every case (four-colour, three-colour, black isolated, black not isolated, all black), BC1 RGB and RGBA, 2D array and 3D, whole image and a region at an offset: **0 wrong of 6771 blocks in all 8 runs**. A one-character mutation of the reference gives 1908 wrong, so the check bites.
      - `run.sh upload-lowmem` (`bcn_upload Mali lowmem`: BC1 texels against the transcode's model, sRGB views against the ASTC sRGB decode; every other format exact): **32 images, 0 wrong**; default `upload-panvk` still 32/0.
      - `run.sh psnr`: GPU == model on every texel; BC1 opaque images unchanged (56.8 / 60.8 / 56.8 / 58.7 dB, max 1 LSB); cut-outs: alpha exact, opaque RGB 55.2 / 52.9 / 51.8 / 48.0 dB, max 9 / 28 / 13 / 16 LSB.
      - **CTS `vk-default/d0016.txt`:** default **4659 pass / 16 fail / 1714 NS** (same as D-0016). Lowmem: **4515 / 160 / 1714**, no crash: the 16 zero-init cases plus **144 BC1 cases** (`blit_image.all_formats.color.2d.bc1_*`, `texture.compressed[_3D].bc1_*`), nothing outside BC1. They are the known loss: the CTS fills BC1 images with random blocks, and in random three-colour blocks the black texels almost never fit one of the 1024 patterns (903 k of 1 M random blocks), so opaque texels of those blocks are off by up to 255 (one CTS image: 66 of 3315 pixels off, threshold 8). Four-colour random blocks are at most 2 LSB off (ASTC's 21/64 and 43/64 with the widest endpoint spread). So lowmem cannot be conformant; it stays an opt-in.
    - **Memory (2048x2048 BC1 with mips, `bcn_upload bench`):** **25.7 MB -> 8.9 MB (9.20x -> 3.20x the blocks)**; BC7 unchanged at 5.09x. Small test images: 11.25x -> 3.97x.
    - **Speed:** copy into a 2048x2048 BC1 image with mips **37.6 ms** with lowmem against 0.61 ms exact at first, on the benchmark's random blocks (half need the pattern search). **Sped up 2026-12-20 (Opus 5.5, high; owner: "as fast as this silicon can"), patch 0045, same output bytes: 7.5 ms.** Transcoder alone, 2048x2048 one level (`run.sh tcbench`, BOTTOM_OF_PIPE stamps after 16 warm-ups, median of 24), before -> after: random RGB 24.6 -> 5.9, random RGBA 23.0 -> 4.3, four-colour 5.47 -> 0.65, f45-night cut-out 15.6 -> 2.7, next-dark cut-out 6.2 -> 1.1 ms. What did it, each step measured:
      - One subgroup per hard block (gathered in shared memory, lanes split the 876 candidates, one `subgroupMin` of `estimate << 10 | index`): random RGB 24.6 -> 12.8.
      - 8-bit dot products (IDPADD) for the counts instead of popcount: 12.8 -> 12.0 only. On v14 the compiler's statistics (`run.sh tcbench` prints them, `VK_KHR_pipeline_executable_properties`) count every instruction alike, so the slow unit was not the limit.
      - **Pruning, exact:** a black texel left on the line costs at least e3l. The candidates holding every black texel (per-texel candidate bit columns ANDed, `bcn_astc_cand_cols`) go first; their best U settles the block when below e3l, else only candidates missing at most U / e3l black texels can win or tie. Random blocks: about 105 of 876 candidates tried, 98 % settled by the first group; with alpha only the first group exists. 12.0 -> 6.0 (RGB), 17.5 -> 11.7 (RGBA).
      - **Spills:** run-time bit positions in the 2-partition encoder compiled to selects over the four words and spilled (RGB 19, RGBA 95, at 62 registers). A 96-bit shift register with fixed shifts: no spills, 52/54 registers; RGBA 11.7 -> 4.8.
      - Colour errors and estimates in float FMA (exact below 2^24), endpoint expansion by a float reciprocal (exact for all 5/6-bit codes), packed best key, 8-bit codes skip quantization, no candidate tables for workgroups without a search: the rest (four-colour 0.95 -> 0.65).
      - Checked: `run.sh transcode` 0 wrong in 8 of 8 runs; its steered blocks now include c0 at or near black, so the rare paths run (per RGB run 167 blocks need "one miss", 244 all). `upload-lowmem` 32/0; CTS d0016 unchanged (default 4659/16/1714, lowmem 4515/160/1714).
      - **Spike and patch 0047, 2026-12-20 (Opus 5.5, high; owner: time-boxed spike, then "turn it into patch 0047"):** the profile showed shared memory (8.6 KB) and the three workgroup barriers, not registers, cost about 0.3 ms per level even when no block needs the search. Patch 0047 drops both: a ballot lists the subgroup's blocks that need the search, each is shuffled to every lane and searched as before, the tables come from constant memory. Same output bytes. tcbench before -> after (median ms): random RGB 5.9 -> 5.0, RGBA 4.3 -> 3.8, four-colour 0.64 -> 0.38 (every opaque image of a real encoder is one-partition), cut-outs 2.74 -> 2.43 and 1.06 -> 0.78; **upload bench 7.5 -> 6.66 ms**. Checked: `run.sh transcode` 0 wrong in 8 of 8 runs plus edge sizes (1x1x1 to 33x65x2 blocks); `run.sh transcode` also runs `sgprobe` (size 16, min = max = 16, every subgroup whole in 1x1x1 to 128x128x1 workgroups; the shader works for any size anyway); PSNR of the GPU output equal to the reference (`TC_QUALITY=1 run.sh tcbench`); `bcn_upload` default and lowmem 32/0; CTS d0016 unchanged with the same failing cases. Measured and dropped (receipts on the `spike/bc1-speed` branches, Mesa and this repo): constant tables with shared memory kept (slower), two dispatches with or without a per-subgroup mask buffer (a second dispatch costs about 0.1 ms, a barrier 0.03 ms), 8x8, 4x4 and 32x32-block workgroups (slower or mixed), rare loops not unrolled (slower, RGBA spills), approximate searches (covering candidates only: helps random RGB only; first 512 candidates: f45 cut-out 2.43 -> 1.97 ms but -0.47 dB and 1839 blocks changed, against the owner's exact cut-out rule). Reasoned out, not built: deferred, cold-mip or async transcoding (moves the work, PanVK cannot see first use of a level), a content-keyed disk cache (reading 8.9 MB from flash costs more than the transcode), a fragment pass, render target or AFBC (ASTC is not renderable, AFBC has no compressed formats). No game BC1 data was found to histogram; Mesa-encoded opaque images need no search, the cut-outs 5-31 %.
      - Left: the shader runs at half occupancy (51-52 registers; the easy path alone needs 48). Other PanVK forks (looked up 2026-12-20 at the owner's request: JimVulkan/mali-panvk repacks BC1-3 into ASTC with "no quality search" and approximates the black entry; zenithblue-oss's lowmem maps BC1-BC5 to ETC2/EAC with a palette fit, 39-50 dB, and keeps raw blocks only lazily, with wrong copies/readback; FristOneRR maps BC1 to ASTC (2x) and BC4/5 to EAC) publish no transcode timings to compare and none keeps the output bit-exact to a reference.
  - **BC4/BC5 -> R8/RG8 in the driver, done 2026-12-20 (Opus 5.5, high), patch 0046:** under `panvk_bcn_lowmem` too. `bcn_rgtc.comp` with `BCN_RGTC_8BIT` writes each value as the spec's exact fraction rounded to 8 bits (UNORM, or SNORM in units of 1/127; no ties, the divisors 1, 5, 7 are odd), through `R8_UINT`/`R8G8_UINT` into a U-interleaved R8/R8G8 UNORM or SNORM hidden plane; the runtime offers it as a transcode (`VK_TEXCOMPRESS_BCN_BC4/BC5_*_TO_R8/RG8`, `vk_texcompress_bcn_transcode_store_format()`), PanVK as `PANVK_BCN_BC45_R8`.
    - **Checked:** `bcn_upload` lowmem (BC4/BC5 against the spec's values rounded to 8 bits, exactly): 32 images, 0 wrong; default 32/0. **CTS d0016 lowmem 4515/160/1714 unchanged: none of the 160 is BC4 or BC5** (they are the 144 BC1 cases and the 16 zero-init), so R8/RG8 passes every BC4/BC5 CTS case; default 4659/16/1714.
    - **Memory, 2048x2048 with mips:** BC4 14.5 -> 8.9 MB, BC5 28.5 -> 17.3 MB (raw blocks kept for copies). Upload unchanged, about 1 ms per image (`bcn_upload bench` now includes BC4 and BC5).
  - **AFRC measured on this GPU, 2026-12-20 (Opus 5.5, high; owner: "start on AFRC for BC2/BC3/BC7"), patches 0048-0049:**
    - **Tool:** `run.sh afrc` (`bcn_psnr.c` "afrc"): the exact BC2/BC3/BC7 decode (Mesa's util/format encoders and decoders) of the four 1024x1024 wallpaper crops is rendered by a fragment pass into an RGBA8 colour attachment that PanVK makes AFRC, then read back through the texture unit. The driver side is a test knob, `PANVK_AFRC_RATE=<bits per component>` (patch 0049, like gallium's `PAN_AFRC_RATE`): only images that are colour attachment and sampled alone. Rate unset gives PanVK's own AFBC, and the exact decode comes back (0 texels differ), which checks the harness.
    - **Bug found and fixed (patch 0048):** `pan_afrc_row_stride()` rounded the tiles per row down, so at widths that are not a multiple of 32 the partial last tile of a row overwrote the first tile of the next (1001x777: up to 222 of 255 off at every rate). Shared Mesa code, gallium too. After the fix, 1001x777, 33x65, 17x5, 3x3 and 1x1 targets are as good as whole images.
    - **Edges:** the hardware compresses whole 4x4 clumps, but the scissor stops fragments at the image edge, so the texels past the edge inside the last clumps keep whatever the tile buffer held and spoil those clumps (1001x777 at 16 bpp: 1958 texels off instead of 181). The fix is for the decode pass to render a framebuffer rounded up to 4x4 (the BC block grid, which is the RGBA8 clump grid), while the sampled view keeps the true size. The harness does this.
    - **Memory, 2048x2048 RGBA8 target:** AFBC 16.4 MB, AFRC 4.0 / 6.0 / 8.0 MB at 8 / 12 / 16 bpp, exactly. With the raw BC2/BC3/BC7 blocks kept (4 MB), and a third more with mips: exact 5.1x the BC data, AFRC 2x / 2.5x / 3x.
    - **Speed:** a 2048x2048 render pass (texelFetch of the source) takes 0.63-0.68 ms at every rate and with AFBC, so AFRC costs nothing extra to write.
    - **Quality**, four images, worst to best against the exact decode, then what is lost against the source image (the BC encoding itself is 34.8-40.6 dB from the source):

      | Case | 8 bpp | 12 bpp | 16 bpp |
      |---|---|---|---|
      | BC7 opaque | RGB 54.9-72.6 dB, max 20; source -0.08 dB | 66.8-99 dB, max 5; -0.01 | 77.5-99 dB, max 3; -0.00 |
      | BC7 smooth alpha | RGB 49.3-66.4, alpha 45.4-76.2, max 46; -0.27 | 55.9-99, 54.0-99, max 22; -0.06 | 65.5-99, 64.7-99, max 10; -0.01 |
      | BC3 smooth alpha | RGB 47.3-62.9, alpha 43.4-65.5, max 43; -0.34 | 52.4-82.5, 49.7-92.0, max 24; -0.05 | 58.4-99, 62.2-99, max 11; -0.00 |
      | BC2 smooth alpha | RGB 46.2-64.3, alpha 46.9-68.1, max 45; -0.49 | 52.4-78.3, 55.5-85.5, max 22; -0.06 | 58.6-99, 64.3-99, max 10; -0.00 |
      | BC3 cut-out alpha | RGB 41.9-58.7, alpha 37.1-49.0, **max 79**; **-1.54** | 50.1-66.6, 48.3-62.2, max 22; -0.13 | 55.8-75.6, 54.6-72.8, max 9; -0.01 |

    - **Verdict:** it matches zenithblue's numbers (16 bpp unchanged against the source; 8 bpp a fraction of a dB, BC7 -0.08/-0.27 dB here against their -0.5). So the plan's condition holds: BC2/BC3/BC7 go to AFRC, not to an ASTC re-encode. 8 bpp is the risky rate: up to 1.5 dB and 79 of 255 off in cut-out alpha, which an alpha test could show. 12 bpp loses at most 0.13 dB. The rate is the owner's call.
  - **AFRC path built, 2026-12-20 (Opus 5.5, high; owner: "12 bpp as a drirc option, then build the AFRC path"), patches 0050-0051:**
    - **Owner's choice:** 12 bpp, as drirc `panvk_bcn_afrc_bpp` (8, 12 default, 16; 0 keeps BC2/BC3/BC7 exact). It only acts with `panvk_bcn_lowmem=true`, which stays opt-in.
    - **Runtime (patch 0050):** `vk_texcompress_bcn_render()` and the BC1/BC2/BC3/BC7 decoders built as fragment shaders (`BCN_FRAG` in `bcn_common.h`). The decoder sources are unchanged, only `bcn_begin()`/`bcn_store()` get a fragment form: one fragment per texel, the texel to an RGBA8 UNORM attachment as byte / 255. One instanced draw per region, an instance per layer or 3D slice (firstInstance the first, `gl_Layer` from the vertex shader). The render area is the region rounded up to whole 4x4 blocks, so the edge clumps get real texels (the blocks' padding), not undefined ones.
    - **PanVK (patch 0051):** `PANVK_BCN_AFRC` for BC2/BC3/BC7 UNORM and sRGB, gated on v10+ and `pan_query_afrc()`. The hidden plane gets the rate's first AFRC modifier (rot layout); if the GPU refuses it for an image, it gets U-interleaved RGBA8. The refill renders on the fragment subqueue (`meta_gfx_start/end`) through an RGBA8 UNORM attachment view (the bytes of an sRGB plane kept), whose extent is rounded up to whole blocks. The barrier before the refill goes from COPY to the fragment shader's sampled read. The application's barriers name COPY, a stage of the fragment subqueue too.
    - **Partial updates:** PanVK preloads the parts of render tiles outside the render area (`border_load`), so those clumps are re-encoded from the plane. Measured: no drift. In every partial-update case not one texel outside the update differs from a single render of the final image, so the plan's worry about re-encoding loss did not show.
    - **Check, `run.sh afrc-driver` (`bcn_psnr.c` "afrc-driver"):** real BC2/BC3/BC7 images of the four photos go through the driver: whole 1024x1024, crops 1001x777, 33x65, 17x5, 3x3 and 1x1, two partial updates with no barrier between the copies, a BC7_SRGB image through its UNORM alias, and 2D arrays and 3D images with 2 levels (all layers in one copy, then one layer alone). Each is compared with the test's own AFRC render of the spec's exact decode at the same rate. **0 texels differ at 8, 12 and 16 bpp**, so the driver's quality is the measured one above. The test uses `bcn_ref.h` as the exact decode. Mesa's util S3TC unpack, which the measurement used, rounds the colour mixes otherwise, so BC2/BC3 differed by a step until that was changed. The measurement's dB figures are unaffected.
    - **bcn_upload:** default 32/0. In lowmem the blocks are exact; BC2/BC3/BC7 views are lossy on its random-noise blocks (max 0.2-0.4, AFRC's worst case); everything else is as before.
    - **CTS d0016:** default **4659/16/1714 with the same failing cases**. Lowmem **4299/376/1714**: the 160 failures of before plus **216 BC2/BC3/BC7 cases** (51 UNORM and 21 sRGB for each format, `texture.compressed[_3D]` and `blit_image`) on CTS's random blocks, the known loss; no crash, nothing else.
    - **Memory, 2048x2048 + mips:** BC3/BC7 28.5 -> 14.5 MB at 12 bpp (1024x1024 BC7 image: 5.0 MB exact, 2.0 / 2.5 / 3.0 MB at 8 / 12 / 16 bpp).
    - **Speed, upload bench (2048x2048 + mips, random blocks, ms per image):** BC3 1.18 -> 2.19, BC7 1.62 -> 2.76. The one-texel fragment decode costs about 1-1.2 ms more per texture than the compute decode, as the research pass predicted. This is a one-time cost at upload.
  - **First real game, 2026-12-20 (Opus 5.5, high; owner: "Skip the scratch refill, test real games with lowmem", 0 A.D. chosen from Fedora's repos), patches 0052-0053:** 0 A.D. 0.28 with its Vulkan renderer on the dev driver in the Plasma session, map `scenarios/arcadia`, `tools/bcn-test/game-0ad.sh` (timestamped log, system memory and the game's RSS every 5 s). Its textures are BC1 and BC3 (DXT1/DXT5 DDS). `PANVK_DEBUG=bcn` (patch 0052) logs the emulated BC images' memory by path. **It found the blocks plane (plane 0) at 2.5 times the blocks:** compressed images with transfer usage are `BLOCK_TEXEL_VIEW_COMPATIBLE`, so the modifier list gave them 64K interleaved, where every mip level takes whole 64 KiB tiles (218 MiB for 86 MiB of blocks in 361 images). **Patch 0053 makes plane 0 linear** (sparse images keep 64K): same upload speed, CTS and BC tests unchanged.

    | 0 A.D., 75 s on arcadia | exact, 64K blocks | lowmem, 64K blocks | exact, linear | **lowmem, linear** |
    |---|---|---|---|---|
    | peak BC memory | 682.8 MiB | 361.7 MiB | 560.1 MiB | **234.1 MiB** |
    | game RSS (mean) | 1836 MB | 1583 MB | 1596 MB | **1355 MB** |
    | system memory used (mean) | 8289 MB | 8070 MB | 8015 MB | **7849 MB** |

    The game starts in about 6 s in every mode and shows 60-61 fps (its vsync cap) at the start of the map. Lowmem's loss is not visible: screenshots of exact and lowmem differ less than two exact runs differ from each other (32.3 dB run to run from wind and units, 32.2-39.9 dB exact vs lowmem). Lowmem stays opt-in (owner).
  - **Straight from memory, no unread blocks, BC6H, 2026-12-22 (Opus 5.6), patches 0081-0083:**
    - **0081:** `CmdCopyMemoryToImageKHR` decodes from the address range it copies (`BCN_BUFFER` shader variants), without a barrier. An image without TRANSFER_SRC has no plane 0 (`panvk_bcn_keeps_blocks()`, `bcn_no_blocks`); sparse images keep it. AFRC images that keep their blocks still decode from them: the fragment decoders fetch a block per texel, and from memory BC7 took 3.04 ms instead of 2.86.
    - **0082:** BC4/BC5 UNORM in AFRC (R8, RG8 at 4 bits per component). On real normal maps it loses 20 dB against R8/RG8, so it only acts at `panvk_bcn_afrc_bpp=8`.
    - **0083:** BC6H UFLOAT as E5B9G9R9. SFLOAT stays exact, RGB9E5 has no sign.
    - **Quality against the exact decode** (`bcn_upload Mali quality`, 60 DDS files of 0 A.D.; BC5, BC6H and BC7 encoded from them):

      | Format (images) | lowmem | worst image | texels over 2/255 off |
      |---|---|---|---|
      | BC1 (31) | 57.6 dB | 54.0 dB | 0.03 % |
      | BC3 (27), 8 / 12 / 16 bpp | 37.9 / 45.5 / 52.2 dB | 29.5 / 36.4 / 43.0 dB | 37.7 / 13.5 / 3.3 % |
      | BC4 (27), R8 / AFRC | 69.9 / 46.8 dB | 61.7 / 36.7 dB | 0 / 2.7 % |
      | BC5 (7), RG8 / AFRC | 62.1 / 42.8 dB | 61.6 / 35.3 dB | 0 / 17.9 % |
      | BC6H UFLOAT (7), on v/(1+v) | 71.8 dB | 70.2 dB | 0 % |
      | BC7 (7), 8 / 12 / 16 bpp | 46.5 / 54.8 / 64.9 dB | 33.1 / 40.2 / 47.0 dB | 13.3 / 1.1 / 0.07 % |

    - **Upload, 2048x2048 + mips, ms per image, old to new without TRANSFER_SRC:** exact BC1 1.01 to 0.59, BC3 1.08 to 0.64, BC4 1.10 to 0.54, BC5 1.05 to 0.61, BC7 1.60 to 1.34. With TRANSFER_SRC the exact path is unchanged. Lowmem's BC1 transcode stays at about 6.5 ms.
    - **Why 2x is out of reach for BC1 with TRANSFER_SRC today:** the blocks must stay readable bit for bit (1x), and the smallest format that holds BC1 without a visible loss is ASTC 4x4, 8 bits per texel against BC1's 4 (2x). Together 3x.
    - **Design for 2x, not built:** an ASTC block from which the BC1 block can be computed back, then plane 0 can go. The 565 endpoints come back from the 7- or 8-bit ones, the indices from the weights, the flags from spare bits. It works for 99.86 % of the 2.1 million BC1 blocks measured. The 0.14 % whose black texels fit no partition pattern need an encoding of their own (coarse weights, the raw indices in the spare bits), which looks worse there. It also needs a read-back shader in every copy out of a BC1 image.
  - **Next session, 2026-12-22: [PROMPT-BCN-2X.md](PROMPT-BCN-2X.md)** (needs Opus 5.6 xhigh; Sonnet medium one step per session). Two goals from the owner, nothing of it built yet:
    - **Lowmem at 2x with TRANSFER_SRC, for every format but signed BC6H:** the blocks plus a format of the same size that the GPU samples (ASTC 4x4, ASTC HDR, EAC), or for BC1 and BC4 an ASTC block the original can be computed back from.
    - **Exact mode with as little memory and GPU time as possible, no fixed number, not one pixel changed:** the hidden plane becomes driver memory behind a fixed address (`KBASE_IOCTL_MEM_COMMIT`, untested), then: decode on first use, AFBC packed to its real size (AFBC takes every exact format on v10+), free the plane of unused textures, blocks in the unread alpha of BC6H and opaque BC1, BC7 and BC6H sorted by mode. Estimate, not measured: 2.5x to 4x in games instead of 4x to 9x. BC1 to BC5 already decode at the load/store floor, so less time mostly means decoding less.
  - **Next steps:** more games when the owner names them (each game needs the owner's yes). The scratch refill is skipped (owner). BC6H SFLOAT is still exact (no AFRC for half floats).
- **Done when:** the D-0016 tests still pass with AFBC on. With `astc`, games show textures with minor quality loss, and memory use for a known title drops by about 4×.

#### D-0018: geometry shaders and transform feedback on by default
- Flip the drirc default `panvk_enable_gs_xfb` to true for v10+.
- **Amendment 2026-12-18:** this cannot be a flip. PanVK has no `VK_EXT_transform_feedback` in this tree (7.9c's findings: Zink stays at GL 2.1 and ES 2.0), and Mesa needs it for ES 3.0. The step is a driver feature (the extension, and a way for geometry shaders to write streams), **Opus xhigh**, separate from the Fedora-mesa work. KWin and Plasma run on ES 2.0 meanwhile.
- First fix the GS imageLoad sync failure listed in `docs/CTS.md`, if it still happens on the fresh series.
  - **Checked 2026-12-20 (dev driver, patch 0053, `panvk_enable_gs_xfb=true pan_enable_vertex_pipeline_stores_atomics=true`; without the second the cases are not supported):** the old failure is gone: all `*_read_image_geometry` cases with `barrier` in `synchronization` and `synchronization2` ran, 1338 pass, 0 fail, the rest not supported (8434 cases). **The next case hung:** `dEQP-VK.synchronization2.op.single_queue.binary_semaphore.write_blit_image_read_image_geometry.image_128_r32_uint` hit deqp's watchdog (16:31:56) and the process was killed; the phone kept running (Android uptime 43 h; the guest's `/proc/uptime` is proot-distro's fixed fake, 124.08 s, useless for reboot checks). Alone it passes (30 of 30). Rerun of all 10131 with the phone idle: the same case hung again, after the same 8434. **Cause, fixed in patch 0054 (our kbase sync provider):** the runtime asks "is this binary payload's signal submitted?" with a timeline wait on point 0, and our provider read point 0 as a value already reached. deqp shares one device across cases, and an earlier wait-before-signal case had started the queue's submit thread; in this case `vkQueueSubmit()` then moved the semaphore's payload into a temporary before the submit thread had submitted the signal, the waiting batch waited on an object nothing signals, the submit thread stopped on that error, and `vkQueueWaitIdle()` waited forever. Not prefix-bisectable: the race needs the submit thread and loses on timing (it passed once with slower logging). Found from thread stacks (`eu-stack`) and a temporary event log in the provider. After the fix: all 10131 cases 2129 pass, 0 fail, 8002 not supported, 2 of 2 runs; full `synchronization` 5820/0 and `synchronization2` 8322/0, no crash; d0016 unchanged. **Sync check done.**
- **Transform feedback design (2026-12-20, Opus xhigh):**
  - **What the tree has:** PanVK runs geometry shaders through `src/poly` (the GS becomes compute: SW VS, main GS, then a rasterization VS; `launch_gs()` in `csf/panvk_vX_cmd_draw.c`). `poly_nir_lower_gs()` already makes the `count` and `pre` variants a GS with XFB needs, and PanVK compiles them, but `launch_gs()` never dispatches them ("count and pre are only needed for xfb/queries"). `poly_geometry_params` carries the XFB buffers, offsets, sizes, per-stream counters and overflow flags; `poly/cl/geometry.cl` has `poly_pre_gs()` and the XFB vertex addressing; `poly_nir_passthrough_gs()` builds a GS that passes a VS through and writes its XFB. A VS with `xfb_info` already gets its SW (compute) variant. Missing: the extension, its commands, the dispatches, the passthrough GS binding and the queries. `panvk_nir_make_compute_shader()` drops `xfb_info`.
  - **Approach: XFB on poly's GS path**, the way the tree's own comment says ("Transform feedback is layered on top of geometry shaders"). A pipeline with XFB always runs as GS: its own GS, or a passthrough GS for a VS alone. One mechanism covers GS streams, primitive counts, overflow and queries. Draws without XFB do not change. The cost (SW VS plus compute) only falls on XFB draws, which are rare in games and in Zink's GL use. The rejected alternative, gallium panfrost's VS-as-compute XFB pass (`csf_launch_xfb`), covers a VS alone, so a GS would still need poly.
  - **Steps**, each with its own patch and test:
    1. ~~Keep `xfb_info` and the buffer strides in the shader info of the VS and GS variants (before `panvk_nir_make_compute_shader()` clears it).~~ Done 2026-12-20, patch 0055: `struct panvk_xfb_info` in `panvk_shader` (plain copy, up to 128 outputs, serialized). Geometry sample 1/2 with GS on: 123/2/9, the 2 failures (`geometry.layered.cube.36_36_6.readback`, `cube_array.64_64_12.readback`) also fail without the patch (not in CTS.md before; look at them with step 3).
    2. ~~Passthrough GS: when the last pre-rasterization stage is a VS with XFB and there is no GS, build `poly_nir_passthrough_gs()` with a key from the VS outputs and XFB info, compile it through the GS path, cache it in the device by key, and bind it for the draw.~~ Done 2026-12-20, patches 0056 and 0057 (compile and cache per VS and primitive; **binding at draw time moves to step 3**, which has the topology and the dispatches; Kraid panicked on `ro_to_rw_poly`, now lowered to its source because the sink is the OOB address; test knob `PANVK_XFB_WIP=1` exposes the extension, removed in step 6; geometry sample unchanged at 123/2/9).
    3. ~~`launch_gs()`: when the GS has XFB or a GS-side query is active, dispatch `count`, the prefix sum when `gs_info.prefix_sum`, and `pre` before `main`. New `libpan` kernels wrap poly's prefix sum and `poly_pre_gs()`. Fill the XFB fields of the geometry params from the command buffer's state, and point them at a device scratch page when XFB is off.~~ Done 2026-12-20, patch 0058, with the passthrough binding from step 2 and the simplest Bind/Begin/End (state in `cmdbuf->state.xfb`; the pointers use the OOB sink when XFB is off; the offsets start at 0 and are not stored back). `panlib_prefix_sum_geom` builds but no tested case reaches it; indirect draws untested. With `PANVK_XFB_WIP=1` the transform-feedback group passes 155 (1/8) and 133 (the other 1/8) cases, 0 fail; most of the group is not supported because `VK_EXT_primitives_generated_query` is missing (13382 cases, step 5) or shaderFloat64.
    4. ~~Commands: `vkCmdBindTransformFeedbackBuffersEXT`; `vkCmdBegin/EndTransformFeedbackEXT`, which load and store the four byte offsets between the counter buffers and a per-command-buffer slot with CS loads and stores, with the barriers the counters need; `vkCmdDrawIndirectByteCountEXT` through a small `libpan` kernel that writes an indirect draw (vertex count = (counter - offset) / stride).~~ Done 2026-12-20, patch 0059 (also fixed a poly-heap flush bug: intermittent "heap size 0" overflow). Open: 4 `backward_dependency_indirect*` cases (indirect count draws on the GS path lose `gl_DrawID`) and `draw_indirect_counter_resubmit`.
    5. Queries: `VK_QUERY_TYPE_TRANSFORM_FEEDBACK_STREAM_EXT` (primitives written and needed per stream, from the poly counters) and `PRIMITIVES_GENERATED` per stream when a GS runs (the non-GS path already exists).
    6. Expose the extension (`transformFeedback`, `geometryStreams`, `transformFeedbackQueries`, `transformFeedbackDraw`, 4 streams, 4 buffers) on CSF v10+ behind `panvk_enable_gs_xfb`. The other limits and `transformFeedbackRasterizationStreamSelect` follow what poly supports, checked against CTS.
    7. D-0018 proper: default on for v10+ once the done criteria pass; then check Zink's GL and ES versions (3.x expected) and KWin. **Done 2026-12-20, patch 0062:** default on for v10+ (geometry options gated on `PAN_ARCH >= 10`); dev driver with no env or drirc: Zink (`GALLIUM_DRIVER=zink eglinfo -p surfaceless`, since the render-node-less EGL falls back to llvmpipe without it) reports GL 3.3 core and compatibility, ES 3.1 (was 2.1 / 2.0). **KWin not checked:** it needs the installed package and the owner's Pave session; check ES 3.x there. Open items from the steps, **all closed 2026-12-20**: the PG/TF two-draw cases and the flaky reads (patch 0064), `draw_indirect_counter_resubmit` (0063), `backward_dependency_indirect*` (0065); transform-feedback 0/40 1582/0. KWin check done: KWin on ES 3.1 composites about 44 % slower, so patch 0066 keeps `kwin_wayland` on ES 2.0 through drirc (cause open, Phase 7); package `1.pave2` built and tested (STATUS item 28). VS-only adjacency draws (30 `winding_*_with_adjacency` cases): patch 0072.
  - **Known gaps on the way:** `launch_gs()` asserts on multiview and multi-draw; CTS geometry cases may reach them, so they are either handled or the features that lead there are not exposed (`multiviewGeometryShader`). Tessellation is D-0022, so XFB comes from a VS or GS only for now.
  - **Test loop:** `dEQP-VK.transform_feedback.*` and `dEQP-VK.geometry.*` with GS on, plus the BC list d0016 and the sync groups for regressions.
- **Done when:** `dEQP-VK.geometry.*` and `dEQP-VK.transform_feedback.*` pass (sample 1/2). **Met 2026-12-22 with patches 0068 to 0080:** geometry 189 / 0 / 11 (all 200), transform_feedback 1/2 sample 34,362 / 0 / 32,497. Also closed: the 30 adjacency cases (0072), the cube readback failures (0068), the flaky "tiny kernel" pattern (0075: barriers for the transform feedback stage did nothing), and what CTS does not cover but `tools/gs-test check` does (0073, 0074, 0076, 0077). Record: STATUS item 29.

#### D-0019: `fillModeNonSolid`
- **Hardware:** Mali has no polygon mode; Arm's own driver reports it false. Emulate it with the geometry path that `src/poly` already provides for GS.
- **Mechanism:** when `polygonMode` is LINE or POINT and the pipeline has no GS, insert a **passthrough GS** (the `poly` passthrough lowering) that:
  1. Computes the triangle's window-space signed area from the three positions (after the perspective divide and the viewport transform).
  2. Applies `cullMode` and `frontFace` there, because the rasteriser no longer sees triangles.
  3. Emits a closed line strip (LINE mode) or three points (POINT mode).
  4. Carries the varyings through.
- **Details:** `lineWidth` (wideLines is supported), and depth bias for LINE and POINT modes. The spec applies depth bias to the triangle in these modes, so compute the triangle's depth slope in the GS and add it to `gl_Position.z` per vertex.
- **If the pipeline has a GS, or tessellation:** apply the same conversion inside the poly GS lowering at the point where triangles are emitted.
- **Dynamic polygon mode** (`extendedDynamicState3PolygonMode`): not exposed for now.
- **Reference:** `src/poly/nir/poly_nir_lower_gs.c` and the passthrough-GS lowering; Honeykrisp has *hardware* polygon mode (`hk_cmd_draw.c:1945`), so it is a reference only for the Vulkan state plumbing.
- **Done when:** `dEQP-VK.rasterization.polygon_mode.*` (or the current CTS group name; search for `polygon_mode`) and `dEQP-VK.draw.*fill_mode*` pass.

#### D-0020: `shaderCullDistance`
- **Port `src/asahi/compiler/agx_nir_lower_cull_distance.c` (MIT, Valve) to a common NIR pass**, `src/compiler/nir/nir_lower_cull_distance_to_discard.c`. It is exact:
  - For each cull plane, the vertex stage writes `distance >= 0 ? 1.0 : 0.0` as a varying with linear interpolation.
  - The fragment shader discards when that value is 0 and its screen-space derivatives are 0. By linearity, that means every vertex was culled.
- Move AGX to the common pass in the same patch, so the code exists once. That needs Asahi review upstream; for our series, keep AGX untouched and only add the common pass.
- **PanVK:** run the pass when the last pre-rasterisation stage writes cull distances. Report `shaderCullDistance = true` and `maxCullDistances = 8`, with `maxCombinedClipAndCullDistances = 8`.
- **Done when:** `dEQP-VK.clipping.user_defined.*cull*` passes.

#### D-0021: `multiViewport`
- **The hardware has a scissor array.** `Primitive Flags.Scissor array enable` exists in genxml v10–v14. PanVK has an `XXX` comment about switching to it (`csf/panvk_vX_cmd_draw.c:1145`). Panfrost applies the viewport transform in the vertex shader, so multiple viewports need:
  1. A per-viewport scale and offset table as a sysval/FAU array, indexed by `gl_ViewportIndex` in the lowered viewport transform.
  2. Per-viewport scissor rectangles (scissor ∩ viewport bounds) in the scissor array, with `Scissor array enable = 1`.
  3. The hardware must learn the viewport index per primitive. Find out how: `Layer index` exists as a varying slot (`Layer index enable`); the viewport index probably uses a matching special varying.
     - Check Arm's documentation or decode Arm's driver output for a draw with viewport arrays: run a test under Arm's driver with `pandecode`-style capture, or read the Arm public `Mali-G1` CSF register specs if available.
     - Record what you find in `docs/LESSONS.md`.
  4. Depth range per viewport: the `Viewport` struct has min/max depth for one viewport only. Apply the per-viewport depth range in the lowered transform and keep the hardware clamp at the union.
- **Limits:** `maxViewports = 16`, `viewportSubPixelBits` unchanged.
- **Fallback if the hardware path cannot be made to work:**
  - Emulate with the poly GS: replicate per-viewport draws with a per-draw scissor.
  - Expose it only if `dEQP-VK.draw.*multiple_viewports*` / `dEQP-VK.fragment_operations.*viewport*` pass.
  - Document the cost.
- **Done when:** `dEQP-VK.draw.*viewport*` (including `shader_viewport_index`), `dEQP-VK.pipeline.*.multiple_viewports*` and `dEQP-VK.clipping.*` pass.

#### D-0022: tessellation through `src/poly`
- **Model:** Honeykrisp. Read `src/asahi/vulkan/hk_cmd_draw.c` (search "tess"), `hk_shader.c`, `src/poly/nir/poly_nir_lower_tess.c` and `src/poly/cl/tessellation.cl`.
- **The draw becomes compute work followed by a draw:**
  1. Run VS and TCS as compute (poly lowers the VS to "VS as compute" with outputs in memory; the TCS runs per patch).
  2. The poly tessellator (CL, run as compute) generates the domain points and an index buffer.
  3. The TES runs as the hardware vertex shader over the generated vertices, indexed draw.
  4. A GS, if present, goes through the existing poly GS path.
- **PanVK already runs poly's GS path** (`panvk_enable_gs_xfb`), so the compute pre-pass infrastructure exists: CL precompiled kernels in `libpan`, poly sysvals, indirect draws. Tessellation adds the TCS and tessellator stages to it.
- **Expose:** `tessellationShader = true`, `maxTessellationGenerationLevel = 64`, `maxTessellationPatchSize = 32`, and the other limits as Honeykrisp does. Also `shaderTessellationAndGeometryPointSize` if point size works through it.
- **Done when:**
  - `dEQP-VK.tessellation.*` passes (sample 1/2).
  - vkd3d-proton reports FL 11_0 or higher without the override.
  - A DX11 game that uses tessellation renders (DXVK).

#### D-0023: `depthBounds`
- **Emulation:** in the fragment shader, read the stored depth of the current pixel and discard when it is outside `[minDepthBounds, maxDepthBounds]`.
  - The stored depth is the **attachment** value, not the fragment's own value.
  - Read it through tile-buffer reads (PanVK supports framebuffer fetch of depth via `nir_load_output` on depth / `VK_EXT_rasterization_order_attachment_access` paths).
  - Exactness is per spec: the test uses the value already in the attachment.
  - Costs: only pipelines with `depthBoundsTestEnable` pay.
- **Optional:** DXVK and vkd3d use it only when the game asks. Do it after the others.
- **Done when:** `dEQP-VK.pipeline.*.depth.*depth_bounds*` (or the current group) passes.

#### D-0024: `vertexPipelineStoresAndAtomics` on v10+
- Upstream enables it on v13+ behind the drirc option `pan_enable_vertex_pipeline_stores_atomics`. Find out why v10–v12 are excluded: an IDVS position-shader re-execution problem. Vertex shaders can run more than once per vertex under IDVS, so stores and atomics happen twice.
- **Fix:** for pipelines whose VS writes memory, turn off IDVS position/varying splitting (`Secondary Shader` off; run the VS once as a combined shader).
- Then enable it by default for v10+, and on v14.
- **Done when:** `dEQP-VK.binding_model.*vertex*` / `dEQP-VK.memory_model.*vertex*` (sample) pass, and vkd3d-proton reports FL 11_1.

#### D-0025: `shaderFloat64` (optional)
- Mesa has `nir_lower_doubles` with soft-fp64 (`nir_lower_fp64_full_software`), used by drivers without fp64 (Intel Gen12+ uses it in ANV).
- Enable it behind the drirc option `panvk_soft_fp64` (default off) until the `dEQP-VK.glsl.builtin.precision_double.*` sample passes.
- Few games need it; some compute and physics paths in DX11 games do.

#### D-0026: sparse on kbase (optional, late)
- **Possible design** (zenithblue's "shadow-tile sparse" study, `docs/KBASE-SPARSE-FEASIBILITY.md`):
  - Reserve a large VA range with `KBASE_IOCTL_MEM_ALLOC_EX` + `BASE_MEM_FIXABLE` / `FIXED` (CSF ≥ 1.2x).
  - Commit and decommit physical pages with `KBASE_IOCTL_MEM_COMMIT`. This gives residency in place, but **not aliasing**: the same physical page cannot appear at two VAs.
  - `MEM_ALIAS` can build immutable aliases of whole regions.
- **Outcome:** `sparseBinding` + `sparseResidencyBuffer` + `sparseResidencyImage2D` with `sparseResidencyAliased = false`. vkd3d-proton still won't report Tiled Resources Tier 1, because it requires Aliased, but **buffer** sparse helps a few titles and the override still works.
- Do this only after Phase 8 shows a game that needs it.

#### D-0027: incremental rendering on kbase (amendment 2026-12-17)
- **Problem.** Only the vertex/tiler group may use the tiler heap (patch 0022), and the tiler OOM exception handler is registered on the fragment stream, so it never runs for the vertex/tiler stream. A render pass that does not fit in the heap (at most 512 chunks, 1 GiB) is fatal. `docs/LESSONS.md`, "Heavy frames lost the device", has the evidence.
- **D-0027a, the feasibility check (right after gate G4, before Phase 5).** Answer on the phone: can a render pass larger than the heap be finished on kbase, and how?
  - Reproduce the failure first with one test program that overflows the heap on purpose. This is a fault test: ask the owner before running it.
  - Candidates: a tiler OOM handler in the vertex/tiler group that does the partial fragment pass itself; or another way to have one heap user across streams. One group with three streams was tried twice and only the first queue ran (`LESSONS.md`); do not repeat it without a new idea.
  - **Done when:** `docs/LESSONS.md` says which approach works, with a throwaway proof, or that none does. If none does, tell the owner: it puts Phase 8 (games) at risk.
  - **Unverified external leads (added 2026-12-19): verify against source and the live Mali-G1-Ultra / MT6993 (v14) kernel first.** None of this was tested by us. Check it before D-0027a, and before assuming the "MediaTek IO-page bug" in `LESSONS.md` ("One queue per kernel group").
    1. **Public kbase uAPI 1.38 sources** (1.38 corresponds to Arm's r54p1, e.g. r54p1-11eac0):
       - Arm Developer GPLv2 tarballs, "Valhall 4th Gen GPU Architecture Kernel Drivers" (CVE-2025-3212 notes say r54p1 applies to Valhall and 5th Gen): `VX504X08X-SW-99002-r54p0-01eac0.tar` (2025-05-19), `VX504X08X-SW-99002-r54p1-12eac0.tar` (2025-07-11), `VX504X08X-SW-99002-r54p2-00eac0.tar`. Check `BASE_UK_VERSION_MINOR` after unpacking.
       - Xiaomi warhol / MT6993, branch `bsp-warhol-w-oss` (kernel 6.12.38-android16-5, published 2026-07-03): `MiCode/MTK_kernel_modules`, `MiCode/MTK_kernel_device_modules` (its Issue #7 says 28 GPL modules are missing), `MiCode/kernel_build`. `MiCode/Xiaomi_Kernel_OpenSource` still lacked that branch.
       - `nest-open-source.googlesource.com/manifest_repos/mali-driver/`, commit `74b36275883f2947b9d7c8d88f6abedf65090a5c` (`mali_kbase_csf_ioctl.h`; `BASE_UK_VERSION_MINOR` 38 is its predecessor), `github.com/BkaNeko/mali-r54-port` (r54p1-11eac0 / UK 1.38 on MT6895), and `zenithblue-oss/panvk-kbase-android` `worklogs/g615-dxvk/PROGRESS.md` (mentions uAPI 1.38 headers).
    2. **zenithblue-oss/panvk-kbase-android Issue #46** (reported on two Pixel / Mali-G715 v11 devices, Android 17, uAPI 1.38; **not confirmed on Mali-G1-Ultra / MT6993 v14**):
       - All queues of a group share the same USER_IO input and output pages when mapped (same `mmap_handle` 0x30000). The fields of CS index n sit at a **16-byte stride**: input page `CS_INSERT` at 16*n and `CS_EXTRACT_INIT` at 16*n + 8; output page `CS_EXTRACT` at 16*n and `CS_ACTIVE` at 16*n + 8.
       - Writing at offset 0 every time gave work to CS 0 only; CS 1 and CS 2 saw an empty ring and timed out. This may be our "MediaTek IO-page bug".
       - With the stride, one group (`queue_group_create` 112 bytes, 3 CS, `csi_handlers` 0x1) using `MALI_CS_SYNC_SCOPE_CSG` instead of SYSTEM worked.
       - Issue #46 says the Tiler-OOM handler is registered only for a single-group layout; with one group per subqueue it stays inactive and every OOM goes through the kernel. Check this first in D-0027a, before redesigning PanVK's IR.
  - **D-0027a checklist:**
    - [x] (a) Done 2026-12-19: the Xiaomi MT6993 tree (`bsp-warhol-w-oss`, commit 7c4db91) is uAPI 1.38 like the live kernel; the group-level USER_IO layout and the tiler-OOM code were read (LESSONS, "One queue per kernel group"). The Arm r54p1 tarballs were not fetched (Arm's download needs a licence click); not needed.
    - [x] (b) Done 2026-12-19: not an MTK bug. One group, 3 queues, stride 0x10, every cookie mmapped: 3 of 3 queues ran, with `csi_handlers` 0 and 1 (LESSONS). The driver still makes one kernel group per queue; moving to one group with the stride is a change for D-0027b if (c) needs it.
    - [~] (c) Done through the driver 2026-12-19, not a standalone program (the CS contract is PanVK's own tiler-OOM handler, which a probe cannot copy): with the owner's yes, glmark2 `terrain` on a 1-chunk heap (`PANVK_TILER_MAX_CHUNKS=1`) finishes in 8 of 10 runs on the shared kernel group and dies in 2 of 10 (exception 0xc0 on queue 0); the split layout hung. Later the same day: the 2 in 10 was the 1-chunk test heap (a livelock in one pass); at 2 and 3 chunks terrain passed 15 of 15 each, so incremental rendering **works on kbase** with a heap of at least 2 chunks (LESSONS, patch 0038 entry). D-0027b then is mostly: guard the minimum, prove overflow with the heap query ioctl, and run the CTS sample. Bounded: 45 s timeout per run, SystemUI and logcat checked after.
- **D-0027b, the fix (before Phase 8).**
  - **Done when:** the test program above renders correctly with no device loss, and `dEQP-VK.memory.pipeline_barrier.graphics.*` still passes.

### 6.8 Group C in detail: the window system

#### D-0030: X11 without DRI3
- **Problem:** Xwayland without glamor offers no DRI3. Mesa's X11 WSI then refuses non-software drivers (`wsi_common_x11.c:677, 752`).
- **Upstream already has a software present path** for `wsi_device->sw` (CPU image + MIT-SHM / PutImage), and `MESA_VK_WSI_DEBUG=sw` forces it for *all* surfaces.
- **The patch makes the choice per connection:** when `!wsi_conn->has_dri3 && wsi_conn->has_mit_shm`, use the software image type for that X11 swapchain only. That means a GPU-rendered image is copied into a host-visible linear buffer (`wsi_configure_cpu_image` with a blit, the path software drivers use), then sent with MIT-SHM.
- This is the correct behaviour for an X server without DRI3, and it is upstreamable.
- **Done when:**
  - `vkcube --wsi xcb` under KWin's Xwayland renders.
  - `dEQP-VK.wsi.xcb.*` (sample) passes under Xwayland.
  - Wine's X11 driver works with DXVK, for games run without `PROTON_ENABLE_WAYLAND`.

### 6.9 Vulkan 1.4 conformance strategy (Phase 6 runs it)
- **CTS build for Fedora:** built in Phase 0 (P0.7), because Phase 1's Done-when tests already use it. `docs/CTS.md` describes the current bionic build; reuse its sample-run trick.
- **Runs:**
  1. **Smoke run:** `dEQP-VK.api.*`, `info.*` and `memory.*`, full.
  2. **Sample run:** every 16th test of `vk-default.txt`, using the existing `tools/cts` sampler. Run it in 8 parallel shards with `--deqp-log-images=disable` and a per-test timeout of 60 s. Watch memory.
  3. **Targeted runs** per Group B patch, as listed under each patch.
- **Triage:** every failure becomes a D-01xx patch or a line in `docs/CTS.md` with a reason, such as "test expects sparse" or "known kbase limitation".
- **Exit criterion (E9):** at least 99.5 % pass of executed tests, 0 crashes and 0 device losses in the sample run.

### 6.10 Debugging playbook (for every driver step)

| Symptom | What to do first |
|---|---|
| `vulkaninfo` finds no device | Run with `PANVK_DEBUG=startup VK_LOADER_DEBUG=driver`. Log the errno of every step of D-0003's `dev_create`. EPERM before the version check means the order is wrong. ENOMEM at `CS_TILER_HEAP_INIT` means the JIT init (step 5) is missing. |
| A wait never returns (hang) | The ring back-end must print, on timeout, for every subqueue: `CS_INSERT`, `CS_EXTRACT`, `CS_ACTIVE`, the sequence-number cell, and the 64 bytes of ring at `CS_EXTRACT` (model: zenithblue `kbase_log_subqueue_state`).<br>• `EXTRACT < INSERT` with `ACTIVE == 0`: the queue never ran. That is a barrier or kick problem; go back to rung 1 of the D-0009 ladder.<br>• `EXTRACT == INSERT` but the sequence number did not move, or the CS is parked on a wait: rerun with `PANVK_DEBUG=trace,sync`. pandecode decodes v14 command streams (`src/panfrost/genxml/decode_csf.c`). Compare the last `SYNC_WAIT`'s address and value with the CQS memory. |
| GPU fault, or a CSG fatal error | Drain the notifications (D-0008) and print the exception type and the fault address. `PANVK_DEBUG=dump` prints every BO mapping. An address inside a freed BO is a lifetime bug; just past a BO's end is a size bug. Exception 0xc0 around the tiler heap is the heap-lifetime pitfall in D-0008. |
| Wrong pixels | Run the same case on lavapipe (`VK_DRIVER_FILES=…/lvp_icd.aarch64.json`). Bisect with `PANVK_DEBUG=noafbc`, `linear`, `no_crc` and `copy_gfx`. For one failing CTS case, use `--deqp-log-images=enable` and open the result and reference images. |
| Passes once, fails on repeat | Coherency. Every CPU-written buffer that the GPU or the firmware reads needs the clean from D-0009 step 2. Test with `PANVK_DEBUG=no_wb_mmap`. |
| Fails only under load | Run the case 50 times in a loop. Check the ring back-pressure math (D-0009) and KCPU pool exhaustion (D-0005). |
| Driver crash | `gdb --args <test>` in the guest (proot supports ptrace). Build with `-Db_sanitize=address` for memory errors. |
| A process will not exit | `kill -9`, then wait 10 s; kbase tears the context down. Never reboot the phone without asking. |

- **Diagnostic output** goes through `mesa_logd`/`mesa_loge`. It stays only behind an existing `PANVK_DEBUG` flag; otherwise remove it before `export.sh`. No new environment variables in the final series (§6.1 rule 4).

---

### 6.11 Field report: kernel crash under sustained Zink rendering (GitHub issue #1)

Issue [#1](https://github.com/theonuverse/panvk-termux/issues/1), opened 2026-12-15 by an outside user, taken seriously by the owner. A driver bug that reboots the device is worse than any missing feature, and Plasma through Zink (§9) is the same workload.

**What was reported (not yet verified by us):**
- Samsung SM-X230, MT6878, Mali-G615 MC2, Android 16, kernel 6.1.145, kbase CSF uAPI 1.21. Driver: PanVK 26.3.1-2 (Mesa 26.3.0-devel p0175), which looks like the existing Termux-side series, not the new one from §6. Confirm which build it was.
- glmark2 (windowed, Zink) and even a light XFCE session with xfwm4 compositing rebooted the tablet 3 times. Once the kernel halted on a cyan kernel-panic screen.
- The last GPU message before the crash: `kbase: received CSF CPU queue dump notification`.
- MemAvailable never went below about 1.6 GB, so it is not memory pressure.
- Reproduces with `MESA_LOADER_DRIVER_OVERRIDE=zink WSI_X11_TERMUX=1` on a termux-x11 (Xvfb) display. Presentation works; the crash comes under sustained rendering.

**What we know and do not know:**
- A user-space driver should never be able to take the kernel down. A reboot or panic means the kernel or firmware path after a GPU fault or timeout is also broken, and what we send starts it. Both halves matter: fix what we send, and report the kernel side to the vendor.
- Check in the kbase source which path prints that message. **Checked 2026-12-19:** user space prints it (the old series' `kbase_kmod.c`) when kbase sends a CPU-queue-dump request, which kbase does after a KCPU `FENCE_SIGNAL` has waited past its timeout (or on a root-only debugfs read). So the GPU had stopped making progress for that long before the crash: a stall, not a fault (LESSONS, "Issue #1: what ... means").
- Hypotheses to test first, cheapest first: (a) a render pass larger than the tiler heap, which is fatal on kbase today (D-0027, the open bug in `docs/STATUS.md`); (b) the fatal queue fault 0x88 seen with a slow full-screen client (STATUS: "4 of 4 then, not reproduced since"); (c) a missing or wrong wait between jobs (compare the open `vkCmdWaitEvents` bug); (d) something in the termux-x11 present path (`WSI_X11_TERMUX`) that Pave's path does not have.

**Steps (all on the phone, one at a time; the owner decides when a stress run starts, §16.1):**
1. **I-1 collect.** With the owner's OK, ask the reporter in the issue for: the exact driver package and version, `dmesg` or `/sys/fs/pstore` (`console-ramoops`) from after a crash, whether a plain `vkcube` run for 30 minutes also crashes, and whether `PANVK_DEBUG=sync` changes anything. Do not reply on the issue without asking the owner.
2. **I-2 reproduce.** glmark2 under Zink, in a termux-x11 session and in a Pave guest session, with the dev driver. Note the time to crash, `dumpsys meminfo com.android.systemui` before and after (STATUS bug), and keep `dmesg` or the pstore.
3. **I-3 narrow.** Run glmark2 scene by scene. Record which one fails, the size of its render pass and the tiler-heap state. Compare with D-0027 and the 0x88 fault.
4. **I-4 fix or contain.** A real fix in the driver (a lowered limit is only acceptable if it is the correct one) and a regression test. If the kernel still dies after a driver fault, write up the kernel side (see the open MediaTek tickets) and make device loss (D-0014) the outcome of every fault the driver can see.

**Done when:** a 30-minute glmark2 Zink run and a 30-minute Plasma session (§9) cause no reboot, no panic and no device loss; the cause is written in `docs/LESSONS.md`; the issue has an answer the owner approved.

---

## 7. Phase 3: Pave changes (compositor, app, CLI)

Phase 3 can run alongside Phase 1. Its tests use the Fedora guest with Fedora's own Mesa (llvmpipe) until our driver arrives.

### Compositor (`wayland/core`)

#### 7.1 linux-dmabuf `main_device` is the dma-heap
- **Decided (owner, 2026-12-13):** breaking the Termux-native shim sessions (they assume 226:128) until Phase 9 is fine. The goal is a clean driver and app.
- **What:** replace the fake render node `RENDER_DEV = (226 << 8) | 128` (`core/src/dmabuf.rs:22`) with the real `st_rdev` of `/dev/dma_heap/system`. Read it with `stat()` once at start-up; on this phone it is 248,0.
  - Use the same value for `main_device` and for every tranche's `target_device` (`dmabuf.rs:43–45`).
  - If the stat fails, fall back to `0` and log a warning.
- **Why:**
  - KWin's software render device is keyed by its allocator's `dev_t` (§8), so this is how KWin finds it.
  - Mesa's Wayland WSI treats a `main_device` that matches no DRM node of the driver as `same_gpu`, as long as the driver has no DRM info (§3.3). Our PanVK has none.
  - The value is honest: buffers really do come from that heap.
- **Where:** `core/src/dmabuf.rs`, plus the tests that hard-code 226/128.
- **Done when:** `wayland-info` in Fedora prints `main device: 248:0` (decimal major:minor), and `vkcube --wsi wayland` with our driver presents through dma-buf. Pave's stats show dmabuf commits and no shm pool for vkcube's surface.
- **Done 2026-12-16** (Android 17, dev build of the driver): `wayland-info` shows main device and target device 0xF800 (248:0). `vkcube --wsi wayland --c 1500` exits 0; its protocol log has 8 `create_immed` and no `wl_shm` pool; Pave's stats show about 120 commits and dma-buf imports a second; a screenshot shows a correct cube. Host tests `dmabuf_feedback` and `main_device_is_the_nodes_device_number` pass.

#### 7.2 Honour implicit fences before latching a dma-buf
- **What:** when a commit attaches a dma-buf `wl_buffer`, Pave must not show it until the producer's GPU work has finished.
- **How:**
  1. On commit with a dma-buf buffer: `ioctl(plane0_fd, DMA_BUF_IOCTL_EXPORT_SYNC_FILE, {flags: DMA_BUF_SYNC_READ})` gives a sync_file fd. One fd per buffer is enough, because all planes share one reservation in practice. Using plane 0 is what wlroots does.
  2. **Already signalled** (`poll` with timeout 0 reports POLLIN): apply the commit now.
  3. **Otherwise:** keep the surface's pending state as a "blocked transaction". Add the fd to the event loop with a readiness callback that applies the state, then schedules a repaint.
     - Later commits on the same surface queue behind it, in order.
     - Synchronised subsurfaces apply with their parent.
  4. If `EXPORT_SYNC_FILE` fails (an old kernel, or a non-dma-buf fd), apply at once, as now.
- **Why:** this is how real compositors work (wlroots `wlr_compositor` buffer readiness, KWin `TransactionDmaBufLocker`, Mutter). It replaces any "glFinish in the client" hack, including `TWL_GL_FLUSH_SYNC=1` (`cli/src/session.rs:173`), which goes away.
- **Release:** keep the existing `release_after(serial, buf)` (`core/src/compositor.rs:596`). Check that release is sent only after the composite submit that read the buffer has completed on the GPU (its fence); fix it if it is sent earlier.
- **Where:** `core/src/dmabuf.rs` (the ioctl wrapper), `core/src/compositor.rs` (transaction queue), `core/src/state.rs` (event-loop registration).
- **Done when:**
  - `vkcube` with `MESA_VK_WSI_PRESENT_MODE=mailbox` shows no tearing or half-drawn frames.
  - A test client that renders a heavy frame and commits immediately is shown only when complete.
  - Pave's frame time does not spike while a client's GPU work is pending.
- **Done 2026-12-16** (checks: `tools/fence-check/`, driver dev build, Android 17).
  - Synchronised subsurfaces now cache their commits and apply with the parent, behind the fences of every buffer involved; order and position change with the parent's commit. A surface's commits never pass an older one that changes it (`compositor::Commit`; host tests in `dmabuf_fence.rs` and `subsurface.rs`).
  - Release: it went out after the GPU frame, as required, but too early when a client attached the same buffer again (the installed build sent 3 releases for a buffer still on screen). Fixed; `fence_client reattach` passes.
  - `vkcube` in mailbox: 12 screenshots intact; in one 1.5 s stretch of Pave's stats, 1518 of 1552 commits had to wait.
  - Shown only when complete: `fence_client held` (a half-written buffer, its fence open for 4 s) keeps the old picture and shows the new one 4 ms after the work finishes. A build without fence waiting shows the half-written buffer.
  - Frame time: with a fence pending and the GPU idle, Pave's frame callbacks stay at 8.3 ms (median, 120 Hz). A client that fills the GPU slows Pave down (median 50 ms with frames of 140 to 260 ms), the same with and without fence waiting. That is the two sharing one GPU. A high-priority queue for Pave was tried and taken out again: Android's own screen drawing asks for that level. `fence_client heavy` makes the whole phone lag while it runs (docs/STATUS.md).
  - `TWL_GL_FLUSH_SYNC` stays for Termux-native sessions until 7.9 / Phase 9.

#### 7.3 Formats and modifiers
- **Keep:** ARGB8888, XRGB8888, ABGR8888 and XBGR8888, each with LINEAR and INVALID.
- **Add**, once Pave's Arm-side import path is shown to sample them correctly (a test per format):
  - `ARGB2101010`, `XRGB2101010`, `ABGR2101010`, `XBGR2101010`. 10-bit; games and Firefox ask for them.
  - `ABGR16161616F`, used by some Vulkan games through DXVK and vkd3d HDR paths.
- **AFBC modifiers:** Phase 7 checks whether Android's Arm Vulkan driver imports AFBC through `VK_EXT_image_drm_format_modifier` (`vkGetPhysicalDeviceFormatProperties2` with `VkDrmFormatModifierPropertiesListEXT`).
  - If it does, advertise the AFBC modifiers that both PanVK and Arm support: `DRM_FORMAT_MOD_ARM_AFBC(16x16 | YTR | SPARSE)` and similar.
  - That roughly halves memory bandwidth for every client and KWin buffer. It is the single biggest performance lever in the display path.
- **Done when:** each new format has a client test (a shell script plus a `weston-simple-dmabuf-*`-like client, or `vkcube` with a forced surface format) and looks right.
- **Done 2026-12-16** (the five new formats; AFBC waits for Phase 7). Pave offers a new format only if the device says it can import it as a LINEAR dma-buf (`render::DMABUF_FORMATS`); this phone's driver takes all five. `fence_client formats` shows each format from a CPU-filled buffer (stripes of red, green, blue, grey), and `screens.py --formats` passes for all nine screenshots. Not checked: partial alpha, values above 1.0 in ABGR16161616F, and a real 10-bit client.

#### 7.4 Nothing in the compositor assumes a render node
- Search `wayland/core` for `renderD`, `226`, `drm` and `gbm`, and remove every assumption.
- `wl_drm` (the legacy Mesa protocol), if Pave implements it, goes. Mesa no longer needs it when linux-dmabuf v4 is present.
- **Done 2026-12-16, no code change needed:** `wayland/core` has no render node, `226`, libdrm or gbm use (only comments, and the `DRM_FORMAT_*` / Vulkan DRM-modifier names, which need no device); no DRM crate; the only device node it uses for buffers is `/dev/dma_heap/system`. Pave never implemented `wl_drm`: `wayland-info` on the phone lists 45 globals, none of them `wl_drm`, and main device 0xF800. The Termux-native shim (`wayland/shim`, `TWL_DRM_*` in the CLI) is separate and goes with 9.x.

### App (`wayland/app`)

#### 7.5 New floating controls: a port of kvmdroid's `DisplayControls`
- **Source:** `/mnt/c/Users/<user>/Documents/kvmdroid/avfvm/app/src/main/java/com/theonuverse/kvmdroid/ui/display/DisplayControls.kt` (229 lines). It is the owner's own code, so copy it and adapt the package name.
- **Replace:** `FloatingMenu.kt` (181 lines) is deleted. Its `MouseButtons()` (the L/R buttons the owner does not want) and the item-customisation lists `ALL_ITEMS` and `DEFAULT_ITEMS` go with it.
- **The exact specification** (it must match kvmdroid; the owner notices differences of a few dp):

| Element | Value |
|---|---|
| Handle | Circle, **44 dp**. Tint `lerp(surfaceContainerHigh, accent, 0.22f)` at alpha **0.7** when closed, **1.0** when open. Icon `Icons.Rounded.MoreVert` when closed, `Icons.Rounded.Close` when open, **22 dp**, tint `lerp(accent, onSurface, 0.55f)`. **No shadow.** |
| Position | Starts at the top-right corner. The drag offset is saved from the top-right (`rememberSaveable offX ≤ 0, offY ≥ 0`), clamped to the screen. Layout area: full screen minus the display cutout, minus 10 dp padding. |
| Drag | Starts as soon as the finger has moved more than `touchSlop`; no long press. The distance is summed from the steps. A tap (no drag) toggles the panel. |
| Panel | `Surface(color = surfaceContainer, shape = RoundedCornerShape(24.dp), border = 1.dp outlineVariant)`, padding **8 dp**, **3 × 2 tiles**, gap **6 dp**. Size: width `76*3 + 6*2 + 8*2` = 256 dp, height `60*2 + 6 + 8*2` = 142 dp. |
| Panel placement | Opens towards the middle of the screen: horizontally lined up with the handle's **outer** edge (right half: panel right edge = handle right edge), vertically below the handle with an 8 dp gap if it fits, otherwise above it. Clamped to the screen. |
| Panel motion | `fadeIn() + scaleIn(spring(stiffness = StiffnessMedium), initialScale = 0.85f, transformOrigin = corner toward the handle)`, and `fadeOut() + scaleOut(targetScale = 0.85f, same origin)` on close. |
| Closing | A tap anywhere outside the panel (a full-screen `detectTapGestures` layer exists only while it is open), the back gesture (`BackHandler`), or choosing a tile. A tap between tiles stays inside the panel. |
| Tiles | **76 × 60 dp.** Icon 22 dp, label `labelMedium` 2 dp below, one line. Corner **12 dp**, animating to **21 dp** while pressed or on, with `spring(dampingRatio = 0.55f, stiffness = StiffnessMedium)`. Background `primaryContainer` when on, `secondaryContainer` while pressed, `surfaceContainerHighest` otherwise. Content colour `onPrimaryContainer` when on, `onSurface` otherwise. Haptic `KEYBOARD_TAP` on tap. Accessibility: role Button, `selected = on`, a description. |
| Tiles, row 1 | **Touch** (`TouchApp`, on when not in trackpad mode), **Mouse** (`Mouse`, on in trackpad mode), **Keyboard** (`Keyboard`, shows the IME) |
| Tiles, row 2 | **Keys** (`KeyboardCommandKey`, on when the keys bar is shown), **Settings** (`Settings`), **Terminal** (`Terminal`, brings Termux to the front: `startActivity(packageManager.getLaunchIntentForPackage("com.termux"))`) |
| `accent` | The colour the theme derives from the session; see 7.7. |

- **Wiring in `MainActivity.kt`:** replace the `FloatingMenu(...)` construction (`MainActivity.kt:111`) with a `ComposeView` hosting `DisplayControls(trackpad, keysShown, accent, onKeyboard, onMode, onKeys, onSettings, onTerminal)`, and remove `menu.showMouseButtons(...)` (line 204).
- **Settings:** remove the "mouse buttons" and "menu items" preferences from `SettingsActivity.kt` and `SettingsModel.kt`. Ignore any stored values.
- **Done when:** side-by-side screenshots of kvmdroid and Pave, at the same position and in the same theme, match pixel for pixel in size and position (compare with adb `screencap`), and the open and close animation looks the same in a screen recording.
- **Done 2026-12-16** (`app/src/com/termux/pave/DisplayControls.kt`), except the comparison with kvmdroid itself: its desktop needs a running VM, which was not started. Checked on the phone instead against the table above (520 dpi): handle 143 px = 44 dp, tiles 247 x 195 px = 76 x 60 dp, gaps 6 dp, panel 256 dp wide and 8 dp from the handle, lined up with its outer edge, below it at the top right and above it at the bottom left; drag, tap outside, back, a tap between tiles, and all six tiles. The motion parameters are copied from the source; the animation was not recorded.
  - kvmdroid's file changed on 2026-12-15, after this table was written: 4 x 2 tiles (Rotate and Mic added), a separate keys button, pills in black side bars, and a start position 34 dp lower. Pave follows the table; the owner decides about the newer additions.
  - Fixed here: a second drag without a tap in between started from where the first one began (the gesture read a stale position). By reading its code, kvmdroid has the same.
  - F1-F12 went into the old extra keys bar until 7.6 replaces it.

#### 7.6 The keys bar: a port of kvmdroid's `DisplayKeys`
- **Source:** `…/kvmdroid/…/ui/display/DisplayKeys.kt`. It has 3 swipeable pages of `DKey`, with sticky Ctrl, Alt, Shift and Super.
- **Replace:** `ExtraKeys.kt` (70 lines) and the F1–F12 grid that used to live in the floating menu.
  - The F-keys become one of the bar's pages: page 1 is Esc, Tab, Ctrl, Alt, Super, arrows, Home and End; page 2 is F1–F12; page 3 is symbols. Take the exact page contents from kvmdroid.
- **Sticky modifiers:** keep the logic in `StickyKeys.kt`. Map kvmdroid's sticky model onto it, so that IME text plus a sticky Ctrl gives Ctrl+key.
- **Done when:** the bar looks like kvmdroid's, all three pages work in Konsole (Ctrl+C, F5 in Firefox, Super opens the Plasma launcher), and the bar does not cover the desktop. The Pave output resizes above the bar exactly as it does above the IME.
- **Done 2026-12-16** (`DisplayKeys.kt`; `ExtraKeys.kt` is gone). kvmdroid's keys are a 4 x 4 grid that floats from a button of its own, not a row: at first Pave docked that grid below the desktop; the owner asked for kvmdroid's way instead, so it now floats from its own draggable button, switched by the Keys tile, and does not resize the desktop. Checked with `input_client touch`, which now prints key events: Esc, sticky and locked Ctrl with keyboard text, F5, `~` and `-` on a German layout, Super, a held arrow. Konsole hung inside proot before any key (proot blocked in `pipe_fcntl`), and Firefox and the Plasma launcher wait for 7.9.
  - Unlike kvmdroid, a key goes out when the finger lifts: there, a swipe to another page types the key it starts on.
  - `windowSoftInputMode` is now `adjustResize`: with `adjustPan` the window slid under the keyboard.
  - Also on the owner's request, from kvmdroid: the setting "Stay inside the rounded corners" (black strips on the two short sides, the two buttons as pills in them; it replaces "Avoid the camera cut-out"), the buttons' start 34 dp down, and kvmdroid's tile order (without Rotate and Mic).

#### 7.7 Theme, and input preferences
- **Theme:** use `MaterialExpressiveTheme` with dynamic colours (Android 12+) and `MotionScheme.expressive()`, as in kvmdroid's `Theme.kt`. The `accent` is the dynamic primary colour. Port `Theme.kt`.
- **Trackpad, with the owner's preferences:**
  - **No acceleration:** in `TouchInput.kt:151`, `gain = speed * (1f + min(v / 1.2f, 2f))` becomes `gain = speed`. Keep the speed setting.
  - Keep: one-finger tap is a left click, two-finger still tap is a right click, two-finger move scrolls (fling stays), tap-then-touch drags.
  - Remove: the "mouse buttons" overlay.
- **Done when:** moving 1 cm slowly and 1 cm quickly on the screen moves the pointer the same distance.
- **Done 2026-12-16.** One theme (`TwlTheme`, dynamic colours, expressive motion) for Settings, the floating controls and the keys; `gain = speed`, with a test in `TrackpadTest.kt`. The 1 cm check by hand is the owner's.

### CLI (`wayland/cli`)

#### 7.8 `pave` runs inside the guest
- **Guest detection** (`paths.rs`): `native` stays "running in Termux itself". Add `guest` = not native, plus `/data/data/com.termux/files/usr/bin/am` exists and is executable (the bound `$PREFIX`). Record it in `Paths`.
- **Starting the app from the guest** (`compositor.rs` `front()`, `ensure()`, `stop()`):
  - In a guest, run Termux's `am` with a **clean environment**: `env_clear()`, then
    - `PATH=$PREFIX/bin:/system/bin`
    - `PREFIX=/data/data/com.termux/files/usr`
    - `HOME=/data/data/com.termux/files/home`
    - `TMPDIR=$PREFIX/tmp`
    - `LD_LIBRARY_PATH` and `LD_PRELOAD` unset
    - `ANDROID_DATA=/data`, `ANDROID_ROOT=/system`
  - The command is `am start --user 0 -n com.termux.pave/.MainActivity` (and `am startservice --user 0 … STOP` for `stop()`).
  - Pass through the five Android variables of §3.2. `am`'s exit code says nothing: wait for the control socket, and report a failure if it does not appear.
  - **Why a clean environment:** glibc variables must not leak into bionic programs. This is exactly what check C5 tests.
- **The runtime directory:**
  - `find_runtime` already finds `$PREFIX/tmp/wayland-0`.
  - For **guest sessions**, the CLI sets the client environment to `WAYLAND_DISPLAY=$PREFIX/tmp/wayland-0` (an absolute path) and `XDG_RUNTIME_DIR=/tmp/pave-runtime-$UID`, created with mode 0700.
  - If `/tmp` is Termux's (`--shared-tmp`), use the shorter `WAYLAND_DISPLAY=/tmp/wayland-0`.
- **The control socket** works unchanged: it is a Unix socket file in `$PREFIX/tmp`.
- **Building for glibc:**
  - Add a `aarch64-unknown-linux-gnu` target in `scripts/` (the CLI is pure Rust). Today there is a static musl build "for any distribution"; prefer it in the guest, since it needs no glibc version match.
  - The RPM `pave-guest` (§10) installs it as `/usr/bin/pave`.
- **Done when:** in Fedora, `pave status`, `pave start plasma`, `pave stop`, `pave run vkcube` and the TUI all work. With Pave closed, `pave start` opens it.
- **Done 2026-12-16**, except `pave start plasma` (7.9). In Fedora, with Pave closed and Termux in front, `pave start --no-session` opened it; `status`, `run vkcube`, `stop`, `sessions` and the TUI work. The static musl build is `out/pave-guest`, installed by hand as `/usr/local/bin/pave` until the RPM.
  - A session started from an interactive `proot-distro login` dies when that shell exits (`--kill-on-exit`).

#### 7.9 Sessions in the guest: real Plasma, no shim
- **`session.rs`:** a new desktop entry for guests.

  **`plasma`**, when `startplasma-wayland` exists (that is, in the guest):
  ```
  command: exec dbus-run-session -- startplasma-wayland
  needs: startplasma-wayland, dbus-run-session, kwin_wayland
  ```
  - The environment comes from §9.3. `startplasma-wayland` runs `kwin_wayland_wrapper --xwayland`, and KWin picks its nested Wayland backend on its own because `WAYLAND_DISPLAY` points at Pave (`main_wayland.cpp:513`).
  - **Output size and scale.** `startplasma-wayland` starts `kwin_wayland_wrapper` with `--xwayland` and nothing else (`plasma-session/startup.cpp:145`). There is therefore no supported way to add `--fullscreen`, `--width`, `--height` or `--scale`, and wrapping the binary would be a gimmick (R1). Use the window-manager route instead:
    - Pave is the window manager, so it shows the session's toplevel fullscreen. That toplevel is the nested KWin window, matched by its `app_id`; find the value with `WAYLAND_DEBUG=1`.
    - Pave sends the fullscreen state and the output size in `xdg_toplevel.configure`, and KWin's Wayland backend resizes its output to match. Check that 6.8.1 follows configure sizes.
    - The `pave` CLI tells Pave which `app_id` is the session window through the control socket, with a new `wm session-window <app_id>` command, so Pave never guesses.
    - The scale is KWin's own output setting. Set it once with `kscreen-doctor output.<name>.scale.<s>` or in System Settings; KWin stores it in `kwinoutputconfig.json`.
    - The fallback start order below can pass `--fullscreen` directly.
  - **Fallback if `startplasma-wayland` does not work in proot** (find out in Phase 4): the current two-step `kwin_wayland_wrapper --xwayland &` plus `plasmashell` loop, with `ksmserver`, `kded6` and the portals added in the order `plasma_session` uses. That is still the real programs, only ordered by us.
- **`plasma_env`** (`session.rs:154–186`):
  - Delete the shim part entirely: `libgbm`, `libtwl-drm`, `libtwl-udev`, `libEGL_twl`, `LD_PRELOAD`, `KWIN_RENDER_NODES`, `TWL_DRM_APPS`, `TWL_DRM_PRIME_BOTH`, `TWL_GL_FLUSH_SYNC`.
  - For the `startplasma-wayland` session it sets nothing extra: size and scale go through the window-manager route above. The fallback start order passes `--fullscreen` only.
- **`env.rs`:** remove `needs_shim`, the `libtwl-drm.so` preload and `TWL_SHIM_DIR` for guest sessions.
  - Termux-native sessions keep them until Phase 9, which migrates Termux to the same model.
  - Guard with `paths.guest`.
- **Tests:** rewrite `plasma_needs_the_shim_and_sizes_the_output` so it asserts that **no** `LD_PRELOAD` and **no** shim variables appear for guest sessions. Keep a native-path test until Phase 9.
- **Done when:** in Fedora, `pave start plasma` gives a working Plasma, and `cat /proc/$(pidof kwin_wayland)/environ | tr '\0' '\n' | grep -E 'PRELOAD|TWL_'` prints nothing.
- **Code done 2026-12-16, not run.** It waits for two things: `dbus-run-session` (package `dbus-daemon`) is not installed, and stock KWin 6.8.4 segfaults nested in Pave, before 8.1's allocator.
  - KWin's nested window has no `app_id` and a translated title (`wayland_output.cpp`, v6.8.1), so `session-window:` also matches the client's program name: the CLI sends `session-window:kwin_wayland`. Tested in `core/tests/ctl.rs`. KWin's backend follows configure sizes.
  - Tried with `dbus-daemon` installed: `startplasma-wayland` starts `kded6` and the portals, KWin crashes and is restarted until the session gives up. Xwayland also needs `/tmp/.X11-unix`, which the guest lacks (9.4).
  - 9.3 measured: `MESA_LOADER_DRIVER_OVERRIDE=zink` alone makes only the device platform zink (Wayland and surfaceless are llvmpipe); with `GALLIUM_DRIVER=zink` all are. The guest environment sets both.
  - **With the patched KWin (2026-12-17)** the session stays up. Seen on the screen, not investigated: the Welcome Center's window is black inside; no panel or wallpaper is visible; KWin's window is not fullscreen (**cause found 2026-12-17:** `/proc` is mounted `hidepid=invisible` for Android apps, so Pave cannot read the `comm` of a Termux process; fixed by 7.9a, `wm session-pid:<pid>` sent by a watcher the CLI starts, plus a check when the window maps). Xwayland has no socket (`/tmp/.X11-unix`, 9.4).
  - Pave now sets `QT_FORCE_STDERR_LOGGING=1` for this session: Qt logs to the journal when stderr is no terminal, and KWin's and Plasma's messages were lost.
  - Not written yet: the Plasma settings of 9.2 and the services of 9.1.

#### 7.10 `pave doctor` in the guest
- **Checks**, each with a one-line fix hint:
  1. `/dev/mali0` opens.
  2. `/dev/dma_heap/system` allocates.
  3. The Pave sockets are reachable.
  4. `vulkaninfo` finds our ICD, with `VK_DRIVER_FILES` set as the session sets it.
  5. The driver reports apiVersion 1.4.
  6. `eglinfo -B -p device` shows Zink on PanVK for the software device.
  7. KWin is our rebuilt package (`rpm -q kwin` shows `.pave`).
  8. Our driver package version.
  9. Time zone.
  10. `XDG_RUNTIME_DIR` mode.
- **Done 2026-12-16.** On the phone: checks 1-6, 9 and 10 pass (Fedora's `eglinfo` has no `-p device`: the check reads the Wayland and device parts of `eglinfo -B`); KWin is Fedora's (since 2026-12-17 the patched `.pave1` build, and check 7 passes); the driver is the development build.


---

## 8. Phase 4a: the KWin dma-heap allocator

### 8.1 The patch (`kwin/0001-core-add-a-dma-heap-allocator-for-the-software-render-device.patch`)
- **Against:** KWin `v6.8.1`, which Fedora 45 ships. Keep a master-based copy for the upstream merge request.
- **New** `src/core/dmaheapallocator.h` and `.cpp`, modelled on `udmabufallocator.cpp`:
  - `class DmaHeapAllocator : public GraphicsBufferAllocator`.
  - **Construction:** `open("/dev/dma_heap/system", O_RDONLY | O_CLOEXEC)`. Keep the fd, and its `dev_t` from `fstat` (`st_rdev`).
  - **`allocate(const GraphicsBufferOptions &options)`:**
    - Requires `DRM_FORMAT_MOD_LINEAR` in `options.modifiers`, the same rule as `UDmabufAllocator::allocate`.
    - `FormatInfo::get(format)` gives bits per pixel.
    - Keep the same padding (`align(width, 64)`, the llvmpipe workaround, harmless for Zink) and the same stride alignment (256 bytes) as `UDmabufAllocator`, so both allocators produce identical layouts.
    - `size = align(stride * height, pageSize)`.
    - `DMA_HEAP_IOCTL_ALLOC {len = size, fd_flags = O_RDWR | O_CLOEXEC}`.
    - Build `DmaBufAttributes{planeCount = 1, width, height, format, modifier = DRM_FORMAT_MOD_LINEAR, fd[0], offset[0] = 0, pitch[0] = stride}`.
  - **The buffer class:** `DmaHeapGraphicsBuffer`, mirroring `UdmabufGraphicsBuffer`.
    - `map()` mmaps the dma-buf fd, on the first map, and brackets access with `DMA_BUF_IOCTL_SYNC` START/END (read|write), exactly as the udmabuf buffer does.
    - It implements `size()`, `hasAlphaChannel()`, `dmabufAttributes()`, `format()`, `modifier()` and `pitch()`.
- **`GpuManager`** (`gpumanager.cpp:80–136`):
  - After trying `/dev/udmabuf`: if that failed (EACCES or ENOENT) and `/dev/dma_heap/system` opens, create `RenderDevice::createSoftwareDevice(std::make_unique<DmaHeapAllocator>(…), dmaHeapDevId)` and register it in `m_compatibleDeviceMap[dmaHeapDevId]`.
  - Prefer udmabuf when it is available: it is upstream's existing choice, and on desktops udmabuf is the norm.
  - Generalise `RenderDevice`'s software constructor from `std::unique_ptr<UDmabufAllocator>` to `std::unique_ptr<GraphicsBufferAllocator>` (`renderdevice.h:37`).
- **Logging:** `qCInfo(KWIN_CORE) << "Using /dev/dma_heap/system for the software render device"`.
- **Commit message for upstream:**
  - "core: support dma-heap as the software render device's allocator".
  - Why: systems where `/dev/udmabuf` is unavailable to the session, such as Android containers and locked-down devices, still have dma-heaps. The buffers are equivalent: LINEAR, CPU-mappable dma-bufs that any EGL or Vulkan driver can import.
- **Before writing it:** search invent.kde.org for an existing MR about "dma-heap" or "dma_heap" in KWin. If one exists, use it and help land it instead.

- **Done 2026-12-17** (`kwin/`, see its README). Against v6.8.4 and, in `kwin/upstream/`, against `master` (940eaddb); no merge request about a dma-heap allocator exists. It differs from the text above in two places: the software `RenderDevice` also takes the node's path (it said `/dev/udmabuf` for every software device), and `map()` counts mappings correctly (`UdmabufGraphicsBuffer::map` in 6.8.4 never counts up). `qCInfo` of `kwin_core` is off by default: `QT_LOGGING_RULES=kwin_core.info=true` shows the line. The guest's EGL device platform has what KWin needs (dma-buf import with modifiers, native fence sync, surfaceless).
- **The allocator was not the only blocker.** KWin 6.8.4 segfaults before it gets there: the app may not open the netlink socket udev listens on, `Udev::createMonitor()` returns null and `GpuManager` calls it unchecked. `kwin/0002-*.patch` checks it (found with `gdb`; `GameControllerManager` already did).

### 8.2 Building Fedora's KWin with the patch
```
dnf download --source kwin-6.8.1-2.fc45          # or the current F45 version
rpm -i kwin-*.src.rpm                            # unpacks into ~/rpmbuild
cp kwin/0001-*.patch ~/rpmbuild/SOURCES/
# In kwin.spec: add "Patch100: 0001-core-add-a-dma-heap-allocator-for-the-software-render-device.patch"
#               after the last Patch line, make sure %autosetup -p1 applies it,
#               and set "Release: %{orig_release}.pave1"
dnf builddep -y ~/rpmbuild/SPECS/kwin.spec       # large: ask the owner (R4)
rpmbuild -bb ~/rpmbuild/SPECS/kwin.spec --without tests
dnf install ~/rpmbuild/RPMS/aarch64/kwin-*.pave1*.rpm
```
- **Keep it:**
  - Add `excludepkgs=kwin*` to `/etc/dnf/dnf.conf` (documented, with the reason), so a Fedora update cannot replace it silently.
  - `scripts/guest/kwin-rebuild.sh` repeats the steps for a new Fedora KWin version. Run it when Fedora updates KWin, then lift the exclusion for that update.
- **CI option:** the same job as D-BUILD can build the KWin RPMs in a `fedora:45` container on an arm64 runner. A KWin build takes about 30 minutes there, against many hours under proot.
- **Done when:** in a nested session, `qdbus-qt6 org.kde.KWin /KWin org.kde.KWin.supportInformation | grep -iE 'renderer|platform|dma'` shows the OpenGL renderer as Zink on PanVK and the platform as the Wayland backend, and the KWin log has the dma-heap line. (in the guest, set `DBUS_SESSION_BUS_ADDRESS` from KWin's `/proc/<pid>/environ` first)
- **Done 2026-12-17.** `scripts/guest/kwin-rebuild.sh` does these steps; `kwin-6.8.4-2.fc45.pave1` is installed and `kwin*` excluded from updates. The owner approved the build packages (197 installed, 13 upgraded, among them Fedora's Mesa 26.2.8 to 26.3.2). The spec has no test switch (`--without tests` does nothing); the script turns off LTO and debuginfo.
  - **Checked in a `pave start plasma` session:** the log has `Using /dev/dma_heap/system for the software render device`; `supportInformation` shows `zink Vulkan 1.4(Mali-G1-Ultra MC12 (MESA_PANVK))` and `Operation Mode: Wayland`; `kwin_wayland`, `ksmserver`, `kded6` and `plasmashell` were running 45 s later, no KWin restart.
  - **Build time on the phone:** one proot session traces every file access from one thread, and the other cores wait. `scripts/guest/farm.sh` compiles in one login per core. `scripts/pc/kwin-rebuild.sh` builds on a PC under emulation instead: slower (174 s for one Qt file), not yet run through.

---

## 9. Phase 4b: the Plasma session, GL through Zink, and Xwayland

### 9.1 What runs
- `startplasma-wayland` → `kwin_wayland_wrapper --xwayland` → `kwin_wayland` (nested in Pave) → `plasma_session` → `ksmserver`, `kded6`, `plasmashell`, `xdg-desktop-portal-kde`, `kactivitymanagerd`, `polkit-kde-authentication-agent-1`, autostart apps.
- PipeWire, WirePlumber and pipewire-pulse are started by `pave` before the session, because there is no systemd user manager. Audio has no output device in proot; see §15 R-8.
- **System D-Bus:**
  - `pave` starts a real `dbus-daemon --system --fork` (the guest's `/run/dbus` created first) if none runs. Many KDE parts ask the system bus and fail more noisily without one.
  - Real services that can work are started on demand by D-Bus activation: `upower` reads `/sys/class/power_supply` (check that Android lets the app read it) and `accounts-daemon`.
  - **Nothing is faked (R1).** Services that cannot work stay absent: logind, NetworkManager, udisks2. Plasma handles their absence: no lock screen, no network applet, no disks.

### 9.2 Plasma configuration (real settings, written by `pave` on first start only if the files do not exist)

| File | Setting | Why |
|---|---|---|
| `kscreenlockerrc` | `[Daemon] Autolock=false, LockOnResume=false` | No logind means no locking. Android locks the phone anyway. |
| `startplasmarc` | `[General] systemdBoot=false` | There is no systemd. Plasma falls back by itself, but this avoids the probe delay. |
| `baloofilerc` | `[Basic Settings] Indexing-Enabled=false` | Indexing under proot costs a lot of syscalls. The owner can turn it on later. |
| `kwinrc` | `[Compositing] LatencyPolicy=Low`, `[Plugins] blurEnabled=false, contrastEnabled=false` | Fewer GPU passes on a mobile GPU. Measure it, and drop this row if it makes no difference. |
| `kdeglobals` | `[KDE] AnimationDurationFactor=0.5` | The earlier tuning used 0.3. Pick by eye with the owner. |

No Tracker/LocalSearch D-Bus overrides with `/bin/false` (the old script did that): if those packages cause load, do not install them.

### 9.3 The session environment (set by `pave` for the session; nothing global)
```
WAYLAND_DISPLAY=/tmp/wayland-0              # Pave (absolute path; or $PREFIX/tmp/wayland-0)
XDG_RUNTIME_DIR=/tmp/pave-runtime-$UID      # 0700, created by pave
XDG_SESSION_TYPE=wayland
VK_DRIVER_FILES=/usr/share/vulkan/icd.d/pave_panvk.aarch64.json   # only our driver: no lavapipe, no empty Fedora PanVK
MESA_LOADER_DRIVER_OVERRIDE=zink           # EGL/GLX use Zink (for KWin's software EGL device and for apps)
KWIN_DISABLE_VULKAN=1                       # KWin would otherwise open lavapipe for the software device (§3.4); measure first, then decide
TZ=<from Android>
QT_QPA_PLATFORM=wayland                     # Plasma sets this itself; listed for clarity
```
- **Check in Phase 4:** does `MESA_LOADER_DRIVER_OVERRIDE=zink` alone make (a) KWin's EGL software device and (b) Wayland EGL clients use Zink? `eglinfo -B` must say `zink Vulkan 1.4(Mali-…)`.
  - If the software device ignores it, also set `GALLIUM_DRIVER=zink`, which `sw_screen_create_named` honours.
  - Write the result in `docs/LESSONS.md` and keep only the variables that are needed.
- **`KWIN_DISABLE_VULKAN`:**
  - Without it, KWin may pick lavapipe as its software device's Vulkan device, because it accepts only CPU-type devices for non-DRM devices.
  - With `VK_DRIVER_FILES` limited to our ICD, lavapipe is invisible anyway, so KWin finds no CPU device and goes on without Vulkan.
  - If `VK_DRIVER_FILES` is enough, drop `KWIN_DISABLE_VULKAN`.

### 9.4 Xwayland
- **Done 2026-12-19.** KWin needs `/tmp/.X11-unix` (sticky, owned by root or the user) before it makes sockets; the guest has no systemd-tmpfiles at boot, so `pave` creates it at session start (LESSONS, "Xwayland socket directory"). Seen on the phone: sockets `X0`, `X1`; `xdpyinfo` answers; an `xmessage` window shows in Plasma.
- KWin starts Xwayland itself (`--xwayland`). Without GBM it runs **without glamor**, so X11 windows are SHM-backed. That is correct and stable, and X11 apps that do 2D look normal.
- **X11 GL apps:** Mesa's GLX falls back to DRISW. With Zink and kopper, it presents through Vulkan's X11 WSI, which needs D-0030. Check `glxgears` and `glxinfo -B` after D-0030; it must say zink.
- **X11 Vulkan apps** (Wine without the Wayland driver, older games): D-0030.

### Order of work (amendment 2026-12-17)
Take 7.9 and section 9 as separate checks, one at a time, each confirmed on the phone before the next:
1. **Fullscreen:** KWin's window fills Pave (7.9, `session-window:` did not take).
2. **Shell:** wallpaper and panel are visible (`plasmashell`, 9.1 services, 9.2 settings).
3. **Window contents:** the Welcome Center is not black.
4. **Xwayland** has its socket and an X11 window shows (9.4).

### 9.5 Done when (Gate G4)
- E2, E5, E6 and E7 pass.
- KWin's effects (overview, desktop grid) run smoothly at the display rate.
- Plasma starts in under 30 s; record the time.
- Issue #1 is settled (§6.11): 30 minutes of glmark2 under Zink and 30 minutes of Plasma, no reboot, panic or device loss.

---

## 10. Phase 2: packaging and installation

### 10.1 Packages (all built in CI and attached to a GitHub release, with SHA256SUMS)

| Package | Content |
|---|---|
| `pave-mesa-vulkan-panvk-<ver>.aarch64.rpm` | The driver (§6.4) |
| `kwin-6.8.1-2.fc45.pave1.aarch64.rpm` (+ `kwin-wayland`, `kwin-common`, `kwin-libs` subpackages as Fedora splits them) | KWin with the dma-heap allocator |
| `mesa-26.3.2-<n>.fc45.pave1.aarch64.rpm` (every `mesa*` subpackage that is installed: `mesa-libEGL`, `mesa-dri-drivers`, `mesa-libgbm`, `mesa-filesystem`, …) | Fedora's Mesa with EGL patch 0037 (`mesa/`, built by `mesa-rpm.yml`; temporary until upstream has it) |
| `pave-guest-<ver>.aarch64.rpm` | `/usr/bin/pave` (the static musl CLI), `/usr/share/pave/` (the session defaults from §9.2), a man page, bash completion |
| `pave-<ver>.apk` | The app (signed; the key password never touches the repo, R3) |
| `pave` | The Termux launcher script (or part of the Termux `pave` package) |

### 10.2 Install flow (the user's view)
1. **In Termux:** `pkg install proot-distro && proot-distro install fedora`. This is already done on the phone.
2. **In Termux:** `curl -fsSL <release>/install-guest.sh | sh`. It:
   - Downloads `pave` to `$PREFIX/bin`.
   - Downloads the RPMs into `$PREFIX/tmp/pave-rpms/`.
   - Runs `proot-distro login fedora --shared-tmp -- dnf install -y /tmp/pave-rpms/*.rpm`, plus the desktop group from P0.4.
   - Creates the guest user.
   - Prints the one remaining step.
   - Each step prints what it does. Nothing runs without the user's yes when it is large (the desktop group).
3. **In Termux:** `pave start plasma`, or inside Fedora `pave start plasma`. Pave opens with Plasma.

**The flow the owner wants (2026-12-17), which the steps above must end up as:**
1. Install Fedora with `proot-distro` and log in.
2. Install the Pave PanVK driver.
3. Install Plasma the normal way (`dnf install`): nothing is compiled on the phone.
4. Install Pave as an app.
5. Type `pave`: a text menu that starts the display and a desktop such as KDE Plasma.

Where it stood on 2026-12-17, and what is missing:
- The driver RPM is built and tested; no release has it. The APK has no published release either.
- The text menu exists in the guest (`pave` without arguments). In Termux, `pave` opens a Fedora shell; opening the same menu there was offered, not decided.
- **KWin must arrive prebuilt.** Proposed: a small `dnf` repository of ours (driver, KWin, `pave-guest`) with a higher priority than Fedora's, so that a normal `dnf install plasma-desktop` takes our KWin. It replaces the `excludepkgs` line. Each Fedora KWin update then needs a build in CI (arm64 runner). The patched `mesa*` packages (A6) belong in the same repository, for the same reason. Publishing it needs the owner's yes.
- `pave-guest` is not packaged yet (the CLI was copied in by hand).
- The flow logs in as root; everything so far ran as the user `pave`. Test Plasma as root.
- First of all, Plasma has to show properly (7.9's note).

### 10.3 Uninstall
- `proot-distro login fedora -- dnf remove pave-mesa-vulkan-panvk pave-guest`, then `dnf distro-sync kwin 'mesa*'` (after removing the `excludepkgs` line) to return to Fedora's KWin and Mesa.
- The guest then has stock Fedora again.

---

## 11. Phase 7: performance

Measure before changing anything. Use the tools: `pave status` (fps and frame times), KWin's `supportInformation`, `perf` (Termux `perf` may not work with SELinux; `simpleperf` through adb does), and Mali counters (`PANVK_DEBUG=perf` if available, or the kbase perf ioctls behind PanVK's `perf_*` ops).

| Item | What to check | Possible real fix |
|---|---|---|
| P-1 proot overhead | Syscalls per frame in KWin and plasmashell: `strace -c -f -p <pid>`. proot emulates ptrace, so strace works inside the guest, slowly; count over a fixed number of frames. | Fewer syscalls on hot paths: the KCPU pool, batching `MEM_SYNC`, one `KICK` per submit. proot's seccomp filter already passes non-path syscalls without a trap (ioctl, read and write cost little). Path syscalls (open, stat) are the slow ones. Keep Qt's QML disk cache warm, run `kbuildsycoca6` once, and avoid indexing. |
| P-2 CPU placement | C8 result: is the guest (Termux's process tree) on the little cores or throttled while Pave is in front? | Android decides this per app. A real mechanism: Pave binds to a Termux service with `BIND_IMPORTANT`, which raises Termux's process importance to Pave's. Check whether `com.termux` exports a bindable service (RunCommandService is exported behind `com.termux.permission.RUN_COMMAND`, but `onBind` may return null). If none fits, ask the owner whether a small upstream-style change to Termux (an exported "keep-alive" binder) is acceptable. Do not try root-only cpuset writes. |
| P-3 Display path bandwidth | Size of KWin's buffers (LINEAR XRGB8888 at full resolution) at 120 Hz. | AFBC modifiers between PanVK and the Arm driver (7.3). KWin direct scanout of a fullscreen client into Pave: KWin's nested backend can pass the client's buffer up as an overlay/primary when it is fullscreen (check KWin's wayland backend for "direct scanout" support in 6.8; if missing, that is upstream work, not a hack). |
| P-4 GPU frequency | Mali DVFS under Pave + KWin + app load. | Nothing to tweak without root. Make sure work is batched (fewer, bigger submits) so DVFS sees real load. |
| P-5 Memory | RSS of KWin, plasmashell and apps against `heapBudget`. | Turn off unneeded Plasma services, use smaller font caches, and the lossy BCn option (D-0017) for games. |
| P-6 Zink overhead | KWin's GL → Zink → PanVK cost per frame. | Upstream Zink tuning env vars only if measured, e.g. `ZINK_DESCRIPTORS`. Report bugs upstream. |

**Done when:** a Plasma desktop with Firefox playing a 1080p video holds the display rate, with Pave's frame time under 8 ms. Measure the 120 Hz case and record the results.

---

## 12. Phase 8: games (Steam, Proton, FEX, DXVK, vkd3d-proton)

### 12.1 The decision and why
- **The emulation layer is FEX inside Wine (ARM64EC/WoW64)**, not FEX's Linux-syscall mode:
  - Linux-mode FEX running x86-64 Proton fails on 39-bit VA kernels today, and this phone is 39-bit.
  - The ARM64EC route runs Wine natively (aarch64). Only the game's x86 code is translated, by FEX's ARM64EC and WoW64 modules.
  - It is what Valve's Proton 11 ARM builds ("FEX-2604 for ARM64EC builds") and GameNative's Android Proton (`proton-11.0-3-arm64ec`, which runs on Android kernels) ship.
- **Graphics:** DXVK and vkd3d-proton built for ARM64EC (both projects support it), running on our PanVK through Wine's Vulkan (winevulkan → host Vulkan → `VK_DRIVER_FILES` → PanVK).

### 12.2 Steps
1. **Wine ARM64EC for Fedora 45:**
   - **Option A:** enable the COPR `lacamar/wine-arm64ec` (it builds for F42–44 and rawhide). If no F45 chroot exists, rebuild its SRPM for F45 with `rpmbuild --rebuild`. It needs `llvm-mingw` for ARM64EC; the SRPM brings or describes it.
   - **Option B** (if A fails): build Valve's `proton_11.0` Wine as ARM64EC with FEX, following GameNative's `proton-wine` build scripts. Use them as a build recipe only; their releases target Android's bionic layout, so do not use their binaries.
   - Record which option worked.
2. **FEX ARM64EC and WoW64 modules:**
   - `libarm64ecfex.dll` (x86-64 on ARM64EC) and `libwow64fex.dll` (32-bit x86 through WoW64), built from FEX-Emu with its ARM64EC and WoW64 targets (FEX's docs: "Building FEX for Wine/ARM64EC").
   - Use the FEX release that Proton 11 uses (FEX-2604 or newer).
   - Install them into the Wine prefix's system directory, or let the COPR package provide them.
   - Set `HODLL=libwow64fex.dll` for WoW64, as upstream Wine documents.
3. **DXVK and vkd3d-proton** ARM64EC builds, at the latest releases. Install them into the prefix (`setup_dxvk.sh`-style copy, or Proton's own layout).
4. **First tests:**
   - `vkcube.exe` (Vulkan through winevulkan).
   - A D3D11 sample (`d3d11-triangle` from the DXVK tests).
   - A D3D12 sample (`vkd3d-proton` tests), with `VKD3D_FEATURE_LEVEL=12_0` if needed.
   - Check `DXVK_HUD=devinfo,fps` and `VKD3D_DEBUG=warn` output: the device is PanVK, and the feature level is FL 11_1 or higher once D-0022/D-0024 are in.
5. **The Steam client.** Pick in this order:
   - **S1:** Valve's native arm64 Linux Steam client, if it is public by then. Check Valve's Steam for Linux beta notes for arm64. It would use Proton ARM64EC directly; this is the best case.
   - **S2:** the **Windows** Steam client inside the same Wine ARM64EC prefix. Steam's x86 parts run through FEX's WoW64 and ARM64EC modules. Games are launched by it inside the prefix with DXVK and vkd3d-proton. This needs no Linux-mode emulation. Known issues: the CEF web helper may need `-cef-disable-gpu` or `-cef-disable-gpu-compositing` (real Steam options).
   - **S3:** the x86 Linux Steam client through **Box64** (Fedora 45 has `box64` 0.3.6; 32-bit parts through Box64's box32 if enabled in Fedora's build, which you must check), with Proton x86-64 under Box64. Box64 is known to run Steam on ARM boards. 39-bit VA has been fine for Box64 on Android (Winlator).
   - **S4:** Linux-mode FEX (`fex-emu` from Fedora, if packaged for F45, plus `fex-emu-rootfs-fedora`), only when FEX fixes 39-bit hosts. Watch FEX releases after 2611 for "39-bit" or "Wine helper buffer".
6. **Wine on Wayland:** set `PROTON_ENABLE_WAYLAND=1`, or Wine's `winewayland.drv` through the registry (`HKCU\Software\Wine\Drivers\Graphics=wayland,x11`). Games then present through Mesa's Wayland WSI with dma-bufs straight to KWin, which is faster than X11 SHM. Use X11 (needs D-0030) only for titles that break on Wayland.
7. **Proot specifics:** proot's `--sysvipc` emulation is on by default (not with `--minimal`), which Steam and some games use. FEX's FAQ warns about Android's seccomp. Under the ARM64EC route, Wine makes the syscalls natively (aarch64), so the seccomp list matters as it does for any aarch64 program. Log any `SIGSYS` (`dmesg` is not readable; use `strace -f -e trace=none -e signal=SIGSYS`).

### 12.3 Done when (E10)
- One DX11 title and one DX12 title run, with names and fps recorded in `docs/STATUS.md`.
- A Steam client (S1, S2 or S3) logs in and starts a game.

---

## 13. Phase 9: bring Termux-native in line, and clean up
- **The same driver series for Termux (bionic):**
  - Build the new series with Termux's packaging (`scripts/build-package.sh`) and replace `patches/mesa` with `driver/patches`.
  - Android has no `/dev/dri` either, so the same code paths apply.
  - Retire the old zenithblue-derived patches.
- **Termux sessions drop the shim:**
  - With Pave's real `main_device` (7.1), implicit-fence latching (7.2), and Termux's KWin (`scripts/build-plasma.sh`) rebuilt with the dma-heap allocator, the render-node shim (`wayland/shim`: `drm.c`, `gbm.c`, `udev.c`, `egl_vendor.c`, `glvnd`) is no longer needed.
  - Termux KWin still needs `libudev` (linked, not used for devices). `libudev-zero` is a real library, not a shim.
  - Delete `wayland/shim` once nothing uses it, and update `docs/STATUS.md` and `README.md`.
- **Docs:** `driver/README.md` (the new series), `docs/USER-GUIDE.md` (Fedora flow), `docs/STATUS.md`, and `docs/LESSONS.md` (everything learned).

---

## 14. Roadmap and gates

| Phase | Content | Sections | Gate (all on the phone) | Model and effort (details in §16.2) |
|---|---|---|---|---|
| 0 | Prepare the phone and Fedora | §5 | C1–C8 recorded. Packages installed (after the owner's yes). `pave` works. The dev loop (P0.6) and the CTS (P0.7) work. | Sonnet medium. |
| 1 | Driver core (Group A) | §6.1–6.6 | **G1:** `vulkaninfo --summary` shows PanVK 1.4 on kbase. `dEQP-VK.api.smoke.*`, the sync groups from D-0005 and `dEQP-VK.api.external.*sync_fd*` pass. `vkcube --wsi wayland` runs on Pave from Fedora (needs 7.1). | Sonnet high for D-0001–D-0004 and D-0010–D-0013; **Opus high to xhigh** for D-0005–D-0009 and D-0014. |
| 2 | Driver packaging and CI | §6.4, §10 | **G2 (E3):** `dnf install` and `dnf remove` of the RPM are clean. CI produces the RPM. **Met 2026-12-15.** | Sonnet medium. |
| 3 | Pave: compositor, app, CLI | §7 | **G3 (E12):** the new controls match kvmdroid; `pave` works inside Fedora; no shim in guest sessions. | Sonnet medium; Sonnet high for 7.2 and 7.5. |
| 4 | KWin patch and the Plasma session | §8, §9 | **G4 (E2, E5, E6, E7):** Plasma on the GPU through Zink, nested in Pave. | Sonnet medium for 7.9 and §9, Sonnet high for 8.x. If a cause stays unconfirmed after two tries, **Opus high**. Issue #1 (§6.11, **Opus xhigh**) must be settled before G4. |
| 5 | Driver features (Groups B, C) | §6.7, §6.8 | **G5 (E4, E8):** BCn exact; GS, tessellation, non-solid fill, multi-viewport and cull distance exposed and tested; X11 Vulkan works. | **Opus xhigh** for D-0019–D-0024; **Opus high** for D-0015–D-0017; Sonnet high for D-0030; **Opus xhigh** for D-0018 (amended 2026-12-18: transform feedback is a new driver feature). |
| 6 | Conformance | §6.9 | **G6 (E9):** ≥ 99.5 % in the 1/16 sample, with no crashes or device losses. | Opus high. |
| 7 | Performance | §11 | **G7:** the display rate is held in the reference scenario. Results recorded. | Opus high. |
| 8 | Games | §12 | **G8 (E10):** one DX11 and one DX12 title; a Steam client runs. | Opus high. |
| 9 | Termux native in line; cleanup | §13 | **G9 (E11):** no shim anywhere; the old series is retired. | Sonnet medium. |

**Order from 2026-12-17:** 7.9 and section 9 (Plasma), with issue #1 (§6.11, kernel crash under Zink) worked in parallel and settled before G4, then D-0027a (incremental rendering, feasibility), then Phase 5 onwards. D-0027b comes before Phase 8.

**Development order inside Phase 1:**
1. D-0001 → D-0005.
2. D-0010, which already gives `vulkaninfo`.
3. D-0006 → D-0009, which give submissions.
4. D-0011 → D-0014.
5. Reorder the commits with `git rebase -i` driven by `GIT_SEQUENCE_EDITOR=<script>` (there is no interactive editor in the harness), so that the final series reads in the numbered order and builds at every step.

**What "first light" means:** `vkcube --wsi wayland` drawn by **our** driver, inside **Fedora**, shown by **Pave**. Aim for that before anything else in Phases 1–3. Concretely: Phase 1 up to D-0012 plus §7.1 and §7.2. Everything after builds on a working base.

---

## 15. Risks and fallbacks

| # | Risk | Likelihood | Fallback or answer |
|---|---|---|---|
| R-1 | The phone's kbase uAPI differs from the vendored headers in a struct layout | low (the current zenithblue-based driver already runs CTS on this phone) | Pick struct variants by the version-check minor. Test each ioctl in the D-0003/4/8 throwaway programs. |
| R-2 | KCPU queue limits (count per context, commands per enqueue) or latency hurt sync | medium | Pool size and batching (D-0005). Keep GPU-to-GPU dependencies as CQS waits in the ring (D-0009), which need no CPU fence. Use KCPU only where a sync_file has to cross a process boundary. |
| R-3 | SAME_VA in a 39-bit process: the GPU VA comes out of the same 256 GiB as the app's own mappings. FEX and games reserve a lot of VA. | medium for games | The heap size is bounded by VA (D-0013). In Wine, `WINEVMEMMAXSIZE` (as GameNative uses) caps Wine's reservations. Watch for `MEM_ALLOC` ENOMEM. |
| R-4 | proot makes Plasma start or run slowly (path syscalls) | high for start-up, low for steady state | Measure (P0.5, P-1). Reduce file-system churn (caches, no indexing). The steady-state hot path (rendering) is ioctl-heavy, and ioctls are cheap under proot. |
| R-5 | Android puts Termux's process tree (the guest) on little cores, or freezes it, while Pave is in front | medium | Termux's foreground service with "Acquire wakelock" keeps it unfrozen. For CPU placement see P-2. Do not use root-only tricks. |
| R-6 | `startplasma-wayland` fails in proot (session management, missing services) | medium | Fall back to the explicit start order of the real programs (§7.9). Report the cause in `docs/LESSONS.md`. |
| R-7 | Zink on the EGL software device misses something KWin needs (`EGL_EXT_image_dma_buf_import_modifiers`, `EGL_ANDROID_native_fence_sync`) | low–medium | Zink on a Vulkan driver with dma-buf export and import and SYNC_FD provides both. If not, fix it in Zink or PanVK (upstream), not in KWin. |
| R-8 | No sound device in proot | certain | PipeWire runs with no sink. Real fix: Termux's `pulseaudio` with AAudio/SLES output (Termux packages that exist), and Fedora's PipeWire connects to it through `PULSE_SERVER=unix:$PREFIX/tmp/pulse/native`. That is the standard PulseAudio protocol, not a shim. Do it in Phase 4 if the owner wants sound, and ask first. |
| R-9 | FEX ARM64EC cannot run a given game (anti-cheat, AVX-512, VA) | certain for some titles | Record each title and move on. EAC and BattlEye titles are out of scope. |
| R-10 | Fedora updates KWin and the excluded package falls behind | certain over time | `kwin-rebuild.sh` and CI (§8.2). Send the patch upstream so it disappears in time. |
| R-11 | Kraid (Rust) has a v14 bug | low–medium | Compare with the C backend (`PAN_USE_KRAID=`), report upstream, carry a fix as D-01xx. |
| R-12 | Upstream Mesa refactors PanVK CSF queue code during the work | medium | Rebase at most monthly (§6.2). Keep D-0006/7 small and mechanical so they rebase easily. Consider sending D-0001/D-0006/D-0007 upstream early, since they are useful to everyone. |
| R-13 | The driver or kbase takes the whole device down (reboot, kernel panic) under sustained Zink load; reported in issue #1 | **reported** | §6.11: collect, reproduce, narrow, fix. Gate G4 waits for it. Never run fault tests without the owner's yes. |

---

## 16. The task list for the implementing model

Copy this block into the first message of an implementation session. It is self-contained.

> You are implementing `docs/PLAN-FEDORA-PANVK.md` in `~/panvk-termux` (GitHub theonuverse/panvk-termux).
>
> **Read first:**
> - That plan, completely.
> - `docs/STATUS.md`, `docs/LESSONS.md`, `docs/CTS.md`.
> - The memory notes: phone-test-workflow, feedback-real-desktop-no-gimmicks, feedback-no-claude-contributor.
>
> **Hard rules:**
> - R1–R7 of the plan (§0). In short:
>   - No shims, fakes or LD_PRELOAD.
>   - No Claude co-author trailer in commits.
>   - No secrets in files.
>   - Ask before installing packages on the phone.
>   - Stop only your own processes.
>   - Clean, documented patches in the format of §6.3.
> - Work phase by phase (§14). A step is done only when its "Done when" test passes **on the phone**. Record every step in `docs/STATUS.md` with its ID, the date and the test result.
> - When reality contradicts the plan, write it in `docs/LESSONS.md`, adapt, and update the plan.
>
> **Access:**
> - SSH to Termux: port 8022, user u0_a448, host <phone address>. Use password authentication through `SSH_ASKPASS` with an env var that the owner gives you in the session. Run guest commands through `scripts/phone/guest.sh` (§P0.6).
> - adb: `/mnt/c/Users/<user>/AppData/Local/Android/Sdk/platform-tools/adb.exe`.
> - Reference trees in `~/research/`: `mesa-main`, `zenithblue-panvk`, `kwin` (tag v6.8.1), `plasma-workspace` (v6.8.1), `dxvk`, `vkd3d-proton`.
> - kvmdroid source: `/mnt/c/Users/<user>/Documents/kvmdroid/avfvm`.
>
> **Order:**
> 1. Phase 0 (§5): run checks C1–C8, then send the owner the package lists and wait for a yes.
> 2. Phase 1 (§6.6), aiming at first light (§14): our PanVK, inside Fedora, drawing `vkcube` into Pave.
> 3. In parallel, Phase 3 (§7): 7.1 and 7.2 first, because first light needs them; then the floating controls (7.5–7.7).
> 4. Then Phases 2, 4, 5, 6, 7, 8 and 9 in order.
>
> **Model check, before every step:**
> - Look up the step in §16.2 and compare the suggested model and effort with this session's. The model name is in your system prompt. If you cannot tell the effort level, ask the owner once per session.
> - If this session is weaker than the suggestion, do not start the step. Say exactly what to switch to, for example "D-0009 needs Opus at high or xhigh effort: run `/model opus` and `/effort xhigh`, then tell me to continue", and wait.
> - If the stop rule (§16.1) triggers, mark the step blocked and say which stronger model or effort to try next.
>
> **Ticking off:** when a step's Done-when test passes on the phone, tick its box in §16.3 of the plan, add its line to `docs/STATUS.md`, and commit both locally, together with the step's changes. Follow R2: no co-author trailer and no push unless asked.
>
> **Report** after each gate (G1–G9): what passed, what did not, what changed in the plan.

### 16.1 Sessions, verification, and when to stop

- **Reading:** the first session reads the whole plan. Later sessions read §0, §14, `docs/STATUS.md`, `docs/LESSONS.md` and the section of the current step, not everything again.
- **One hard step per session:** D-0005, D-0008, D-0009, D-0016, D-0019, D-0021 and D-0022 each get a session of their own.
- **Verification:** a step is done only when its Done-when test has run **on the phone**, and `docs/STATUS.md` holds the command and the result (counts for CTS runs, for example "dEQP-VK.api.smoke.*: 7/7 pass").
- **The stop rule:** after **3 distinct, reasoned fix attempts** at the same failing test, stop.
  - Write into `docs/LESSONS.md` what was tried and the evidence.
  - Mark the step "blocked" in `docs/STATUS.md`.
  - Tell the owner.
  - Never weaken the test, hide the feature to make a test pass, or add an environment-variable workaround.

### 16.2 Which model and effort for which step (an honest estimate)

| Steps | Kind of work | Suggested |
|---|---|---|
| Phase 0; D-BUILD and the RPM; 7.1, 7.3, 7.4, 7.6–7.10; 9.x; 10.x; 13 | Integration with exact instructions | Sonnet, medium effort |
| D-0001, D-0002, D-0010–D-0013, D-0030; 7.2; 7.5; 8.1–8.2 (D-0018 moved to Opus xhigh by its 2026-12-18 amendment) | Moderate code with clear references | Sonnet, high effort |
| D-0003, D-0004 | ioctl work; a working reference runs on this phone | Sonnet high, or Opus |
| D-0005–D-0009, D-0014 | New sync design and the GPU ring. Hangs are hard to debug. | Opus, high to xhigh |
| D-0015–D-0017 | Bit-exact decoders, image plumbing | Opus, high |
| D-0018 (amended), D-0019–D-0024 | Compiler and hardware work; D-0021 needs hardware research | Opus, xhigh |
| D-0027; issue #1 (§6.11) | GPU command streams, firmware and kernel behaviour | Opus, xhigh |
| Phase 6 triage, Phase 8 | Long investigations with many unknowns | Opus, high |

A weaker model can do the first two rows reliably. The rows from D-0005 down are where a medium-effort run is likely to stall or "pass" with a shortcut. That is why the stop rule above exists.

### 16.3 The checklist, step by step (tick here and in `docs/STATUS.md`)

**Phase 0**
- [x] P0.1 checks C1–C8
- [x] P0.2 `pave` (2026-12-19)
- [x] P0.3 guest user, runtime directory, time zone, locale (2026-12-19)
- [x] P0.4 packages (owner's yes)
- [x] P0.5 baselines (2026-12-19, numbers in STATUS)
- [x] P0.6 development loop (guest.sh, sync, dev build, dev ICD)
- [x] P0.7 CTS for the guest

**Phase 1**
- [x] D-0001 meson option
- [x] D-0002 uAPI headers
- [x] D-0003 kbase device
- [x] D-0004 kbase memory
- [x] D-0005 sync provider
- [x] D-0006 kmod CSF primitives (panthor)
- [x] D-0007 PanVK uses them
- [x] D-0008 kbase CSF primitives
- [ ] D-0009 user-ring submit
- [x] D-0010 enumeration, DRM-less devices
- [x] D-0011 AUTO_VA on v10+
- [x] D-0012 external memory, SYNC_FD
- [x] D-0013 heaps and budget
- [x] D-0014 device loss

**Phase 2**
- [x] D-BUILD CI
- [x] RPM spec
- [x] install and remove test

**Phase 3**
- [x] 7.1 main_device
- [x] 7.2 implicit fences
- [x] 7.3 formats
- [x] 7.4 no DRM assumptions
- [x] 7.5 DisplayControls
- [x] 7.6 DisplayKeys
- [x] 7.7 theme and trackpad
- [x] 7.8 CLI in the guest
- [x] 7.9 guest Plasma session without shims (2026-12-19: no PRELOAD/TWL_ in KWin's environ)
  - [x] 7.9a KWin's window is fullscreen in Pave (2026-12-17)
  - [x] 7.9b wallpaper and panel are visible on the GPU (2026-12-18)
  - [x] 7.9c window contents show (Welcome Center) (2026-12-18)
    - **Findings 2026-12-17 (Sonnet medium):**
      - KWin composites a client's window, with its Breeze title bar, through Zink on PanVK inside Pave: `vkcube --wsi wayland` on KWin's socket shows the cube. So 7.9c is not KWin's output path.
      - With `QT_QUICK_BACKEND=software` the whole Plasma desktop shows (wallpaper, panel, icons, clock): **7.9b is the same cause.** plasmashell and the Welcome Center draw through Qt Quick's OpenGL on Zink and come out black.
      - **Any Zink GL client on a Wayland EGL surface renders black**, on KWin's socket (the window is transparent there) and straight on Pave (`pave run es2gears_wayland`, `eglgears_wayland`: black, also with `ZINK_DEBUG=flushsync TWL_GL_FLUSH_SYNC=1`). Vulkan WSI clients work. So the fault is in Zink's EGL-Wayland path (kopper) on this driver or in what Pave/KWin do with its buffers: not found yet.
      - Zink reports only GL 2.1 and ES 2.0: PanVK has no `VK_EXT_transform_feedback`, which Mesa needs for ES 3.0. `panvk_enable_gs_xfb` turns on `geometryShader` only (`~/.drirc`, `<application name="Default">`; `executable=""` does not match). D-0018's text assumes XFB exists; it does not in this tree. `MESA_GLES_VERSION_OVERRIDE=3.2` makes KWin's two `GL_FRAMEBUFFER_INCOMPLETE_ATTACHMENT` errors go away, but changes nothing else visible; plasmashell is black with it too.
      - Stopgap in the guest: `~/.config/plasma-workspace/env/zz-dbg.sh` sets `QT_QUICK_BACKEND=software`. Delete it to go back to the GPU.
      - **Cause found and fixed 2026-12-17 (Opus high):** with no render node, Mesa's EGL Wayland DRM setup fails and `eglInitialize` falls back to the swrast loader; `GALLIUM_DRIVER=zink` then runs Zink on a software winsys, and Zink's `flush_frontbuffer` only presents kopper swapchains, so the `wl_shm` buffers stay empty (`WAYLAND_DEBUG`: `mesa egl swrast display queue`, `wl_shm_pool.create_buffer`). `LIBGL_ALWAYS_SOFTWARE=1` does not help (Zink then asks for a CPU device). Driver patch 0037 (`egl/wayland: keep Zink when the compositor names no usable render node`) retries with the no-render-node setup and keeps Zink, so kopper presents dma-bufs through PanVK's Wayland WSI, as X11 already does.
      - Tested with a separate guest build (`~/build/mesa-gl`: `-Dgallium-drivers=zink -Degl=enabled -Dgles2=enabled -Dopengl=true -Dglvnd=enabled -Dllvm=disabled`, 6 min 42 s on the proot farm), picked per process with `__EGL_VENDOR_LIBRARY_FILENAMES=~/build/mesa-gl/egl_vendor.json`: es2gears and a Qt Quick window draw on Pave; plasmashell started that way under KWin shows wallpaper and panel on the GPU.
      - **Not shipped yet.** Our RPM builds only the Vulkan driver; clients load Fedora's `mesa-libEGL` 26.3.2. Ways to ship it are an owner decision (see STATUS). Two facts for that choice: KWin on our 27.0-devel EGL advertises no `zwp_linux_dmabuf_v1` (clients then cannot make a swapchain on it), and `eglinfo` with that build hits `driQueryOptionb: Assertion cache->info[i].name != NULL` after listing the Wayland configs. Neither is investigated.
      - The stopgap file (`QT_QUICK_BACKEND=software`) is back in the guest until then.
      - **Done 2026-12-18 (Sonnet medium):** CI built `mesa-26.3.2-2.fc45.pave1` (run 50180079371, 15 min; two script fixes first, see LESSONS). Installed in the guest: 9 packages (`mesa-filesystem`, `-libgbm`, `-dri-drivers`, `-libEGL`, `-libGL`, the three `-devel`, `-vulkan-drivers`) and `excludepkgs=kwin*,mesa*` (also holds back `mesa-demos` and `mesa-libGLU`, which are not rebuilt). `zz-dbg.sh` deleted. In `pave start`: KWin's socket advertises `zwp_linux_dmabuf_v1` v6 (so the patched 26.3.2 EGL keeps it, unlike the 27-devel build); KWin's renderer is `zink Vulkan 1.4(Mali-G1-Ultra MC12 (MESA_PANVK))`; plasmashell (no `QT_QUICK_BACKEND`) shows wallpaper and panel and has `libEGL_mesa` 26.3.2, Zink and `libvulkan_panfrost` loaded; `plasma-welcome` shows its text, artwork and buttons. Vulkan still picks PanVK 27.0.0-devel (dev ICD); Fedora's 26.3.2 only adds llvmpipe (CPU).
      - **KWin restart, fixed 2026-12-18 (Sonnet medium):** the 7.9a watcher used to send one pid and exit, so a KWin that `kwin_wayland_wrapper` restarted after a crash was not matched. It now watches while the session's process group has members and sends `wm session-pid:<pid>` whenever the pid changes (`PAVE_DEBUG=1` keeps its `watch.log`; there is none otherwise). `pave stop` sent SIGKILL only if the group leader was still alive after 3 s, so a restarted KWin and `plasma-keyboard` outlived it; it now checks the whole group. Phone: `kill -ABRT` on KWin gives a new pid, one fullscreen window in `pave status --json`; `pave stop` leaves no guest process and no watcher. Test: `a_new_session_pid_replaces_the_old_one` (core `tests/ctl.rs`).
      - **plasmashell after a KWin crash:** it exits and nothing restarts it, so the screen is empty. `startplasma-wayland` first asks `org.freedesktop.systemd1` over D-Bus (fails: the guest has no systemd) and then starts `plasmashell` itself; the unit that supervises it on a real system, `plasma-plasmashell.service`, has `Restart=on-failure`. Log: `Wayland connection broke`, `Could not create a shell surface object`, `QRhiGles2: Context is lost`. Its exit status was not captured. Open: whether to supervise it like the non-guest start does (its loop restarts `plasmashell` while KWin runs), which is a design choice for the owner (R1: real Plasma restarts it through systemd).
      - **Route chosen 2026-12-18 (owner):** rebuild Fedora's `mesa` 26.3.2 with 0037 in CI (Sonnet medium). 0037 applies to the 26.3.2 tarball and to Fedora's spec (one Fedora patch, a meson one) with line offsets only. Files: `mesa/`, `scripts/ci/mesa-rebuild.sh`, `.github/workflows/mesa-rpm.yml`, `scripts/guest/mesa-install.sh`. To do on the phone after the CI build and the owner's yes: install, check that KWin advertises `zwp_linux_dmabuf_v1` on 26.3.2's EGL (so far only the 27-devel EGL was tried), delete `zz-dbg.sh`, check 7.9b and 7.9c.
      - Zink reports only GL 2.1 and ES 2.0 because PanVK lacks `VK_EXT_transform_feedback`. That is separate driver work for **Opus xhigh**, like the rest of Group B. KWin and Plasma run on ES 2.0.
- [x] 7.10 doctor

**Phase 4**
- [x] 8.1 KWin patch
- [x] 8.2 KWin RPM
- [x] 9.1 services (2026-12-19)
- [x] 9.2 configuration (2026-12-19)
- [x] 9.3 environment (decide `GALLIUM_DRIVER` and `KWIN_DISABLE_VULKAN`) (2026-12-19; `KWIN_DISABLE_VULKAN` dropped, `GALLIUM_DRIVER=zink` kept)
- [x] 9.4 Xwayland (2026-12-19; GLX/Vulkan on X11 wait for D-0030)
- [ ] 9.5 gate (2026-12-19: E6 passes; E2 and E7 pass apart from Firefox on the GPU; open: Overview at 12 to 29 fps (Phase 7), Firefox WebGL on the GPU, vkcube and GL under Xwayland (D-0030); STATUS 19)

**Issue #1 (§6.11), settled before G4**
- [~] I-1 collect from the reporter (owner approves the reply): questions posted 2026-12-18, no answer yet (checked 2026-12-19)
- [x] I-2 reproduce on the phone (owner starts the stress run): 2026-12-19, 30 min glmark2 under Zink inside Plasma, no reboot, panic or device loss; not reproduced on the Xiaomi (STATUS 20). Two KWin stalls of 24 to 30 s seen (LESSONS, "KWin stalls under an unthrottled GPU client")
- [ ] I-3 narrow (waits for the reporter's G615 data from I-1; the KWin stall was Plasma dimming the screen, the owner's observation, skipped 2026-12-19)
- [ ] I-4 fix or contain; 30-minute runs clean (both 30-minute runs done and clean of crashes on the Xiaomi; the reporter's crash is not reproduced, so nothing to fix yet)

**After gate G4**
- [x] D-0027a incremental rendering, feasibility (2026-12-19: works on kbase with a shared kernel group and a heap of 2 chunks or more; LESSONS, patch 0038 entry)

**Phase 5**
- [x] D-0015 BC decoder (2026-12-19, patch 0042: our own code, 2-4.7x faster than the first version, squashed 2026-12-20; `tools/bcn-test`: 110 of 110 bit-exact on lavapipe and PanVK)
- [x] D-0016 BC emulation
- [x] D-0017 AFBC/ASTC (2026-12-20, patches 0044-0053: BC1 -> ASTC, BC4/BC5 -> R8/RG8, BC2/BC3/BC7 -> AFRC at 12 bpp, all opt-in with `panvk_bcn_lowmem`; blocks plane linear; owner: as-is, no more games for now, scratch refill out)
- [ ] D-0018 GS/XFB default
- [ ] D-0019 non-solid fill
- [ ] D-0020 cull distance
- [ ] D-0021 multi-viewport
- [ ] D-0022 tessellation
- [ ] D-0023 depth bounds
- [ ] D-0024 VS stores
- [ ] D-0025 fp64 (optional)
- [ ] D-0030 X11 without DRI3

**Before Phase 8**
- [ ] D-0027b incremental rendering on kbase

**Phase 6**
- [ ] smoke run
- [ ] 1/16 sample
- [ ] D-01xx fixes
- [ ] E9

**Phase 7**
- [ ] P-1 to P-6 measured and handled

**Phase 8**
- [ ] Wine ARM64EC
- [ ] FEX modules
- [ ] DXVK/vkd3d
- [ ] samples
- [ ] Steam (S1/S2/S3)
- [ ] E10

**Phase 9**
- [ ] Termux on the new series
- [ ] shim deleted
- [ ] docs

---

## 17. Sources (web facts used in this plan, checked 2026-12-12/13)
- FEX-Emu FAQ (Android "not a target", seccomp, SysV IPC): https://wiki.fex-emu.com/index.php/FAQ
- 39-bit VA hosts and "Failed to initialize Wine helper buffer" (FEX 2611.1): https://github.com/StonkGuy/eac-arm64-emulation-poc
- FEX issue on ARM64EC/WoW64 as the Wine integration: https://github.com/FEX-Emu/FEX/issues/5222
- GameNative ARM64EC Proton for Android (proton-11.0-3, FEX unixlib loader, `WINEVMEMMAXSIZE`): https://github.com/GameNative/proton-wine/releases
- Proton 11 Beta with "FEX-2604 for ARM64EC builds": https://www.gamingonlinux.com/2026/05/proton-11-0-1-beta-3-brings-fex-upgrades-for-linux-arm64-like-the-steam-frame/page=1/
- Hangover 11.0 (Wine + FEX/Box64): https://phoronix.com/news/hangover-11.0-released
- Fedora FEX change: https://fedoraproject.org/wiki/Changes/FEX
- Fedora wine aarch64 builds disabled: https://bugzilla.redhat.com/show_bug.cgi?id=2339001
- COPR Wine ARM64EC for Fedora: https://copr.fedorainfracloud.org/coprs/lacamar/wine-arm64ec
- Steam arm64 snap (x86 Steam with FEX): https://discourse.ubuntu.com/t/call-for-testing-steam-snap-for-arm64/74719
- Mali-G1 support in Mesa 26.2: https://phoronix.com/news/arm-mali-g1-pro-mesa-26.2
- Fedora 45 package versions: https://mdapi.fedoraproject.org/f45/pkg/<name> (queried 2026-12-13)

Code read for this plan, at the versions named in §3:
- Mesa: `src/panfrost/{lib/kmod,vulkan,genxml,compiler}`, `src/freedreno/vulkan/tu_knl*.cc`, `src/vulkan/{runtime,wsi}`, `src/gallium/drivers/zink`, `src/egl`, `src/poly`, `src/asahi/{vulkan,compiler}`.
- KWin 6.8.1: `src/core/{gpumanager,renderdevice,udmabufallocator}.cpp`, `src/backends/wayland/*`, `src/opengl/eglswapchain.cpp`, `src/helpers/wayland_wrapper/kwin_wrapper.cpp`, `src/main_wayland.cpp`.
- plasma-workspace 6.8.1: `startkde/startplasma.cpp`, `startkde/plasma-session/startup.cpp`.
- zenithblue-oss/panvk-kbase-android (cf70e02b): `kbase_kmod.c`, patch families and `docs/`.
- DXVK master: `src/dxvk/dxvk_device_info.cpp`. vkd3d-proton master: `libs/vkd3d/device.c`.
- kvmdroid: `ui/display/DisplayControls.kt`, `DisplayKeys.kt`, `DisplayScreen.kt`, `Theme.kt`.
- This repo: `wayland/core/src/{dmabuf,render,compositor}.rs`, `wayland/cli/src/{session,env,paths,compositor}.rs`, `wayland/app/src/com/termux/pave/{FloatingMenu,MainActivity,TouchInput,ExtraKeys}.kt`.
