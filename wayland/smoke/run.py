#!/usr/bin/env python3
"""On-device smoke runner for the Termux:Wayland compositor and the PanVK driver.

  python3 wayland/smoke/run.py --list
  python3 wayland/smoke/run.py [--cases vkmark-*,foot] [--out DIR] [--baseline report.json] [--soak] [--experimental] [--push-driver]

Needs the phone connected over adb, unlocked, with the Termux:Wayland app installed. Environment: see adb.py.
Exit code 1 when any hard check fails. Report: <out>/report.json and summary.txt."""
import argparse
import datetime
import fnmatch
import json
import os
import subprocess
import sys
import time
import traceback
from dataclasses import dataclass, field, asdict
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))

import adb as adblib  # noqa: E402
import logs  # noqa: E402
import shots  # noqa: E402

REPO = HERE.parent.parent
DRIVER_SO = REPO.parent / "panvk-kbase-android" / "dist" / "termux-wl" / "libvulkan_panfrost_wl.so"


@dataclass
class Check:
    name: str
    ok: bool
    detail: str = ""
    level: str = "fail"  # "fail": counts against the case; "warn": only reported


@dataclass
class Result:
    name: str
    status: str = "pass"  # pass | fail | skip | error
    seconds: float = 0.0
    metrics: dict = field(default_factory=dict)
    checks: list = field(default_factory=list)
    evidence: list = field(default_factory=list)
    reason: str = ""


class Skip(Exception):
    pass


class Ctx:
    """What a case gets: the device, helpers and a place to record checks, metrics and evidence."""

    def __init__(self, adb, out, name, tools):
        self.adb, self.out, self.name, self.tools = adb, out, name, tools
        self.termux = adblib.Termux(adb)
        self.dir = out / name
        self.dir.mkdir(parents=True, exist_ok=True)
        self.result = Result(name)
        self._shots = 0

    # ---- recording ---------------------------------------------------------------------------
    def check(self, name, ok, detail="", level="fail"):
        self.result.checks.append(Check(name, bool(ok), str(detail), level))
        return bool(ok)

    def metric(self, key, value):
        self.result.metrics[key] = value

    def need_tool(self, tool):
        if self.tools.get(tool) in (None, "no"):
            raise Skip(f"{tool} is not installed in Termux")

    def shot(self, label="shot"):
        """Screenshot, saved as evidence; returns the PIL image."""
        self._shots += 1
        png = self.adb.screencap()
        path = self.dir / f"{self._shots:02d}-{label}.png"
        path.write_bytes(png)
        self.result.evidence.append(str(path.relative_to(self.out)))
        return shots.load(png)

    # ---- device actions ----------------------------------------------------------------------
    def start_compositor(self):
        self.adb.force_stop(adblib.APP)
        self.adb.start(adblib.APP_ACTIVITY)
        time.sleep(3)

    def front(self):
        self.adb.start(adblib.APP_ACTIVITY)

    def termux_run(self, *tokens):
        self.termux.run(*tokens)

    def lines(self, label=None):
        ls = self.adb.smoke_lines()
        return [l for l in ls if l.startswith(label + ":")] if label else ls

    def wait_marker(self, label, text, timeout):
        """Waits for a line `<label>: <text...>` in the smoke log; returns the line or None."""
        end = time.time() + timeout
        while time.time() < end:
            for l in self.lines(label):
                if l.startswith(f"{label}: {text}"):
                    return l
            time.sleep(2)
        return None

    def hang(self, client_names, why):
        """A client did not finish: record where its threads are, free it by closing the compositor's socket, restart the app."""
        self.check("no hang", False, why)
        ev = []
        for n in client_names:
            for pid in self.adb.pidof(n):
                ev.append(f"== {n} pid {pid}\n{self.adb.threads(pid)}")
        if ev:
            p = self.dir / "hang-threads.txt"
            p.write_text("\n".join(ev))
            self.result.evidence.append(str(p.relative_to(self.out)))
        self.adb.force_stop(adblib.APP)
        time.sleep(2)
        self.adb.start(adblib.APP_ACTIVITY)
        time.sleep(2)

    def kill_clients(self, *names):
        """Stops Termux-side clients (typed into Termux: the compositor app cannot signal other uids)."""
        self.termux_run("pkill", *names) if len(names) == 1 else [self.termux_run("pkill", n) for n in names]


