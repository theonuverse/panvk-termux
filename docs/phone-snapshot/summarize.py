#!/usr/bin/env python3
"""Turns a raw snapshot directory (from collect.sh) into a markdown report.

    python3 docs/phone-snapshot/summarize.py docs/phone-snapshot/raw/<label> > docs/phone-snapshot/<NAME>.md
"""
import json
import re
import statistics
import sys
from pathlib import Path

R = Path(sys.argv[1])


def read(name):
    p = R / name
    return p.read_text(errors="replace") if p.exists() else ""


props = dict(re.findall(r"^\[([^\]]+)\]: \[(.*?)\]$", read("getprop.txt"), re.M))
P = lambda k, d="—": props.get(k, d) or d
out = []
w = out.append


def kv(rows):
    w("| | |\n|---|---|")
    for k, v in rows:
        w(f"| {k} | {v} |")
    w("")


def details(summary, items, code=False):
    w(f"<details><summary>{summary}</summary>\n")
    if code:
        w("```")
        w("\n".join(items))
        w("```")
    else:
        w("\n".join(f"- `{i}`" for i in items))
    w("\n</details>\n")


def vk_version(v):
    v = int(v)
    return f"{v >> 22}.{(v >> 12) & 0x3FF}.{v & 0xFFF}"


def deqp_level(v):
    v = int(v)
    return f"{v >> 16}-{(v >> 8) & 0xFF:02d}-{v & 0xFF:02d}"


def gles_version(v):
    v = int(v)
    return f"{v >> 16}.{v & 0xFFFF}"


uptime_s = float(re.search(r"uptime: ([\d.]+)", read("system.txt")).group(1))
taken = read("taken_at.txt").strip()

w(f"# {P('ro.product.marketname')}: {P('ro.mi.os.version.name')} / Android {P('ro.build.version.release')} snapshot\n")
w(f"Taken {taken} with `docs/phone-snapshot/collect.sh` (adb, no root); raw files in `{R}`. "
  f"Phone uptime at the time: {uptime_s / 3600:.1f} h.\n")

# ---------------------------------------------------------------- build
w("## Build\n")
kv([
    ("Device", f"{P('ro.product.marketname')}, model `{P('ro.product.model')}`, `{P('ro.product.mod_device')}`"),
    ("SoC", f"{P('ro.soc.manufacturer')} {P('ro.soc.model')} (`{P('ro.board.platform')}`)"),
    ("HyperOS", f"{P('ro.mi.os.version.name')} `{P('ro.mi.os.version.incremental')}` (beta: {P('ro.mi.os.version.beta')})"),
    ("Android", f"{P('ro.build.version.release')} (SDK {P('ro.build.version.sdk_full', P('ro.build.version.sdk'))}), build `{P('ro.build.display.id')}`"),
    ("Fingerprint", f"`{P('ro.build.fingerprint')}`"),
    ("Build date (system / vendor)", f"{P('ro.build.date')} / {P('ro.vendor.build.date')}"),
    ("Security patch (system / vendor)", f"{P('ro.build.version.security_patch')} / {P('ro.vendor.build.security_patch')}"),
    ("First API level / vendor API", f"{P('ro.product.first_api_level')} / {P('ro.vendor.api_level')}"),
    ("Baseband", f"`{P('gsm.version.baseband')}`"),
])

# ---------------------------------------------------------------- kernel
w("## Kernel\n")
uname = read("uname.txt").strip().splitlines()
procver = next((l for l in uname if l.startswith("Linux version")), "")
cc = re.search(r"\((Android \([^)]*\)[^)]*\)?[^,]*)", procver)
sysinfo = dict(re.findall(r"^(\w+): (.*)$", read("system.txt"), re.M))
kv([
    ("Release", f"`{uname[0].split()[2]}`"),
    ("Built", re.sub(r".*PREEMPT ", "", procver)),
    ("Compiler", f"`{cc.group(1).strip() if cc else '?'}`"),
    ("Page size", sysinfo.get("page_size")),
    ("SELinux", sysinfo.get("selinux")),
])

