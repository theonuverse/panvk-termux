"""The case table. Every case: launch, wait, verify (frames, input, logs), leave the phone as found.
Hard checks: no hang, clean exit, rendered frames, no crash/error in the logs. fps only has loose floors (thermal noise +-10 %)."""
import re
import statistics
import subprocess
import time

from PIL import ImageChops

import adb as adblib
import logs
import shots

CASES = {}
DEV = adblib.DEVICE_DIR


def case(name, tags="", doc=""):
    def deco(fn):
        CASES[name] = {"fn": fn, "tags": tags, "doc": doc or (fn.__doc__ or "").strip().splitlines()[0]}
        return fn
    return deco


FPS = re.compile(r"FPS: (\d+)")


def run_vkmark(ctx, label, mode, images, duration, take_shots=True):
    """One vkmark cube run against the Wayland driver. Returns {fps, ok, exit_line, bad_lines} (None fps on a hang)."""
    ctx.start_compositor()
    env = [] if images is None else [f"PANVK_KBASE_WL_NONFIFO_IMAGES={images}"]
    ctx.termux_run(*env, "sh", f"{DEV}/run_vk.sh", label, "-b", f"cube:duration={duration}", "--winsys", "wayland", "-p", mode)
    time.sleep(2)
    ctx.front()
    time.sleep(5)
    imgs = []
    if take_shots:
        for i in range(3):
            imgs.append(ctx.shot(f"{label}-{i}"))
            time.sleep(2)
    done = ctx.wait_marker(label, "exit", duration + 25)
    if done is None:
        ctx.hang(["vkmark"], f"{label}: vkmark did not finish within {duration + 25} s")
        return {"fps": None, "ok": False, "imgs": imgs}
    lines = ctx.lines(label)
    fps = None
    for l in lines:
        m = FPS.search(l)
        if m:
            fps = int(m[1])
    bad = [l for l in lines if re.search(r"rror|Unsupported|listener function|Failed", l)]
    return {"fps": fps, "ok": done.startswith(f"{label}: exit 0"), "exit": done, "bad": bad, "imgs": imgs}


def check_frames(ctx, imgs, label):
    """The window is rendered, centred, animated and free of stray pixels (cache streaks / torn frames)."""
    if len(imgs) < 3:
        return
    mid = imgs[1]
    bbox = shots.window_bbox(mid)
    if not ctx.check(f"{label}: a window is on screen", bbox is not None, "the screen is black"):
        return
    bg = shots.dominant_color(mid, bbox)
    ctx.check(f"{label}: window is centred", shots.is_centered(bbox, mid.size, tol=8), f"bbox {bbox} in {mid.size}")
    stray = shots.stray_pixels(mid, bbox, bg)
    ctx.check(f"{label}: no stray pixels", stray <= 20, f"{stray} sampled pixels outside the animated area", )
    moved = ImageChops.difference(imgs[0], imgs[2]).getbbox()
    ctx.check(f"{label}: the picture is animated", moved is not None, "two frames 4 s apart are identical")


def check_stats(ctx, rows, nonfifo=True):
    rows = logs.steady(rows)
    if not rows:
        ctx.check("compositor stats present", False, "no 'stats/s' lines in logcat (tag twl)", "warn")
        return
    frames = statistics.median(r["frames"] for r in rows)
    imports = statistics.median(r["imports"] for r in rows)
    ctx.metric("comp_frames_per_s", frames)
    ctx.check("compositor draws at about the display rate", 50 <= frames <= 145, f"{frames} frames/s", "warn")
    ctx.check("one dma-buf import per drawn frame at most", imports <= 1.2 * max(frames, 1), f"{imports} imports for {frames} frames: lazy import regressed?")


def wsi_case(name, mode, images, duration=20, floor=None, band=None):
    @case(name, "wsi", f"vkmark cube, present mode {mode}, {'default' if images in (None, 0) else images} images")
    def fn(ctx):
        r = run_vkmark(ctx, name, mode, images, duration)
        if r["fps"] is None and not r["ok"]:
            return
        ctx.check("vkmark exited cleanly", r["ok"], r.get("exit", ""))
        ctx.check("no error lines from vkmark", not r["bad"], "; ".join(r["bad"]))
        ctx.check("a score was printed", r["fps"] is not None)
        if r["fps"]:
            ctx.metric("fps", r["fps"])
            if floor:
                ctx.check(f"fps >= {floor}", r["fps"] >= floor, f"{r['fps']}", "fail")
            if band:
                ctx.check(f"fps within {band}", band[0] <= r["fps"] <= band[1], f"{r['fps']}")
        check_frames(ctx, r["imgs"], name)
        check_stats(ctx, logs.parse_stats(ctx.adb.logcat("-s", "twl")))
    return fn


wsi_case("vkmark-mailbox-8", "mailbox", 8, floor=2000)
wsi_case("vkmark-immediate-8", "immediate", 8, floor=2000)
wsi_case("vkmark-mailbox-def", "mailbox", 0, floor=1000)
wsi_case("vkmark-immediate-def", "immediate", 0, floor=1000)
wsi_case("vkmark-fifo-8", "fifo", 8, band=(70, 130))