def preflight(adb):
    """Fails fast with a clear message. Returns (device info, tool map)."""
    problems = []
    devs = adb.devices()
    if len(devs) != 1:
        raise SystemExit(f"preflight: need exactly one adb device, found {devs or 'none'}")
    awake, unlocked = adb.screen_ready()
    if not awake:
        adb.wake()
        time.sleep(1)
    awake, unlocked = adb.screen_ready()
    if not unlocked:
        problems.append("the phone is locked: unlock it and keep the screen on")
    pk = adb.sh("pm list packages -U")
    uids = {}
    for l in pk.splitlines():
        if l.startswith("package:") and " uid:" in l:
            name, uid = l[len("package:"):].split(" uid:")
            uids[name.strip()] = uid.strip()
    if adblib.APP not in uids:
        problems.append("Termux:Wayland is not installed (run wayland/build.sh, adb install)")
    elif uids.get(adblib.TERMUX) != uids[adblib.APP]:
        problems.append("Termux:Wayland does not share Termux's uid: it is not signed with Termux's key")
    if DRIVER_SO.exists():
        local = subprocess.run(["sha256sum", str(DRIVER_SO)], capture_output=True, text=True).stdout.split()[0]
        remote = adb.sha256(f"{adblib.DEVICE_DIR}/libvulkan_panfrost_wl.so")
        if remote != local:
            problems.append("the driver staged on the phone differs from dist/termux-wl (use --push-driver)")
    adb.sh(f"pm grant {adblib.APP} android.permission.POST_NOTIFICATIONS")  # the foreground service notification must be visible
    # persisted UI settings of earlier manual use change the screen geometry (extra-keys bar) or draw a pointer (trackpad mode): start from the defaults
    # the app's config (shared with the termux-wayland command): remember it, and make sure no desktop session autostarts into the tests
    adb.run("logcat", "-c", check=False)
    adb.sh(f"am broadcast -a {adblib.APP}.CONFIG_GET -p {adblib.APP}")
    time.sleep(1.5)
    got = adb.logcat("-s", "twl-config").strip().splitlines()
    if got:
        SAVED_CONFIG.update(kv.split("=", 1) for kv in got[-1].split(": ", 1)[-1].split() if "=" in kv)
    adb.sh(f"am broadcast -a {adblib.APP}.CONFIG_SET -p {adblib.APP} --es key autostart --es value off")
    adb.sh(f"am broadcast -a {adblib.APP}.CONFIG_SET -p {adblib.APP} --es key wallpaper --es value off")  # pixel checks expect a black background
    adb.sh(f"am broadcast -a {adblib.APP}.EXTRA_KEYS -p {adblib.APP} --ez on false")
    adb.sh(f"am broadcast -a {adblib.APP}.TOUCH_MODE -p {adblib.APP} --es mode direct")
    adb.sh(f"am broadcast -a {adblib.APP}.WM -p {adblib.APP} --es cmd mode:full")
    for script in sorted((HERE / "device").glob("*.sh")):  # every Termux-side script of the suite
        adb.push(str(script), f"{adblib.DEVICE_DIR}/{script.name}", "755")
    xfce = REPO / "scripts" / "twl" / "twl-xfce"  # the XFCE session script is part of the repo, always the current one
    if xfce.exists():
        adb.push(str(xfce), f"{adblib.DEVICE_DIR}/twl-xfce", "755")
    problems += ensure_artifacts(adb)
    adb.logcat_clear()
    adb.start(adblib.APP_ACTIVITY)
    time.sleep(2)
    adb.start(adblib.TERMUX_ACTIVITY)
    time.sleep(1.5)
    tools = {}
    ls = []
    adblib.Termux(adb).run("sh", f"{adblib.DEVICE_DIR}/check.sh")
    end = time.time() + 15
    while time.time() < end:
        ls = adb.smoke_lines()
        if any(l.startswith("tool done") for l in ls):
            break
        time.sleep(1)
    for l in ls:
        if l.startswith("tool ") and l != "tool done":
            n, _, v = l[5:].partition(": ")
            tools[n] = v
    for need in ("vkmark",):
        if tools.get(need) in (None, "no"):
            problems.append(f"{need} is not installed in Termux (pkg install {need})")
    info = {
        "model": adb.getprop("ro.product.model"),
        "android": adb.getprop("ro.build.version.release"),
        "app_version": adb.sh(f"dumpsys package {adblib.APP} | grep -m1 versionName").split("=")[-1],
        "battery": adb.sh("dumpsys battery | grep -E 'level|temperature' | tr -s ' ' | tr '\\n' ' '"),
        "driver_sha256": adb.sha256(f"{adblib.DEVICE_DIR}/libvulkan_panfrost_wl.so"),
        "git": subprocess.run(["git", "-C", str(REPO), "rev-parse", "--short", "HEAD"], capture_output=True, text=True).stdout.strip(),
        "tools": tools,
    }
    if problems:
        raise SystemExit("preflight failed:\n  - " + "\n  - ".join(problems))
    return info, tools