# ---------------------------------------------------------------- CPU
w("## CPU\n")
cpuinfo = read("cpuinfo.txt")
parts = sorted(set(re.findall(r"CPU part\s*:\s*(0x[0-9a-f]+)", cpuinfo)))
feats = re.search(r"Features\s*:\s*(.*)", cpuinfo)
w("| Cluster | CPUs | Min MHz | Max MHz |\n|---|---|---|---|")
for line in read("cpufreq.txt").splitlines():
    m = re.match(r"(policy\d+) cpus=([\d ]+) min=(\d+) max=(\d+)", line)
    if m:
        w(f"| {m[1]} | {m[2]} | {int(m[3]) // 1000} | {int(m[4]) // 1000} |")
w("")
w(f"CPU part ids: {', '.join(parts)}. ")
if feats:
    details(f"CPU feature flags ({len(feats.group(1).split())})", [feats.group(1)], code=True)

# ---------------------------------------------------------------- memory
w("## Memory\n")
samples = []
for block in read("meminfo_samples.txt").split("## sample")[1:]:
    d = {k: int(v) for k, v in re.findall(r"^(\w+(?:\(\w+\))?):\s+(\d+) kB", block, re.M)}
    samples.append(d)
if samples:
    gib = lambda kb: f"{kb / 1048576:.2f} GiB"
    total = samples[0]["MemTotal"]
    used = [s["MemTotal"] - s["MemAvailable"] for s in samples]
    avail = [s["MemAvailable"] for s in samples]
    swap_used = [s["SwapTotal"] - s["SwapFree"] for s in samples]
    w(f"{len(samples)} samples of `/proc/meminfo`, phone not in active use, adb attached.\n")
    kv([
        ("MemTotal", gib(total)),
        ("Used (MemTotal − MemAvailable), average", f"**{gib(statistics.mean(used))}** ({100 * statistics.mean(used) / total:.0f} %), min {gib(min(used))}, max {gib(max(used))}"),
        ("MemAvailable, average", gib(statistics.mean(avail))),
        ("MemFree, average", gib(statistics.mean(s["MemFree"] for s in samples))),
        ("Cached, average", gib(statistics.mean(s["Cached"] for s in samples))),
        ("Swap (zram) total / used, average", f"{gib(samples[0]['SwapTotal'])} / {gib(statistics.mean(swap_used))}"),
    ])
dm = read("dumpsys_meminfo.txt")
lines = [l.strip() for l in dm.splitlines() if re.match(r"\s*(Total RAM|Free RAM|Used RAM|Lost RAM|ZRAM|Tuning):", l)]
if lines:
    w("`dumpsys meminfo` summary:\n")
    w("```\n" + "\n".join(lines) + "\n```\n")