@case("vkmark-fifo-x3", "wsi", "FIFO three times in a row (regression for the driver's lost-wakeup hang, patch 0186)")
def fifo_repeat(ctx):
    for i in range(3):
        label = f"fifo-rep{i}"
        r = run_vkmark(ctx, label, "fifo", 8, 10, take_shots=False)
        if r["fps"] is None and not r["ok"]:
            return  # hang: recorded
        ctx.check(f"run {i}: clean exit", r["ok"], r.get("exit", ""))
        ctx.metric(f"fps_run{i}", r["fps"])


@case("vkcube", "wsi", "vkcube --wsi wayland --c 600 (default FIFO), rendered cube")
def vkcube(ctx):
    ctx.need_tool("vkcube")
    ctx.start_compositor()
    ctx.termux_run("BIN=vkcube", "sh", f"{DEV}/run_vk.sh", "vkcube", "--wsi", "wayland", "--c", "600")
    time.sleep(2)
    ctx.front()
    time.sleep(2)
    img = ctx.shot("vkcube")
    done = ctx.wait_marker("vkcube", "exit", 40)
    if done is None:
        ctx.hang(["vkcube"], "vkcube did not finish 600 frames in 40 s")
        return
    ctx.check("vkcube exited cleanly", done.startswith("vkcube: exit 0"), done)
    ctx.check("a textured frame is on screen", shots.color_count(img) > 500, f"{shots.color_count(img)} colours")


def phone_client_case(mode):
    @case(f"phone-client-{mode}", "buffers", f"CPU-drawn colour bars through {'wl_shm' if mode == 'shm' else 'linux-dmabuf (dma-heap)'}")
    def fn(ctx):
        ctx.start_compositor()
        ctx.termux_run("sh", f"{DEV}/run_pc.sh", mode)
        time.sleep(2)
        ctx.front()
        time.sleep(6)
        img = ctx.shot(f"bars-{mode}")
        bad = shots.bars_match(img)
        ctx.check("six colour bars are shown", not bad, f"mismatched bands: {bad}")
        rows = [l for l in ctx.lines(f"pc-{mode}") if l.endswith(" fps")]
        fps = [int(l.split(": ")[1].split()[0]) for l in rows]
        ctx.check("the client keeps getting frame callbacks", len(fps) >= 3 and min(fps[1:] or [0]) > 20, f"fps lines: {fps}")
        if fps:
            ctx.metric("fps", int(statistics.median(fps[1:] or fps)))
        ctx.check("no stall: second frame differs", ImageChops.difference(img, ctx.shot(f"bars-{mode}-later")).getbbox() is not None, "the moving bar did not move")
        ctx.termux_run("pkill", "phone_client")
    return fn


phone_client_case("shm")
phone_client_case("dmabuf")


def row_right_edge(img, bg, y0=0, y1=40):
    bb = shots.text_bbox(img, (0, y0, img.size[0], y1), bg)
    return None if bb is None else bb[2]


@case("foot", "toolkit", "foot terminal: text, key repeat (real held key), rotation both ways")
def foot(ctx):
    ctx.need_tool("foot")
    ctx.start_compositor()
    ctx.termux_run("sh", f"{DEV}/run_app.sh", "foot", "foot")
    ctx.wait_marker("foot", "started", 20)
    ctx.front()
    time.sleep(5)
    img0 = ctx.shot("start")
    bg = shots.dominant_color(img0)
    ctx.check("the window fills the screen", shots.window_bbox(img0, 4) == (0, 0, *img0.size) or shots.count_not_color(img0, (0, 0, *img0.size), (0, 0, 0), 20, 40) > 1000, "mostly black screen")
    ctx.check("prompt drawn at the top left", shots.text_bbox(img0, (0, 0, 700, 60), bg) is not None, "no text pixels")

    # typing through Android key events
    ctx.adb.text("echo hello from wayland")
    ctx.adb.key(66)
    time.sleep(1)
    img1 = ctx.shot("typed")
    tb = shots.text_bbox(img1, (0, 0, img1.size[0], 400), bg)
    ctx.check("typed text and its output appear", tb is not None and tb[3] > 60, f"text box {tb}")

    # key repeat: calibrate one cell width with 20 typed x, then hold x for 2 s
    ctx.adb.text("clear")
    ctx.adb.key(66)
    time.sleep(0.7)
    a = row_right_edge(ctx.shot("prompt"), bg)
    ctx.adb.text("x" * 20)
    time.sleep(0.7)
    b = row_right_edge(ctx.shot("twenty-x"), bg)
    if a is None or b is None or b <= a:
        ctx.check("key repeat calibration", False, f"edges {a} {b}")
    else:
        cell = (b - a) / 20
        ctx.adb.sh(f"{DEV}/uihold 45 2000", timeout=30)
        time.sleep(0.7)
        c = row_right_edge(ctx.shot("held"), bg)
        repeats = (c - b) / cell if c else 0
        ctx.metric("repeats_in_2s", round(repeats))
        ctx.check("a held key repeats (about 35 expected at 25/s after 600 ms)", 20 <= repeats <= 60, f"{repeats:.0f} repeats")

    # rotation: landscape and back
    ctx.adb.setting("user_rotation", "1")
    time.sleep(4)
    ctx.adb.text("echo landscape")
    ctx.adb.key(66)
    time.sleep(1)
    land = ctx.shot("landscape")
    ok, why = shots.landscape_upright(land)
    ctx.check("landscape: output follows the window and is upright", ok, why)
    ctx.adb.setting("user_rotation", "0")
    time.sleep(4)
    port = ctx.shot("portrait-again")
    ctx.check("back in portrait with content", port.size[0] < port.size[1] and shots.text_bbox(port, (0, 0, 700, 300), shots.dominant_color(port)) is not None, f"size {port.size}")
    ctx.kill_clients("foot")