def ensure_artifacts(adb):
    """uihold / uimouse (input injectors, built from device/*.c with the NDK) and the example clients (from wayland/build.sh) must be on the phone."""
    problems = []
    for tool in ("uihold", "uimouse", "uimt"):  # input injectors through /dev/uinput, built with the NDK
        if adb.sh(f"ls {adblib.DEVICE_DIR}/{tool} 2>/dev/null"):
            continue
        ndk = os.environ.get("ANDROID_NDK_ROOT", "/opt/android-sdk/ndk/android-ndk-r30")
        cc = Path(ndk) / "toolchains/llvm/prebuilt/linux-x86_64/bin/aarch64-linux-android29-clang"
        out = HERE / "device" / tool
        if cc.exists():
            subprocess.run([str(cc), "-O2", "-Wno-deprecated-declarations", "-o", str(out), str(HERE / "device" / f"{tool}.c")], check=True)
            adb.push(str(out), f"{adblib.DEVICE_DIR}/{tool}", "755")
        else:
            problems.append(f"{tool} is missing on the phone and no NDK was found to build it (set ANDROID_NDK_ROOT)")
    for name in ("libgbm.so.1", "libtwl-drm.so", "shimtest"):  # the render-node shim (scripts/build-shim.sh bionic), always refreshed: it is small
        local = REPO / "wayland" / "out" / "shim" / "bionic" / name
        if local.exists():
            adb.push(str(local), f"{adblib.DEVICE_DIR}/{name}", "755")
    for tool in ("clip_client", "lock_client", "panel_client", "phone_client", "vinput_client", "capture_client", "input_client"):
        if adb.sh(f"ls {adblib.DEVICE_DIR}/{tool} 2>/dev/null") and tool not in ("vinput_client", "capture_client", "input_client", "clip_client"):
            continue
        local = REPO / "wayland" / "out" / tool
        if local.exists():
            adb.push(str(local), f"{adblib.DEVICE_DIR}/{tool}", "755")
        else:
            problems.append(f"{tool} is missing on the phone (run wayland/build.sh)")
    return problems