# ---------------------------------------------------------------- Vulkan
w("## Vulkan\n")
vk = json.loads(read("vkjson.json") or "{}")
feat_txt = read("features.txt")
fv = dict(re.findall(r"feature:([\w.]+)=(\d+)", feat_txt))
if vk.get("devices"):
    dv = vk["devices"][0]
    pr = dv["properties"]
    drv = dv.get("VK_KHR_driver_properties", {}).get("driverPropertiesKHR", {})
    conf = drv.get("conformanceVersion", {})
    kv([
        ("Device", f"{pr.get('deviceName')} (vendor 0x{int(pr.get('vendorID', 0)):x}, device 0x{int(pr.get('deviceID', 0)):x})"),
        ("Device apiVersion", f"**{vk_version(pr['apiVersion'])}**"),
        ("Loader / instance apiVersion", vk_version(vk.get("apiVersion", 0))),
        ("driverVersion", f"{int(pr['driverVersion'])} → r{int(pr['driverVersion']) >> 22}p{(int(pr['driverVersion']) >> 12) & 0x3FF}"),
        ("driverName / driverInfo", f"{drv.get('driverName')} / `{drv.get('driverInfo')}`"),
        ("Conformance version", ".".join(str(int(conf.get(k, 0))) for k in ("major", "minor", "subminor", "patch"))),
        ("`android.hardware.vulkan.version`", vk_version(fv.get("android.hardware.vulkan.version", 0))),
        ("`android.hardware.vulkan.level`", fv.get("android.hardware.vulkan.level", "—")),
        ("`android.software.vulkan.deqp.level`", deqp_level(fv.get("android.software.vulkan.deqp.level", 0))),
        ("Device extensions / instance extensions / layers", f"{len(dv['extensions'])} / {len(vk.get('extensions', []))} / {len(vk.get('layers', []))}"),
        ("Profiles (`cmd gpu vkprofiles`)", ", ".join(f"{k}: {v}" for k, v in json.loads(read('vkprofiles.txt') or '{}').items())),
    ])
    lim = pr.get("limits", {})
    w("Selected limits: " + ", ".join(f"`{k}` {int(lim[k]) if isinstance(lim[k], float) and lim[k].is_integer() else lim[k]}" for k in
          ("maxImageDimension2D", "maxComputeSharedMemorySize", "maxBoundDescriptorSets", "maxPerStageDescriptorSamplers",
           "maxPushConstantsSize", "maxMemoryAllocationCount") if k in lim) + "\n")
    heaps = dv.get("memory", {}).get("memoryHeaps", [])
    types = dv.get("memory", {}).get("memoryTypes", [])
    w(f"Memory: {len(heaps)} heap(s) ({', '.join(f'{int(str(h['size']), 0) / 2**30:.2f} GiB flags {int(h['flags'])}' for h in heaps)}), "
      f"{len(types)} memory types (propertyFlags {', '.join(str(int(t['propertyFlags'])) for t in types)}).\n")
    details(f"Device extensions ({len(dv['extensions'])})",
            [f"{e['extensionName']} v{int(e['specVersion'])}" for e in sorted(dv["extensions"], key=lambda e: e["extensionName"])])
    details(f"Instance extensions ({len(vk.get('extensions', []))})",
            [f"{e['extensionName']} v{int(e['specVersion'])}" for e in sorted(vk.get("extensions", []), key=lambda e: e["extensionName"])])
    if vk.get("layers"):
        details("Layers", [l.get("properties", l).get("layerName", str(l)) for l in vk["layers"]])
    c = {k: v for k, v in dv.get("features", {}).items() if not v}
    details(f"Core features reported false ({len(c)})", sorted(c))

# ---------------------------------------------------------------- GLES
w("## OpenGL ES / EGL\n")
sf = read("surfaceflinger_gles.txt").splitlines()
egl_impl = next((l for l in sf if l.startswith("EGL implementation")), "")
egl_ext = sf[sf.index(egl_impl) + 1].split() if egl_impl in sf else []
gles_line = next((l for l in sf if l.startswith("GLES:")), "")
gles_ext = sf[sf.index(gles_line) + 1].split() if gles_line in sf else []
pkgs = read("packages_versions.txt")


def pkg(name):
    m = re.search(rf"== {re.escape(name)}\n((?:    .*\n?)*)", pkgs)
    if not m:
        return None
    names = re.findall(r"versionName=(\S.*)", m.group(1))
    codes = re.findall(r"versionCode=(\d+)", m.group(1))
    upd = re.findall(r"lastUpdateTime=(.*)", m.group(1))
    if not codes:
        return "not installed"
    s = f"{names[0] if names else '?'} (versionCode {codes[0]}"
    s += f", updated {upd[0]}" if upd else ""
    s += f"; factory versionCode {codes[1]}" if len(codes) > 1 else ""
    return s + ")"