def gtk_case(name, tool, argv=None, doc=""):
    @case(name, "toolkit", doc or f"{tool} (GTK3 on Wayland): window, typing, rotation")
    def fn(ctx):
        ctx.need_tool(tool)
        ctx.start_compositor()
        ctx.termux_run("CLEAN_XDG=1", "GDK_BACKEND=wayland", "sh", f"{DEV}/run_app.sh", tool, tool, *(argv or []))
        ctx.wait_marker(tool, "started", 20)
        ctx.front()
        time.sleep(8)  # GTK needs a moment
        img0 = ctx.shot("start")
        bb = shots.window_bbox(img0, 4)
        area = 0 if bb is None else (bb[2] - bb[0]) * (bb[3] - bb[1]) / (img0.size[0] * img0.size[1])
        ctx.check("a window fills the screen", area > 0.5, f"covers {area:.0%}")
        ctx.check("it is not a blank fill", shots.color_count(img0) > 20, f"{shots.color_count(img0)} colours")
        ctx.adb.text("hello from wayland")
        time.sleep(1.5)
        img1 = ctx.shot("typed")
        changed = ImageChops.difference(img0, img1).getbbox()
        ctx.check("typed text changes the window", changed is not None, "nothing changed after typing")
        ctx.adb.setting("user_rotation", "1")
        time.sleep(5)
        land = ctx.shot("landscape")
        lb = shots.window_bbox(land, 4)
        larea = 0 if lb is None else (lb[2] - lb[0]) * (lb[3] - lb[1]) / (land.size[0] * land.size[1])
        ctx.check("landscape: the window follows the new size", land.size[0] > land.size[1] and larea > 0.5, f"size {land.size}, covers {larea:.0%}")
        ctx.adb.setting("user_rotation", "0")
        time.sleep(4)
        # SIGKILL, not SIGTERM: Termux's mousepad segfaults in libgio when it handles SIGTERM (an app bug, reproduced with
        # the compositor idle); each run starts from a fresh CLEAN_XDG state, so nothing is left over from the kill
        ctx.termux_run("pkill", "-9", tool)
    return fn


gtk_case("xfce4-terminal", "xfce4-terminal")
gtk_case("mousepad", "mousepad")


@case("rotation-fps", "wsi", "vkmark mailbox, 8 images: landscape keeps at least 80 % of portrait fps")
def rotation_fps(ctx):
    port = run_vkmark(ctx, "rot-portrait", "mailbox", 8, 15, take_shots=False)
    if port["fps"] is None:
        return
    ctx.adb.setting("user_rotation", "1")
    time.sleep(3)
    land = run_vkmark(ctx, "rot-landscape", "mailbox", 8, 15, take_shots=False)
    if land["fps"] is None:
        return
    ratio = land["fps"] / port["fps"]
    ctx.metric("fps_portrait", port["fps"])
    ctx.metric("fps_landscape", land["fps"])
    ctx.metric("ratio", round(ratio, 2))
    ctx.check("landscape fps >= 50 % of portrait", ratio >= 0.5, f"{ratio:.2f}")
    ctx.check("landscape fps >= 80 % of portrait", ratio >= 0.8, f"{ratio:.2f}", "warn")


@case("soak", "wsi,soak", "vkmark mailbox for 120 s: no hang, steady frame rate (run with --soak)")
def soak(ctx):
    r = run_vkmark(ctx, "soak", "mailbox", 8, 120, take_shots=False)
    if r["fps"] is None:
        return
    ctx.check("clean exit", r["ok"], r.get("exit", ""))
    ctx.metric("fps", r["fps"])
    rows = logs.steady(logs.parse_stats(ctx.adb.logcat("-s", "twl")))
    if rows:
        fr = [x["frames"] for x in rows]
        ctx.check("frame rate stays steady", min(fr) >= 0.6 * statistics.median(fr), f"min {min(fr)}, median {statistics.median(fr)}", "warn")
