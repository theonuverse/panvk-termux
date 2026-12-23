# Fedora in proot, PanVK on kbase, KDE Plasma in Pave: the implementation plan

Written 2026-12-13 for the implementing model and the owner. Shortened 2026-12-23: finished steps keep their result and the facts later steps need; how they were planned and measured is in this file's git history and in the patches' commit messages. Section numbers stay, because patches and code name them.

---

## 0. How to use this document

**For the implementing model:**
1. Read `docs/STATUS.md` first, then §0, §14 and the section of your step here, then `docs/LESSONS.md` and `docs/CTS.md`.
2. Work in the order of §14 (from 2026-12-23: [PROMPT-FINISH-DRIVER.md](PROMPT-FINISH-DRIVER.md)).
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
- **Termux sshd:** `ssh -p 8022 <PAVE_PHONE>`; the address is in `scripts/phone/phone.local`, which git ignores. `~/.ssh/known_hosts` on the PC holds the current host keys (updated 2026-12-13 after the Termux reset, checked against the key files on the phone). If ssh ever reports a changed key again, stop and ask the owner; do not accept it blindly.
- **adb:** `ADB` in `scripts/phone/phone.local`.
- **Reference clones on the PC** (outside the repo, under `~/research/`):
  - `mesa-main`: upstream Mesa main, blobless clone.
  - `zenithblue-panvk`: github.com/zenithblue-oss/panvk-kbase-android.
  - `kbase-r52`: Arm's kbase kernel driver, to look up what an ioctl does.
  - `kwin`: invent.kde.org, master plus tag `v6.8.1`.
  - `plasma-workspace`: tag `v6.8.1`.
  - `dxvk` and `vkd3d-proton`.