kv([
    ("GLES (SurfaceFlinger's context)", f"`{gles_line[6:].strip()}`"),
    ("`ro.opengles.version`", gles_version(P("ro.opengles.version", 0))),
    ("`android.software.opengles.deqp.level`", deqp_level(fv.get("android.software.opengles.deqp.level", 0))),
    ("AEP", "yes" if "android.hardware.opengles.aep" in feat_txt else "no"),
    ("EGL", f"`{egl_impl.split(':', 1)[-1].strip()}`"),
    ("`ro.hardware.egl` / `ro.hardware.vulkan`", f"{P('ro.hardware.egl')} / {P('ro.hardware.vulkan')}"),
    ("GLES extensions / EGL extensions", f"{len(gles_ext)} / {len(egl_ext)}"),
    ("ANGLE package", pkg("com.android.angle") or "—"),
])
details(f"GLES extensions ({len(gles_ext)})", sorted(gles_ext))
details(f"EGL extensions ({len(egl_ext)})", sorted(egl_ext))
details("Vendor GPU libraries", read("gpu_libs.txt").strip().splitlines(), code=True)

# ---------------------------------------------------------------- AVB
w("## Verified boot / security\n")
avb = dict(re.findall(r"^\[([^\]]+)\]: \[(.*?)\]$", read("avb.txt"), re.M))
kv([(f"`{k}`", v) for k, v in avb.items() if not k.endswith("vbmeta.device")])

# ---------------------------------------------------------------- Play & mainline
w("## Google Play and Mainline\n")
kv([
    ("Play services (`com.google.android.gms`)", pkg("com.google.android.gms")),
    ("Play Store (`com.android.vending`)", pkg("com.android.vending")),
    ("Play system update (`modulemetadata`)", pkg("com.google.android.modulemetadata")),
    ("WebView", pkg("com.google.android.webview")),
])
apex = []
for m in re.finditer(r'moduleName="([^"]+)"[^>]*?versionCode="(\d+)"[^>]*?isFactory="(\w+)"[^>]*?isActive="true"', read("apex_info.txt")):
    apex.append(f"{m[1]} {m[2]}{'' if m[3] == 'true' else ' (updated)'}")
details(f"Active APEX modules ({len(apex)})", apex)

# ---------------------------------------------------------------- toybox, shell, ART, SSL
w("## Userland: toybox, shell, Java VM, SSL\n")
tb = read("toybox.txt").split()
apexv = dict(re.findall(r'moduleName="([^"]+)"[^>]*?versionCode="(\d+)"[^>]*?isActive="true"', read("apex_info.txt")))
ssl = read("ssl.txt")
sha = dict((b, a) for a, b in re.findall(r"^([0-9a-f]{64})\s+(\S+)", ssl, re.M))
kv([
    ("toybox", f"{sysinfo.get('toybox', '').replace('toybox ', '')} ({len(tb)} applets)"),
    ("Shell", sysinfo.get("mksh", "—")),
    ("Java VM", f"{sysinfo.get('art')}, ART module {apexv.get('com.android.art', '?')}"),
    ("dalvik heap (start / growth limit / size)", f"{P('dalvik.vm.heapstartsize')} / {P('dalvik.vm.heapgrowthlimit')} / {P('dalvik.vm.heapsize')}"),
    ("dex2oat ISA variant", f"{P('dalvik.vm.isa.arm64.variant')} (features {P('dalvik.vm.isa.arm64.features')})"),
    ("SSL", f"BoringSSL (no version string; Android builds it from AOSP `external/boringssl`). Conscrypt module {apexv.get('com.android.conscrypt', '?')}"),
    ("`/system/lib64/libssl.so` sha256", f"`{sha.get('/system/lib64/libssl.so', '?')[:16]}…`"),
    ("`/system/lib64/libcrypto.so` sha256", f"`{sha.get('/system/lib64/libcrypto.so', '?')[:16]}…`"),
])
details("toybox applets", [" ".join(tb)], code=True)

# ---------------------------------------------------------------- termux
w("## Termux-relevant settings\n")
w("```\n" + read("termux_relevant.txt").strip() + "\n```\n")
w("(`null` = not set, Android's default applies.)\n")

print("\n".join(out))