def run_case(adb, out, name, fn, tools, soft_seconds):
    ctx = Ctx(adb, out, name, tools)
    r = ctx.result
    t0 = time.time()
    adb.logcat_clear()
    try:
        fn(ctx)
    except Skip as s:
        r.status, r.reason = "skip", str(s)
    except Exception as e:  # noqa: BLE001 - a case crashing is a result, not a runner crash
        r.status, r.reason = "error", "".join(traceback.format_exception_only(type(e), e)).strip()
        (ctx.dir / "traceback.txt").write_text(traceback.format_exc())
    finally:
        # leave the phone as found: portrait, clients gone
        adb.setting("user_rotation", "0")
        text = adb.logcat()
        (ctx.dir / "logcat.txt").write_text(text)
        r.evidence.append(f"{name}/logcat.txt")
    if r.status == "skip":
        r.seconds = time.time() - t0
        return r
    for f in logs.check(text):
        ctx.check("clean logs", f.level != "fail", f.text, f.level)
    rows = logs.steady(logs.parse_stats(text))
    if rows:
        r.metrics.setdefault("stats_frames_per_s", sorted(x["frames"] for x in rows)[len(rows) // 2])
    if r.status != "error":
        r.status = "pass" if all(c.ok or c.level == "warn" for c in r.checks) else "fail"
    r.seconds = round(time.time() - t0, 1)
    return r


def summary(report):
    lines = [f"device: {report['device'].get('model')} android {report['device'].get('android')}  git {report['device'].get('git')}",
             f"driver sha256 {report['device'].get('driver_sha256', '')[:16]}", ""]
    for r in report["results"]:
        m = r["metrics"]
        extra = " ".join(f"{k}={v}" for k, v in m.items())
        lines.append(f"{r['status'].upper():5} {r['name']:34} {r['seconds']:6.1f}s  {extra}")
        for c in r["checks"]:
            if not c["ok"]:
                lines.append(f"        {'WARN' if c['level'] == 'warn' else 'FAIL'}: {c['name']}: {c['detail']}")
        if r["reason"]:
            lines.append(f"        {r['reason']}")
    counts = {s: sum(1 for r in report["results"] if r["status"] == s) for s in ("pass", "fail", "error", "skip")}
    lines += ["", "  ".join(f"{k} {v}" for k, v in counts.items())]
    return "\n".join(lines)


def trend(report, baseline):
    """Per-case fps against an earlier report (informational)."""
    old = {r["name"]: r["metrics"].get("fps") for r in baseline["results"]}
    out = []
    for r in report["results"]:
        a, b = r["metrics"].get("fps"), old.get(r["name"])
        if a and b:
            out.append(f"  {r['name']:34} {b} -> {a} ({a / b * 100:.0f} %)")
    return "\nfps trend vs baseline:\n" + "\n".join(out) if out else ""


SAVED_CONFIG = {}


def main():
    import cases

    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--list", action="store_true", help="list the cases and exit")
    ap.add_argument("--cases", default="*", help="comma separated names or globs (default: all)")
    ap.add_argument("--out", default=None, help="output folder (default: wayland/smoke-out/<timestamp>)")
    ap.add_argument("--baseline", default=None, help="an earlier report.json to compare fps with")
    ap.add_argument("--soak", action="store_true", help="include the long soak case")
    ap.add_argument("--experimental", action="store_true", help="include cases for features that are not stable yet (they may hang the GPU)")
    ap.add_argument("--push-driver", action="store_true", help="push dist/termux-wl/libvulkan_panfrost_wl.so to the phone first")
    args = ap.parse_args()

    table = cases.CASES
    if args.list:
        for name, c in table.items():
            print(f"{name:34} {c['tags']:14} {c['doc']}")
        return 0
    patterns = args.cases.split(",")
    names = [n for n in table if any(fnmatch.fnmatch(n, p) for p in patterns) and (args.soak or "soak" not in table[n]["tags"]) and (args.experimental or "experimental" not in table[n]["tags"])]
    if not names:
        print("no case matches", args.cases, file=sys.stderr)
        return 2

    adb = adblib.Adb()
    if args.push_driver:
        adb.push(str(DRIVER_SO), f"{adblib.DEVICE_DIR}/libvulkan_panfrost_wl.so", "755")
    out = Path(args.out) if args.out else REPO / "wayland" / "smoke-out" / datetime.datetime.now().strftime("%Y%m%d-%H%M%S")
    out.mkdir(parents=True, exist_ok=True)

    rot = (adb.setting("accelerometer_rotation"), adb.setting("user_rotation"))
    report = {"started": datetime.datetime.now().isoformat(timespec="seconds"), "device": {}, "results": []}
    try:
        info, tools = preflight(adb)
        report["device"] = info
        adb.setting("accelerometer_rotation", "0")
        for n in names:
            print(f"-- {n} ...", flush=True)
            r = run_case(adb, out, n, table[n]["fn"], tools, 0)
            print(f"   {r.status} ({r.seconds}s) {r.reason or ''}", flush=True)
            report["results"].append(asdict(r))
    finally:
        # restore the phone: rotation settings, leave the compositor app running
        adb.setting("user_rotation", rot[1])
        adb.setting("accelerometer_rotation", rot[0])
        for k, v in SAVED_CONFIG.items():  # the user's own config comes back
            adb.sh(f"am broadcast -a {adblib.APP}.CONFIG_SET -p {adblib.APP} --es key {k} --es value {v}")
        (out / "report.json").write_text(json.dumps(report, indent=2))
        text = summary(report)
        if args.baseline and Path(args.baseline).exists():
            text += trend(report, json.loads(Path(args.baseline).read_text()))
        (out / "summary.txt").write_text(text + "\n")
        print("\n" + text + f"\n\nreport: {out}")
    bad = [r for r in report["results"] if r["status"] in ("fail", "error")]
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