- **kvmdroid** (the owner's app, the model for the new floating controls): `KVMDROID` in `scripts/phone/phone.local`.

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
| E1 | `pave` in Termux (one command) opens a Fedora 45 shell, and `pave <args>` runs our CLI inside it. Inside Fedora the command is also `pave`. (Owner, 2026-12-13: the command is `pave` on both sides, not `pave-fedora`.) |
| E2 | Inside Fedora, `pave start plasma` brings up the Pave app if it is not running, then starts a full KDE Plasma session that fills Pave's display. Touch, trackpad, keyboard, IME and clipboard all work through Pave. `pave stop` ends it cleanly. |
| E3 | The driver is our own patch series on pinned upstream Mesa, built with meson, packaged as an RPM (`pave-mesa-vulkan-panvk`). `dnf install` and `dnf remove` work cleanly. It does not touch Fedora's own Mesa packages. |
| E4 | `vulkaninfo --summary` shows the Mali GPU on PanVK with `apiVersion` 1.4.x, plus `textureCompressionBC`, `geometryShader`, `tessellationShader`, `fillModeNonSolid`, `multiViewport` and `shaderCullDistance` all true. |
| E5 | `vkcube --wsi wayland` and `vkcube` under Xwayland run at the display rate with no tearing or flicker. `eglgears_wayland`, `glmark2-wayland` and Firefox WebGL render on the GPU through Zink. |
| E6 | KWin composites on the GPU: `qdbus-qt6 org.kde.KWin /KWin org.kde.KWin.supportInformation` shows the OpenGL renderer as `zink Vulkan 1.4(Mali-… (PanVK))`, not llvmpipe. | (in the guest, set `DBUS_SESSION_BUS_ADDRESS` from KWin's `/proc/<pid>/environ` first)
| E7 | Dolphin, Konsole, Kate, System Settings, Firefox and an X11 app (xterm, or Steam's UI) work as on a real Plasma desktop. |
| E8 | BC1–BC7 textures decode exactly (CTS `dEQP-VK.texture.compressed.*bc*` passes). DXVK games show correct textures. |
| E9 | In the Vulkan CTS (`vk-default`, first 1 test in 16, in Phase 6 all of it), at least 99.5 % of executed tests pass, with no device loss or crash. Remaining failures are listed in `docs/CTS.md`. |
| E10 | Windows games run through Wine/Proton ARM64EC with FEX: one DX11 title (DXVK) and one DX12 title (vkd3d-proton). A Steam client runs (see Phase 8 for which one). |
| E11 | `grep -r LD_PRELOAD`, `ls /dev/dri` and a search for shim libraries in the guest and the session environment find nothing of ours. No fake device nodes, shims or wrapper libraries remain. |
| E12 | Pave's floating controls match kvmdroid's `DisplayControls`: a 44 dp handle, a 3×2 tile panel, the same colours, motion, drag and back behaviour. There are no L/R mouse buttons. |

---

## 2. Assumptions and decisions

| # | Assumption or decision | Why |
|---|---|---|
| A1 | **"Pave as a program inside proot" means:** a static build of the `pave` CLI (`wayland/cli`) runs inside Fedora. It starts the Pave Android app (through Termux's `am`, which a non-isolated proot-distro container can run), waits for its control socket, and starts sessions. The compositor itself stays in the Android app, because only an Android app can own an Android display surface, touch input and the IME. | Only an app can draw to the Android screen. Everything else (sessions, settings, the TUI) works from Fedora. |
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

Checked on the phone and in the sources on 2026-12-12 and 2026-12-13, the phone again on 2026-12-23. If something here turns out wrong, fix it here first.

### 3.1 The phone
- Model 2602EPTC0G (Xiaomi 17T Pro), Android 17 since 2026-12-16 (HyperOS 4), MediaTek `mt6993`.
- GPU: Mali with the kbase driver, CSF, arch **v14** (Mali-G1-Ultra MC12, GPU id 0xe8800010). kbase uAPI 1.38. Vendor Vulkan and EGL: `mali`.
- Kernel `6.12.69-android16-6` (GKI; `6.12.38` before the update), 4 KiB pages, **39-bit user VA** (top of stack `0x7ff9fc7000`), seccomp filter mode 2, NoNewPrivs 0.
- CPU: 8 cores with SVE2, SME2, i8mm, bf16, LRCPC3, LSE atomics, BTI and PAC.
- Memory: 11.2 GB RAM, about 4.4 GB of it available, plus 12 GB swap. `/data` has 328 GB free.
- Device nodes, as the Termux app uid `u0_a448` (SELinux `untrusted_app_27`) sees them:

| Node | Mode | Usable | Notes |
|---|---|---|---|
| `/dev/mali0` | `crw-rw-rw-` 10,94 | **yes** | the kbase GPU device |
| `/dev/dma_heap/system` | `cr--r--r--` 248,0 | **yes** | `DMA_HEAP_IOCTL_ALLOC` works on an `O_RDONLY` fd |
| `/dev/dma_heap/system-uncached` | present | **yes** | write-combined CPU mappings |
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
  - The guest can run Termux's `am` to start the Pave app (checked).
- The guest is a Fedora 45 container (`fedora`, OCI image `fedora:45` aarch64) with Plasma, the build tools, the CTS and our packages.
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

**PanVK features upstream at the pin** (`panvk_vX_physical_device.c`; what our series adds is in §6.5):
- **Vulkan version:** 1.4 on v10+. Only v10 is marked conformant; every other arch prints the non-conformant warning (`panvk_physical_device.c:453`).
- **Behind options:**
  - Geometry shaders and transform feedback come from the shared `src/poly` library, behind the drirc option `panvk_enable_gs_xfb` (off upstream, on by default in our series).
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

### 3.4 KWin 6.8.1 (Fedora 45 has 6.8.4 now; the facts hold)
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

**DXVK master: hard-required features that upstream PanVK lacks**

| Feature | PanVK upstream | How this plan provides it |
|---|---|---|
| `textureCompressionBC` | native only | D-0015 to D-0017: done |
| `fillModeNonSolid` | no | D-0019: done |
| `multiViewport` | no | D-0021: done |
| `shaderCullDistance` | no | D-0020: done |
| `geometryShader` | behind drirc `panvk_enable_gs_xfb` | D-0018: done, on by default |
| `depthBounds` | no | optional in DXVK; **D-0023, open** |
| `tessellationShader` | no | optional, but needed for FL 11_0: **D-0022, open** |

Every other hard requirement is already exposed upstream, at least on v10+:
- Core features: `depthBiasClamp`, `depthClamp`, `dualSrcBlend`, `fragmentStoresAndAtomics`, `fullDrawIndexUint32`, `imageCubeArray`, `independentBlend`, `multiDrawIndirect`, `occlusionQueryPrecise`, `robustBufferAccess`, `sampleRateShading`, `samplerAnisotropy`, `shaderClipDistance`, `shaderImageGatherExtended`, `shaderInt16` and `shaderInt64`.
- Vulkan 1.1–1.3 features: `bufferDeviceAddress`, descriptor indexing, `scalarBlockLayout`, `timelineSemaphore`, `vulkanMemoryModel`, `inlineUniformBlock`, `dynamicRendering`, `synchronization2` and `maintenance4`.
- Extensions: `robustness2` with `nullDescriptor`, `maintenance5` and `maintenance6`.

DXVK accepts the device since patch 0067 (feature level 10_1; 11_0 needs tessellation).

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
               pave (static CLI) → starts the Pave app (Termux am), waits for the ctl socket, starts the session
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
| **EGL for apps** | Wayland platform, swrast path with kopper. `MESA_LOADER_DRIVER_OVERRIDE=zink` and `GALLIUM_DRIVER=zink`, and patch 0037 in Fedora's `mesa` (without it Zink cannot present when there is no render node). |
| **KWin** | Software render device keyed by the dma-heap `dev_t`. Pave advertises that same `dev_t` as the linux-dmabuf `main_device`, so `compatibleRenderDevice(main_device)` finds it. |
| **Xwayland** | Started by KWin with no glamor (there is no GBM). X11 apps use SHM. X11 Vulkan apps use Mesa's X11 WSI software-present path (D-0030). |

**New code needed for all of this:**
- The PanVK kbase backend (like Turnip's KGSL backend).
- One KWin allocator (like its own `UDmabufAllocator`).
- Pave changes.
- One Mesa EGL patch for Wayland without a render node (0037, `mesa/`).
- One Mesa WSI patch for X11 without DRI3 (D-0030, open).

There are no shims.

### 4.4 Repository layout

```
driver/            the Mesa patch series (patches/, mesa.lock), its RPM spec, how to build and rebase
kwin/              two KWin patches for Fedora's kwin; upstream/ has them for KDE's master
mesa/              patch 0037 (EGL) for Fedora's own mesa packages
scripts/driver/    fetch.sh apply.sh export.sh phone-sync.sh rpm.sh
scripts/phone/     guest.sh (one command in the guest, from the PC), farm.sh
scripts/guest/     mesa-dev.sh, mesa-install.sh, kwin-rebuild.sh, farm.sh, pave (the Termux launcher)
scripts/ci/        mesa-rebuild.sh, used by .github/workflows/mesa-rpm.yml
wayland/           Pave: core (compositor), app, cli, smoke (tests on the phone), shim (Termux only, goes in Phase 9)
tools/             cts, bcn-test, gs-test, dxcube, fence-check
patches/mesa, packages/, scripts/build-*.sh, scripts/install.sh
                   the released Termux path: `release.yml` still builds it; retired in Phase 9
```

---

## 5. Phase 0: prepare the phone and Fedora (done)

- **P0.1 to P0.5** done 2026-12-13 to 19: the checks C1 to C8 are in §3 and LESSONS, `pave` (`scripts/guest/pave`) opens the guest from Termux, the guest user is `pave`, all packages came with the owner's yes.

### P0.6 The development loop: build, deploy, test
1. Edit and commit in `build/mesa`.
2. `PW_SSH=<from the owner> scripts/driver/phone-sync.sh`: the guest's `~/src/mesa` gets the same tree (everything patched is rebuilt then, about 6 minutes; copying only the changed files rebuilds in seconds).
3. `scripts/phone/guest.sh 'ninja -C ~/build/mesa-dev'`: the dev build (asserts on), used through `VK_DRIVER_FILES=~/.local/share/pave-dev/icd.json`. `~/build/mesa-rel` has the package's options (`icd-rel.json`, needs `~/build/reltools` first in PATH): **measure speed only with it.**
4. Test, then `scripts/driver/export.sh`. Package: raise `release` in `driver/mesa.lock`, copy `driver/` and `scripts/driver/` to the guest's `~/pave-rpm`, `MESA=~/src/mesa JOBS=3 scripts/driver/rpm.sh` there.
- **Long jobs:** `guest.sh -d '<cmd> > ~/logs/<name>.log 2>&1'`.
- **Pictures:** `adb exec-out screencap -p`. Motion: `adb shell screenrecord`.

### P0.7 The Vulkan CTS for the guest
Built (`tools/cts/build-guest.sh`), in the guest's `~/cts`. How to run it: `docs/CTS.md`.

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
| `phone-sync.sh` | Copies the state of `build/mesa` to the guest's `~/src/mesa` (one diff against `mesa.lock`). |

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

### 6.4 Meson, the RPM and CI
- The release options are in `driver/rpm/pave-mesa-vulkan-panvk.spec`, the dev build's in `scripts/guest/mesa-dev.sh`. `-Dpanfrost-kmds=panthor,kbase` keeps the panthor paths building.
- `--libdir=lib64/pave-mesa` keeps our library apart from Fedora's. The RPM installs the ICD file `/usr/share/vulkan/icd.d/pave_panvk.aarch64.json` and Mesa's drirc defaults in `/usr/share/pave-mesa/drirc.d`; Fedora's Mesa is not touched. Fedora's own PanVK finds no DRM device and reports none, which is harmless.
- `-Dpanfrost-rust=true`: Kraid is the compiler for v9+. `PAN_USE_KRAID=` (empty) compares against the C backend, for diagnosis only.
- `%build` needs network: Meson fetches the Rust crates Mesa wraps (hashes in `subprojects/*.wrap`). Only aarch64: `kbase_kmod.c` uses arm64 instructions. No debuginfo, no source RPM. `N` in `1.pave<N>` is the `# release:` line of `driver/mesa.lock`.
- **D-BUILD:** `.github/workflows/driver-rpm.yml` builds the same RPM on GitHub's arm64 runner in about 4 minutes, after a push. On the phone it takes 13 minutes or more.

### 6.5 The patch series

Every row becomes one patch, sometimes two. IDs are `D-NNNN`, and the patch file is `NNNN-<area>-<slug>.patch`.

**Group A: build, kernel back-end, a working device (done)**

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
| D-0020 | panvk: `shaderCullDistance` |
| D-0021 | panvk: `multiViewport` |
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
- Start with the open failures in `docs/CTS.md`.

### 6.6 Group A in detail (done 2026-12-13 to 19)

| Step | Patches | What it is, and what later steps should know |
|---|---|---|
| D-0001, D-0002 | 0001, 0002 | `-Dpanfrost-kmds`; the kbase uAPI headers |
| D-0003, D-0004 | 0003 to 0005, 0017, 0020 | `kbase_kmod.c`: device and memory. SAME_VA: the CPU's and the GPU's address are the same. Shareable memory comes from `/dev/dma_heap/system` and is imported |
| D-0005 | 0006, 0009, 0033, 0054 | the sync provider: CQS objects in CSF event memory, KCPU queues for sync files |
| D-0006 to D-0009 | 0007, 0008, 0010 to 0015, 0021, 0022, 0024 to 0027 | CSF primitives in `pan_kmod`, and the user-ring submission (`csf/panvk_vX_queue_submit_ring.c`): one 64 KiB ring per subqueue, entries padded to 64 bytes, one line always free |
| D-0010, D-0011 | 0016, 0018, 0019 | `/dev/mali0` is enumerated without DRM; every `VkDevice` opens the node again; the kernel assigns GPU addresses |
| D-0012, D-0013 | 0023, 0028 to 0032 | dma-buf and SYNC_FD; heap size and budget from kbase |
| D-0014 | 0034 to 0036 | device loss reaches waits, queries and submits |
| kernel group | 0038 to 0041 | one kernel group per queue group on uAPI 1.35 and later (`PANVK_KBASE_SPLIT=1` for the old layout); `PANVK_HANG_WATCH`, `PANVK_HEAP_STATS`, `PANVK_TILER_MAX_CHUNKS` for tests |

The facts behind them (what kbase and the firmware really do) are in `docs/LESSONS.md`. **Open:** GPU timestamps per submit for profiling (D-0009). The series was not reordered into the numbers of §6.5; it does not need to be.

### 6.7 Group B in detail: features

#### D-0015 to D-0017: BC textures (done 2026-12-19 to 23, patches 0042 to 0053, 0071, 0081 to 0104, 0106)
The Mali-G1 decodes no BC format (`TEXTURE_FEATURES_0`), so the driver does.
- **D-0015:** `src/vulkan/runtime/bcn/` and `vk_texcompress_bcn.{c,h}`: compute decoders for BC1 to BC7, bit-exact by the Khronos Data Format spec, all our own code. BC1 to BC5 run at the speed of fetching and storing.
- **D-0016:** a BC image has a hidden plane with the decoded texels, which its views sample. Every copy into the image decodes inside the same command. The blocks are kept only when the image has TRANSFER_SRC (`panvk_bcn.h`, `csf/panvk_vX_cmd_bcn*`).
- **D-0017**, all measured in [BCN-2X.md](BCN-2X.md):
  - **Exact, the default:** 5x of the blocks (BC1 without alpha and BC6H 7x), one less without TRANSFER_SRC.
  - **`panvk_bcn_pack`** (off; same pixels): the exact decode in AFBC packed to its real size.
  - **`panvk_bcn_lowmem`** (off; colours change a little): at most 2x of the blocks for every format but signed BC6H, in ASTC, ASTC HDR, EAC or AFRC.
- **Open, for the owner:** the list under "State" in BCN-2X.md. The default changes only on the owner's word.
- **Not tested:** a commercial DirectX game, hours of play, other GPUs.

#### D-0018: geometry shaders and transform feedback on by default (done 2026-12-20, patches 0055 to 0066; fixes 0070, 0072 to 0077)
- Upstream had geometry shaders behind an option and no `VK_EXT_transform_feedback`. Ours runs both, and primitives generated queries, on the geometry path of `src/poly`: `launch_gs()` in `csf/panvk_vX_cmd_draw.c` dispatches count, prefix sum and the geometry shader as compute, then draws indirect. A vertex shader with transform feedback gets a passthrough geometry shader.
- Zink gives programs OpenGL 3.3 and OpenGL ES 3.1 with it. KWin is kept on ES 2.0 by a drirc entry (patch 0066): on ES 3.1 it composites about 44 % slower, cause unknown (Phase 7).
- `tools/gs-test/run.sh check|raster|bench`: 3,040 draws and 2,376 images against a CPU reference; the CTS draws are too small to find this path's errors.
- **Limits:** a draw that needs more than 128 MiB between its kernels is not drawn if it is indirect or has restart indices.

#### D-0019 to D-0021: polygon modes, cull distance, 16 viewports (done, patches 0067, 0078 to 0080)
- **D-0019 `fillModeNonSolid`:** a triangle draw in LINE or POINT mode goes through a polygon-mode geometry shader of ours, which culls first.
- **D-0020 `shaderCullDistance`:** the fragment shader starts with a test of the clip and cull distances; the counts come from a sysval, so fragment shaders compiled before their vertex shader work too.
- **D-0021 `multiViewport`:** 16 viewports. A draw that writes `gl_ViewportIndex` is rasterized once per viewport, so the cost grows with the viewports.
- **Tested 2026-12-22:** the 256 CTS cases of these features, twice with one shader cache: 189 pass, 0 fail, 67 not supported (most need tessellation). `tools/gs-test/run.sh raster`: 2,376 images, 0 wrong.

#### D-0022: tessellation through `src/poly`
- **State 2026-12-23: not started.** `tessellationShader = false` in `panvk_vX_physical_device.c`. `src/poly` has what is needed: `nir/poly_nir_lower_tess.c`, `cl/tessellation.cl`, `cl/tessellator.h`.
- **Model:** Honeykrisp, to study, not to copy (the owner's rule; `src/poly` itself is Mesa's shared library and may be used). Read `src/asahi/vulkan/hk_cmd_draw.c` (`hk_upload_tess_params()`, `hk_launch_tess()`: VS and TCS as compute, count, prefix sum, tessellate, indexed indirect draw), `hk_shader.c`.
- **The draw becomes compute work followed by a draw:**
  1. Run VS and TCS as compute (poly lowers the VS to "VS as compute" with outputs in memory; the TCS runs per patch).
  2. The poly tessellator (CL, run as compute) generates the domain points and an index buffer.
  3. The TES runs as the hardware vertex shader over the generated vertices, indexed draw.
  4. A GS, if present, goes through the existing poly GS path.
- **PanVK already runs poly's GS path**, so the compute pre-pass exists: precompiled kernels in `libpan` (`src/panfrost/libpan/geometry.cl`), poly sysvals, the poly heap per queue, indirect draws. Tessellation adds the TCS and tessellator stages to it.
- **Traps, paid for once already** (LESSONS, "Geometry path"): `src/poly`'s scans assume 32 lanes per subgroup, Mali has 16; `panlib_1d(n)` counts workgroups; everything that selects a shader variant belongs in `panvk_hash_state()`; large memory comes from the poly heap, not from the command buffer.
- **Expose:** `tessellationShader = true`, `maxTessellationGenerationLevel = 64`, `maxTessellationPatchSize = 32`, and the other limits as Honeykrisp does. Also `shaderTessellationAndGeometryPointSize` if point size works through it.
- **Done when:**
  - `dEQP-VK.tessellation.*` passes (sample 1/2).
  - DXVK reports feature level 11_0 (`tools/dxcube`), vkd3d-proton 11_0 or higher without the override.
  - A test of our own draws patches in all modes and spacings, with and without a geometry shader and transform feedback, against a CPU reference (as `tools/gs-test` does).
  - A DX11 game that uses tessellation renders (DXVK): Phase 8.

#### D-0023: `depthBounds`
- **State 2026-12-23: not started** (`depthBounds = false`).
- **Emulation:** in the fragment shader, read the stored depth of the current pixel and discard when it is outside `[minDepthBounds, maxDepthBounds]`.
  - The stored depth is the **attachment** value, not the fragment's own value.
  - Read it through tile-buffer reads (PanVK supports framebuffer fetch of depth via `nir_load_output` on depth / `VK_EXT_rasterization_order_attachment_access` paths).
  - Exactness is per spec: the test uses the value already in the attachment.
  - Costs: only pipelines with `depthBoundsTestEnable` pay.
- **Optional:** DXVK and vkd3d use it only when the game asks. Do it after the others.
- **Done when:** `dEQP-VK.pipeline.*.depth.*depth_bounds*` (or the current group) passes.

#### D-0024: `vertexPipelineStoresAndAtomics` on v10+
- **State 2026-12-23: off by default.** `vertexPipelineStoresAndAtomics` is true on v13+ (so on our v14) with the drirc option `pan_enable_vertex_pipeline_stores_atomics`, which only ANGLE gets today. The comment in `panvk_vX_physical_device.c`: v13+ hardware no longer reads invalid indices speculatively.
- v10 to v12 are excluded for that speculation. Vertex shaders can also run more than once per vertex under IDVS, so stores and atomics can happen twice: check what v14 does before relying on the option.
- **Fix:** for pipelines whose VS writes memory, turn off IDVS position/varying splitting (`Secondary Shader` off; run the VS once as a combined shader).
- Then turn it on by default on v13+, and on v10+ only if the fix above is proven there.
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

#### D-0027: incremental rendering on kbase
A render pass whose geometry does not fit in the tiler heap must be drawn in several parts: the firmware raises an out-of-memory event, PanVK's handler draws what is there so far, stores the tile buffer, and goes on.
- **D-0027a, feasibility: done 2026-12-19 (patches 0038 to 0041).** It works on kbase when all three queues are one kernel group (uAPI 1.35 and later: queue n at `n * 0x10` in the shared pages, `csi_handlers` = tiler OOM; the handler runs on the fragment stream). glmark2 terrain at 2 and 3 heap chunks: 15 of 15 runs each, peak = cap, so the heap did overflow. One chunk cannot make progress (a livelock in one pass); the test knob refuses it. LESSONS, "Heavy frames lost the device", has the evidence.
- **D-0027b, finish it: open. Before Phase 8.** What is known is that nothing crashed. What is **not** known is whether the pictures are right.
  1. **A test program of our own** (`tools/ir-test`, in the style of `tools/gs-test`): one render pass with far more geometry than the heap holds, drawn with the normal heap and with `PANVK_TILER_MAX_CHUNKS=2` and `3`, every pixel compared with each other and with a CPU reference. Count the handler runs (`tiler_oom_ctx.counter`) so that a run that never overflowed does not count as a pass.
  2. **Cases:** each colour format class and 1 to 8 render targets, depth and stencil load, clear and store, 4x and 8x MSAA with resolve, layers and multiview, `LOAD_OP_LOAD`, `STORE_OP_DONT_CARE` attachments (they must survive between the parts), AFBC, AFRC and linear targets, blending order across the parts, occlusion queries (summed over the parts, not counted twice), fragment shader stores and atomics (once per fragment), discard and depth written by the shader, input attachments and framebuffer fetch, geometry shaders and transform feedback, secondary command buffers, suspend and resume of dynamic rendering, several frames in flight.
  3. **The CTS with a small heap:** the 1/16 sample with `PANVK_TILER_MAX_CHUNKS=2` must fail nothing that passes with the normal heap. This can lose the device while it is broken: **ask the owner first.**
  4. **The real limit:** more geometry than the normal heap holds (64 chunks of 2 MiB), without the knob. Then the cost: frame time and memory against a larger heap.
  5. **Older kernels** (uAPI below 1.35, and `PANVK_KBASE_SPLIT=1`) keep the split layout, where an overflow is fatal at 512 chunks. Say so in the release notes, or fix it if a cheap way exists.
  - **Done when:** 1 to 4 pass, `dEQP-VK.memory.pipeline_barrier.graphics.*` still passes, no device loss, and SystemUI's memory is unchanged after the runs.

### 6.8 Group C in detail: the window system

#### D-0030: X11 without DRI3
- **Problem:** Xwayland without glamor offers no DRI3. Mesa's X11 WSI then refuses drivers that are not software drivers (`wsi_common_x11.c`, two `if (!wsi_device->sw)` checks, lines 677 and 752 at the pin).
- **Upstream already has a software present path** for `wsi_device->sw` (CPU image and MIT-SHM or PutImage), and `MESA_VK_WSI_DEBUG=sw` forces it for *all* surfaces. Try that first: it shows what the path does with our driver.
- **The patch makes the choice per connection:** when `!wsi_conn->has_dri3`, use the software image type for that X11 swapchain only: the GPU-rendered image is copied into a host-visible linear buffer (`wsi_configure_cpu_image` with a blit), then sent with MIT-SHM. At the pin `has_mit_shm` is only looked for when DRI3 is there too (`wsi_x11_connection_create()`), and about ten places ask `wsi->sw` for the whole device: they need the connection's or the chain's answer.
- This is the correct behaviour for an X server without DRI3.
- **Done when:**
  - `vkcube --wsi xcb` under KWin's Xwayland renders, and `glxgears` and `glxinfo -B` say zink.
  - `dEQP-VK.wsi.xcb.*` (sample) passes under Xwayland.
  - Wine's X11 driver works with DXVK (Phase 8).

### 6.9 Vulkan 1.4 conformance strategy (Phase 6 runs it)
- **Where it stands, 2026-12-23** (`docs/CTS.md`): every 16th case of all groups, 200,809 cases, 53,150 pass, 0 fail, 147,659 not supported, under 7 minutes in four parts. Left out: `spirv_assembly.*constant_data*`, whose cases run into the GPU watchdog. So E9's number is reached; what is missing is the rest of the list and the cases left out.
- **Runs:**
  1. **The full list:** 3,212,943 cases of `vk-default`. At the sample's speed about 1 h 50 min in four parts on the phone. Resumable, one part per group, temperature and SystemUI's memory watched. It needs the owner's yes and a phone nobody uses.
  2. **Targeted runs** per Group B patch, as listed under each patch.
  3. **Again after every new feature:** a feature that is switched on makes thousands of cases run that were "not supported" before.
- **Triage:** every failure becomes a D-01xx patch or a line in `docs/CTS.md` with a reason, such as "test expects sparse" or "known kbase limitation".
- **Exit criterion (E9):** at least 99.5 % pass of executed tests, 0 crashes and 0 device losses, in the full run.

### 6.10 Debugging playbook (for every driver step)

| Symptom | What to do first |
|---|---|
| `vulkaninfo` finds no device | Run with `PANVK_DEBUG=startup VK_LOADER_DEBUG=driver`. Log the errno of every step of D-0003's `dev_create`. EPERM before the version check means the order is wrong. ENOMEM at `CS_TILER_HEAP_INIT` means the JIT init (step 5) is missing. |
| A wait never returns (hang) | The ring back-end must print, on timeout, for every subqueue: `CS_INSERT`, `CS_EXTRACT`, `CS_ACTIVE`, the sequence-number cell, and the 64 bytes of ring at `CS_EXTRACT` (model: zenithblue `kbase_log_subqueue_state`).<br>• `EXTRACT < INSERT` with `ACTIVE == 0`: the queue never ran. That is a barrier or kick problem; go back to rung 1 of the D-0009 ladder.<br>• `EXTRACT == INSERT` but the sequence number did not move, or the CS is parked on a wait: rerun with `PANVK_DEBUG=trace,sync`. pandecode decodes v14 command streams (`src/panfrost/genxml/decode_csf.c`). Compare the last `SYNC_WAIT`'s address and value with the CQS memory. |
| GPU fault, or a CSG fatal error | Drain the notifications (D-0008) and print the exception type and the fault address. `PANVK_DEBUG=dump` prints every BO mapping. An address inside a freed BO is a lifetime bug; just past a BO's end is a size bug. Exception 0xc0 around the tiler heap is the heap-lifetime pitfall in D-0008. |
| Wrong pixels | Run the same case on lavapipe (`VK_DRIVER_FILES=…/lvp_icd.aarch64.json`). Bisect with `PANVK_DEBUG=noafbc`, `linear`, `no_crc` and `copy_gfx`. For one failing CTS case, use `--deqp-log-images=enable` and open the result and reference images. |
| Passes once, fails on repeat | Coherency. Every CPU-written buffer that the GPU or the firmware reads needs the clean from D-0009 step 2. Test with `PANVK_DEBUG=no_wb_mmap`. |
| Fails only under load | Run the case 50 times in a loop. Check the ring back-pressure math (D-0009) and KCPU pool exhaustion (D-0005). |
| Driver crash | `gdb --args <test>` in the guest (works under proot, like `strace <test>`; attaching to a running process does not). Build with `-Db_sanitize=address` for memory errors. |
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
- Hypotheses to test first, cheapest first: (a) a render pass larger than the tiler heap, which is fatal in the old series and on kernels below uAPI 1.35 (D-0027); (b) the fatal queue fault 0x88 seen with a slow full-screen client (STATUS: "4 of 4 then, not reproduced since"); (c) a missing or wrong wait between jobs (compare the open `vkCmdWaitEvents` bug); (d) something in the termux-x11 present path (`WSI_X11_TERMUX`) that Pave's path does not have.

**State, 2026-12-23:**
- **I-1:** questions posted to the reporter on 2026-12-18 with the owner's OK. Look for an answer before anything else; do not reply without asking the owner.
- **I-2:** done 2026-12-19: 30 minutes of glmark2 under Zink inside Plasma and 30 minutes straight on Pave, no reboot, panic or device loss. Not reproduced on the Xiaomi.
- **I-3, I-4** (narrow it, fix it) wait for the reporter's data. If the kernel still dies after a driver fault, write up the kernel side.

**Done when:** a 30-minute glmark2 Zink run and a 30-minute Plasma session (§9) cause no reboot, no panic and no device loss; the cause is written in `docs/LESSONS.md`; the issue has an answer the owner approved.

---

## 7. Phase 3: Pave changes (done 2026-12-16 to 19)

| Step | Result, and what is left |
|---|---|
| 7.1 `main_device` | Pave names the dma-heap (248:0) as linux-dmabuf's main device. The Termux shim sessions, which assume 226:128, are broken until Phase 9 (owner's decision) |
| 7.2 implicit fences | A commit waits for the GPU work on its buffer (`DMA_BUF_IOCTL_EXPORT_SYNC_FILE`); checks in `tools/fence-check/` |
| 7.3 formats | ARGB, XRGB, ABGR, XBGR 8888 and 2101010, ABGR16161616F, LINEAR. **For Phase 7:** does Arm's Vulkan driver import AFBC through `VK_EXT_image_drm_format_modifier`? It would halve the bandwidth of every window, the largest gain in the display path |
| 7.4 no render node | Nothing in the compositor assumes one |
| 7.5, 7.6 controls and keys | `DisplayControls.kt` and `DisplayKeys.kt`, ports of kvmdroid's. Follow kvmdroid's current source, not this plan, when it changes |
| 7.7 theme, trackpad | One dynamic theme; no pointer acceleration |
| 7.8 CLI in the guest | The static musl build `out/pave-guest`, copied by hand to `/usr/local/bin/pave` until the `pave-guest` RPM (§10) |
| 7.9 Plasma sessions | `pave start plasma` runs the real `startplasma-wayland`; no preloads. Pave finds KWin's window by the pid the CLI sends (`wm session-pid:<pid>`), because Android hides other processes' names. 7.9b, 7.9c: windows were black until Fedora's `mesa` got patch 0037 (`mesa/`): without a render node its EGL ran Zink with no way to present |
| 7.10 `pave doctor` | Ten checks of the guest |

**Open, for the owner:** `plasmashell` is not restarted after a KWin crash. On a real system systemd does it; the guest has none.

---

## 8. Phase 4a: the KWin dma-heap allocator (done 2026-12-17)

### 8.1 The patches (`kwin/`, see its README)
- `0001`: KWin's software render device allocates from `/dev/dma_heap/system` when `/dev/udmabuf` cannot be opened. `0002`: no crash without a udev monitor. `kwin/upstream/` has both on KDE's master; not submitted.

### 8.2 Building Fedora's KWin with the patches
- `scripts/guest/kwin-rebuild.sh` does it; `kwin-6.8.4-2.fc45.pave1` is installed and `kwin*` excluded from updates. When Fedora updates KWin, build again, then lift the exclusion for that update.
- On the phone it takes about an hour with the compile helpers (`scripts/phone/farm.sh`); the owner does not want more of that. A CI job on the arm64 runner, like `mesa-rpm.yml`, is the way for the next one. It does not exist yet.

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
GALLIUM_DRIVER=zink                         # without it only the device platform is Zink, Wayland programs get llvmpipe
TZ=<from Android>
QT_QPA_PLATFORM=wayland                     # Plasma sets this itself; listed for clarity
```
- `KWIN_DISABLE_VULKAN` is not needed: with `VK_DRIVER_FILES` limited to our ICD, KWin finds no CPU device and goes on without Vulkan (checked 2026-12-19).

### 9.4 Xwayland
- **Done 2026-12-19.** KWin needs `/tmp/.X11-unix` (sticky, owned by root or the user) before it makes sockets; the guest has no systemd-tmpfiles at boot, so `pave` creates it at session start (LESSONS, "Xwayland socket directory"). Seen on the phone: sockets `X0`, `X1`; `xdpyinfo` answers; an `xmessage` window shows in Plasma.
- KWin starts Xwayland itself (`--xwayland`). Without GBM it runs **without glamor**, so X11 windows are SHM-backed. That is correct and stable, and X11 apps that do 2D look normal.
- **X11 GL apps:** Mesa's GLX falls back to DRISW. With Zink and kopper, it presents through Vulkan's X11 WSI, which needs D-0030. Check `glxgears` and `glxinfo -B` after D-0030; it must say zink.
- **X11 Vulkan apps** (Wine without the Wayland driver, older games): D-0030.


### 9.5 Done when (Gate G4)
- E2, E5, E6 and E7 pass; KWin's effects run at the display rate; Plasma starts in under 30 s; issue #1 is settled (§6.11).
- **State 2026-12-19: open.** E6 passes, and E2 and E7 apart from Firefox on the GPU. Left:
  - `vkcube` and GL under Xwayland: D-0030.
  - KWin's Overview runs at 12 to 29 fps: Phase 7, P-6.
  - Firefox draws in software: its GPU probe exits inside libpci, because Android's SELinux hides `/proc/bus/pci/devices`. Needs a fix or a report upstream; the owner decides (LESSONS, "KWin's frozen frame-callback clock, and Firefox inside KWin").

---

## 10. Phase 2: packaging and installation

### 10.1 Packages (all built in CI and attached to a GitHub release, with SHA256SUMS)

| Package | Content |
|---|---|
| `pave-mesa-vulkan-panvk-<ver>.aarch64.rpm` | The driver (§6.4) |
| `kwin-6.8.4-2.fc45.pave1.aarch64.rpm` (+ `kwin-wayland`, `kwin-common`, `kwin-libs` subpackages as Fedora splits them) | KWin with the dma-heap allocator |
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

Where it stands, and what is missing:
- The driver RPM is built and tested; no release has it. The APK has no published release either.
- The text menu exists in the guest (`pave` without arguments). In Termux, `pave` opens a Fedora shell; opening the same menu there was offered, not decided.
- **KWin must arrive prebuilt.** Proposed: a small `dnf` repository of ours (driver, KWin, `pave-guest`) with a higher priority than Fedora's, so that a normal `dnf install plasma-desktop` takes our KWin. It replaces the `excludepkgs` line. Each Fedora KWin update then needs a build in CI (arm64 runner). The patched `mesa*` packages (A6) belong in the same repository, for the same reason. Publishing it needs the owner's yes.
- `pave-guest` is not packaged yet (the CLI was copied in by hand).
- The flow logs in as root; everything so far ran as the user `pave`. Test Plasma as root.

### 10.3 Uninstall
- `proot-distro login fedora -- dnf remove pave-mesa-vulkan-panvk pave-guest`, then `dnf distro-sync kwin 'mesa*'` (after removing the `excludepkgs` line) to return to Fedora's KWin and Mesa.
- The guest then has stock Fedora again.

---

## 11. Phase 7: performance

Measure before changing anything. Use the tools: `pave status` (fps and frame times), KWin's `supportInformation`, `perf` (Termux `perf` may not work with SELinux; `simpleperf` through adb does), and Mali counters (`PANVK_DEBUG=perf` if available, or the kbase perf ioctls behind PanVK's `perf_*` ops).

| Item | What to check | Possible real fix |
|---|---|---|
| P-1 proot overhead | Syscalls per frame in KWin and plasmashell. `strace` can start a program inside proot but not attach to one (`PTRACE_???` not supported): start the session's program under it, or try `simpleperf` through adb. | Fewer syscalls on hot paths: the KCPU pool, batching `MEM_SYNC`, one `KICK` per submit. proot's seccomp filter already passes non-path syscalls without a trap (ioctl, read and write cost little). Path syscalls (open, stat) are the slow ones. Keep Qt's QML disk cache warm, run `kbuildsycoca6` once, and avoid indexing. |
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
7. **Proot specifics:** proot's `--sysvipc` emulation is on by default (not with `--minimal`), which Steam and some games use. FEX's FAQ warns about Android's seccomp. Under the ARM64EC route, Wine makes the syscalls natively (aarch64), so the seccomp list matters as it does for any aarch64 program. Log any `SIGSYS` (`dmesg` is not readable; use `strace -f -e trace=none -e signal=SIGSYS <program>`).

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

| Phase | Content | Sections | Gate (all on the phone) | State 2026-12-23 |
|---|---|---|---|---|
| 0 | Prepare the phone and Fedora | §5 | the loop and the CTS work | done |
| 1 | Driver core (Group A) | §6.1–6.6 | **G1:** PanVK 1.4 on kbase in `vulkaninfo`; `api.smoke`, sync groups, `vkcube` on Pave | done |
| 2 | Driver packaging and CI | §6.4, §10 | **G2 (E3):** RPM installs and removes cleanly, CI builds it | done |
| 3 | Pave: compositor, app, CLI | §7 | **G3 (E12)** | done |
| 4 | KWin patch and the Plasma session | §8, §9 | **G4 (E2, E5, E6, E7)** | open: D-0030, Overview fps, Firefox, issue #1 (§9.5) |
| 5 | Driver features (Groups B, C) | §6.7, §6.8 | **G5 (E4, E8):** BC exact; GS, tessellation, non-solid fill, multi-viewport and cull distance exposed and tested; X11 Vulkan works | D-0015 to D-0021 done. **Open: D-0022, D-0023, D-0024, D-0030** |
| – | Incremental rendering | D-0027b | its "Done when" | **open, next** |
| 6 | Conformance | §6.9 | **G6 (E9):** ≥ 99.5 % of the full CTS, no crash or device loss | the 1/16 sample has 0 failures; the full run is open |
| 7 | Performance | §11 | **G7:** the display rate is held in the reference scenario | not started |
| 8 | Games | §12 | **G8 (E10):** one DX11 and one DX12 title; a Steam client runs | our own D3D8 to D3D12 cubes run |
| 9 | Termux native in line; cleanup | §13 | **G9 (E11):** no shim anywhere; the old series is retired | not started |

**Order from 2026-12-23** (owner: "finish the driver", Phase 6 and incremental rendering): D-0027b, D-0022, D-0024, D-0023, D-0030, then Phase 6 with the full CTS, then a release. Then Phases 7, 8 and 9. The prompt for it is [PROMPT-FINISH-DRIVER.md](PROMPT-FINISH-DRIVER.md).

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
| R-11 | Kraid (Rust) has a v14 bug | low (the CTS sample passes with it) | Compare with the C backend (`PAN_USE_KRAID=`), report upstream, carry a fix as D-01xx. |
| R-12 | Upstream Mesa refactors PanVK CSF queue code during the work | medium | Rebase at most monthly (§6.2). Keep D-0006/7 small and mechanical so they rebase easily. Consider sending D-0001/D-0006/D-0007 upstream early, since they are useful to everyone. |
| R-13 | The driver or kbase takes the whole device down (reboot, kernel panic) under sustained Zink load; reported in issue #1 | **reported** | §6.11: collect, reproduce, narrow, fix. Gate G4 waits for it. Never run fault tests without the owner's yes. |

---

## 16. The task list for the implementing model

The next session starts from [PROMPT-FINISH-DRIVER.md](PROMPT-FINISH-DRIVER.md). For any other step, the first message needs: this plan's §0 and the step's section, `docs/STATUS.md`, `docs/LESSONS.md`, `docs/CTS.md`, and the rules R1 to R7. Reference trees are in `~/research/` (`mesa-main`, `kbase-r52`, `zenithblue-panvk`, `kwin`, `plasma-workspace`, `dxvk`, `vkd3d-proton`), kvmdroid's source in `KVMDROID` in `scripts/phone/phone.local`.

### 16.1 Sessions, verification, and when to stop

- **Reading:** §0, §14, `docs/STATUS.md`, `docs/LESSONS.md` and the section of the current step.
- **One hard step at a time:** D-0027b and D-0022 are each large enough for a session of their own.
- **Verification:** a step is done only when its Done-when test has run **on the phone**, and `docs/STATUS.md` holds the command and the result (counts for CTS runs, for example "dEQP-VK.api.smoke.*: 7/7 pass").
- **The stop rule:** after **3 distinct, reasoned fix attempts** at the same failing test, stop.
  - Write into `docs/LESSONS.md` what was tried and the evidence.
  - Mark the step "blocked" in `docs/STATUS.md`.
  - Tell the owner.
  - Never weaken the test, hide the feature to make a test pass, or add an environment-variable workaround.

### 16.2 Which model and effort for which step (an honest estimate)

| Steps | Kind of work | Suggested |
|---|---|---|
| D-0022, D-0027b; issue #1 (§6.11) | GPU command streams, compiler, firmware behaviour | Opus, xhigh |
| D-0023, D-0024; Phase 6 triage; Phases 7 and 8 | Driver work and long investigations | Opus, high |
| D-0030 | Moderate code with clear references | Sonnet, high effort |
| Packaging, 9.x, 10.x, Phase 9 | Integration with exact instructions | Sonnet, medium effort |

### 16.3 The checklist (tick here and in `docs/STATUS.md`)

Phases 0 to 3, 8.x, 9.1 to 9.4, D-0001 to D-0021 and D-0027a are done.

- [ ] D-0027b incremental rendering: right pictures, proven (§6.7)
- [ ] D-0022 tessellation
- [ ] D-0024 stores and atomics in vertex shaders
- [ ] D-0023 depth bounds
- [ ] D-0030 X11 without DRI3
- [ ] Phase 6: the full CTS, the `constant_data` cases, D-01xx fixes, E9
- [ ] D-0025 fp64 (optional)
- [ ] Issue #1: I-1 answer of the reporter, I-3, I-4 (§6.11)
- [ ] 9.5 gate G4
- [ ] Phase 7: P-1 to P-6
- [ ] Phase 8: Wine ARM64EC, FEX modules, DXVK and vkd3d, samples, Steam, E10
- [ ] Phase 9: Termux on the new series, shim deleted, docs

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
