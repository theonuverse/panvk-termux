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
    # vkmark and vkcube draw no frame of their own: the compositor's title bar and border are not part of the picture
    stray = shots.stray_pixels(mid, shots.filled_box(mid, bbox, bg), bg)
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


@case("vkmark-no-variables", "wsi", "vkmark mailbox with no PANVK_* variable: the driver's defaults give dma-bufs and at least 3776 fps")
def vkmark_no_variables(ctx):
    r = run_vkmark(ctx, "novars", "mailbox", None, 10, take_shots=False)
    if r["fps"] is None:
        return
    ctx.metric("fps", r["fps"])
    ctx.check("vkmark exited cleanly", r["ok"], r.get("exit", ""))
    imports = sum(x["imports"] for x in logs.parse_stats(ctx.adb.logcat("-s", "twl")))
    ctx.metric("dmabuf_imports", imports)
    ctx.check("the compositor receives dma-bufs", imports > 0, f"{imports} imports")
    ctx.check("fps >= 3776", r["fps"] >= 3776, f"{r['fps']}")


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
        box = shots.window_bbox(img)
        if not ctx.check("a window is on screen", box is not None, "the screen is black"):
            return
        bad = shots.bars_match(img.crop(box))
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


@case("key-order", "toolkit", "injected keys reach a terminal complete and in order, from the very first one")
def key_order(ctx):
    ctx.need_tool("foot")
    # y, z and / sit elsewhere on other layouts than on the one the injected events assume
    line = "echo hello /lazy from-clear"
    for attempt in range(3):  # the keyboard app reordered the first keys of a fresh session, not every time
        ctx.start_compositor()
        ctx.termux_run("sh", f"{DEV}/run_keys.sh", f"keys{attempt}")
        ctx.wait_marker(f"keys{attempt}", "started", 20)
        ctx.front()
        time.sleep(5)
        ctx.adb.text(line)
        ctx.adb.key(66)
        got = ctx.wait_marker(f"keys{attempt}", "got", 30)
        ctx.check(f"session {attempt + 1}: typed text arrives unchanged", got == f"keys{attempt}: got {line}", got or "nothing arrived")


@case("foot", "toolkit", "foot terminal: text, key repeat (real held key), rotation both ways")
def foot(ctx):
    ctx.need_tool("foot")
    ctx.start_compositor()
    ctx.termux_run("sh", f"{DEV}/run_app.sh", "foot", "foot")
    ctx.wait_marker("foot", "started", 20)
    ctx.front()
    time.sleep(5)
    ctx.fullscreen()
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
        ctx.fullscreen()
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


def ime_state(ctx):
    ctx.adb.logcat_clear()
    ctx.adb.broadcast("com.termux.wayland.IME_STATE")
    time.sleep(1.2)
    return ctx.adb.logcat("-s", "twl-ime").strip().splitlines()[-1:] or [""]


def ime_case(name, tool, argv=None, env=()):
    @case(name, "lifecycle", f"input method text committed through the InputConnection reaches {tool}; Android's keyboard toggle")
    def fn(ctx):
        ctx.need_tool(tool)
        ctx.start_compositor()
        ctx.termux_run(*env, "sh", f"{DEV}/run_app.sh", tool, tool, *(argv or []))
        ctx.wait_marker(tool, "started", 20)
        ctx.front()
        time.sleep(8)
        before = ctx.shot("before")
        bg = shots.dominant_color(before)
        # what the soft keyboard does: committed text, then a composition that is replaced, then a backspace
        ctx.adb.broadcast("com.termux.wayland.IME_COMMIT", text="hello ime")
        time.sleep(1.5)
        typed = ctx.shot("committed")
        ctx.check("committed IME text appears", ImageChops.difference(before, typed).getbbox() is not None, "nothing changed")
        ctx.adb.broadcast("com.termux.wayland.IME_COMPOSE", text="wor")
        time.sleep(0.8)
        ctx.adb.broadcast("com.termux.wayland.IME_COMPOSE", text="world")
        time.sleep(0.8)
        ctx.adb.broadcast("com.termux.wayland.IME_FINISH")
        time.sleep(1)
        composed = ctx.shot("composed")
        ctx.check("a composition shows up and is kept when finished", ImageChops.difference(typed, composed).getbbox() is not None, "nothing changed")
        ctx.adb.broadcast("com.termux.wayland.IME_DELETE", before=5, after=0)
        time.sleep(1)
        deleted = ctx.shot("deleted")
        ctx.check("backspace through deleteSurroundingText removes text", ImageChops.difference(composed, deleted).getbbox() is not None, "nothing changed")
        ctx.adb.broadcast("com.termux.wayland.IME_COMMIT", text="\u00e9\u20ac")
        time.sleep(1.2)
        uni = ctx.shot("unicode")
        ctx.check("characters outside the keymap are typed too", ImageChops.difference(deleted, uni).getbbox() is not None, "nothing changed")

        # the soft keyboard: toggled like the notification button / three-finger tap do
        s0 = ime_state(ctx)[0]
        ctx.adb.broadcast("com.termux.wayland.KEYBOARD_TOGGLE")
        time.sleep(2)
        s1 = ime_state(ctx)[0]
        ctx.check("the keyboard toggle shows the soft keyboard", "shown=true" in s1, f"{s0} -> {s1}")
        ctx.adb.broadcast("com.termux.wayland.KEYBOARD_TOGGLE")
        time.sleep(2)
        s2 = ime_state(ctx)[0]
        ctx.check("and hides it again", "shown=false" in s2, s2)
        ctx.termux_run("pkill", "-9", tool)


ime_case("ime-foot", "foot", argv=None)
ime_case("ime-mousepad", "mousepad", env=("CLEAN_XDG=1", "GDK_BACKEND=wayland"))


@case("pointer-capture", "lifecycle", "a pointer lock captures Android's pointer: relative motion goes past the screen edges; capture ends with the client")
def pointer_capture(ctx):
    ctx.start_compositor()
    ctx.termux_run("sh", f"{DEV}/run_lock.sh")
    ctx.wait_marker("lock", "ready", 20)
    ctx.front()
    time.sleep(3)
    # a mouse appears and moves a little: the Android pointer hovers the (centred) window, the client locks it on enter
    ctx.adb.sh(f"{DEV}/uimouse 2 2 5", timeout=30)
    ctx.check("the client locked the pointer", ctx.wait_marker("lock", "locked", 10) is not None, "; ".join(ctx.lines("lock")[-4:]))
    state = ime_state(ctx)[0]
    ctx.check("the app captures the pointer while it is locked", "wantCapture=true" in state and "captured=true" in state, state)

    # 200 events of 30 px = 6000 px, nearly five screen widths: only a captured pointer reports all of it
    before = ctx.lines("lock")
    ctx.adb.sh(f"{DEV}/uimouse 30 0 200 500", timeout=40)
    time.sleep(1)
    sums = [l for l in ctx.lines("lock") if l.startswith("lock: rel ")]
    total = float(sums[-1].split()[2]) if sums else 0.0
    ctx.metric("captured_dx_logical", round(total))
    # the scale is about 1.9 here, so about 3200 logical units; the screen is about 680 wide
    ctx.check("relative motion is not limited by the screen edges", total > 1500, f"sum {total} (last lines: {ctx.lines('lock')[-3:]})")
    ctx.termux_run("pkill", "lock_client")
    time.sleep(3)
    state = ime_state(ctx)[0]
    ctx.check("capture is released when the client goes away", "wantCapture=false" in state and "captured=false" in state, state)
    ctx.kill_clients("lock_client")


@case("drm-shim", "driver", "fake /dev/dri/renderD128 and the dma-heap libgbm: shimtest (stat/readdir/sysfs/ioctl, gbm create/map/import) passes on the phone")
def drm_shim(ctx):
    ctx.termux_run("sh", f"{DEV}/run_shim.sh")
    ctx.wait_marker("shim", "done", 40)
    lines = ctx.lines("shim")
    ctx.check("shimtest passes", any(l.endswith("all ok") for l in lines), "; ".join(lines[-5:]) or "no output (is wayland/out/shim/bionic built?)")


def chromium_case(name, gpu):
    tags = "experimental" if gpu else "browser"
    doc = ("Chromium with the render-node shim and Zink on PanVK: dma-bufs reach the compositor (experimental: the GPU path can still hang kbase)" if gpu
           else "Chromium (ozone-wayland, software rendering, shm): starts, draws an animated page")

    @case(name, tags, doc)
    def fn(ctx):
        ctx.need_tool("chromium-browser")
        ctx.start_compositor()
        ctx.adb.logcat_clear()
        env = ["WAIT=12"] if gpu else ["WAIT=12", "SHIM=0", "ZINK=0", "CHR_FLAGS=--disable-gpu"]
        ctx.termux_run(*env, "sh", f"{DEV}/run_chromium.sh", "chromium", "testpage")
        ctx.wait_marker("chromium", "started", 20)
        ctx.front()
        time.sleep(8)
        ctx.fullscreen()
        img0 = ctx.shot("page")
        time.sleep(1.1)
        img1 = ctx.shot("page-later")
        bg = shots.dominant_color(img0, (0, 600, img0.size[0], img0.size[1] - 200))
        ctx.check("the page is drawn (blue background)", bg[2] > bg[0] + 40 and bg[2] > 100, f"dominant colour {bg}")
        ctx.check("the page animates", ImageChops.difference(img0, img1).getbbox() is not None, "two frames 1 s apart are identical")
        rows = logs.parse_stats(ctx.adb.logcat("-s", "twl"))
        imports = sum(r["imports"] for r in rows)
        commits = sum(r["commits"] for r in rows)
        ctx.metric("dmabuf_imports", imports)
        ctx.metric("commits", commits)
        if gpu:
            ctx.check("Chromium hands over dma-bufs (zero copy through the shim)", imports > 0, f"{imports} dma-buf imports in the compositor log")
            failed = ctx.adb.logcat("-s", "twl").count("dma-buf import failed")
            ctx.check("no dma-buf import failed", failed == 0, f"{failed} failed imports")
        # a clean shutdown: SIGKILL of a process with GPU jobs in flight makes kbase report fatal group errors and Android reinitialise every Vulkan queue
        ctx.termux_run("pkill", "chromium")
        time.sleep(5)
        ctx.termux_run("pkill", "-9", "chromium")
    return fn


chromium_case("chromium", gpu=False)
chromium_case("chromium-gpu", gpu=True)


def gl_case(name, tool, argv=(), seconds=22, animated=True, fps_floor=None):
    @case(name, "gl", f"{tool} through Zink on PanVK (OpenGL ES on the GPU, dma-bufs to the compositor)")
    def fn(ctx):
        ctx.need_tool(tool)
        ctx.start_compositor()
        ctx.adb.logcat_clear()
        ctx.termux_run("sh", f"{DEV}/run_gl.sh", name, str(seconds), tool, *argv)
        ctx.wait_marker(name, "started", 20)
        ctx.front()
        time.sleep(9)
        img0 = ctx.shot("a")
        time.sleep(1.2)
        img1 = ctx.shot("b")
        ctx.check("the window is drawn (not blank)", shots.color_count(img0) > 40, f"{shots.color_count(img0)} colours")
        if animated:
            ctx.check("the picture moves", ImageChops.difference(img0, img1).getbbox() is not None, "two frames 1.2 s apart are identical")
        ctx.wait_marker(name, "logdone", seconds + 10)
        lines = ctx.lines(name)
        rows = logs.parse_stats(ctx.adb.logcat("-s", "twl"))
        imports = sum(r["imports"] for r in rows)
        ctx.metric("dmabuf_imports", imports)
        # a program that silently falls back to software rendering still draws: only the dma-bufs show the GPU was used
        ctx.check("the frames come from the GPU (dma-bufs reach the compositor)", imports > 0, f"{imports} imports")
        fps = [float(m.group(1)) for l in lines for m in [re.search(r"= ([\d.]+) FPS", l)] if m]
        if fps:
            ctx.metric("fps", round(max(fps), 1))
            if fps_floor:
                ctx.check(f"at least {fps_floor} fps", max(fps) >= fps_floor, f"{fps}")
        bad = [l for l in lines if re.search(r"ZINK|failed to|VK_ERROR|DEVICE_LOST|Segmentation|Aborted", l)]
        ctx.check("no Zink/EGL errors in the program's output", not bad, "; ".join(bad[:3]))
    return fn


gl_case("egl-gears", "eglgears_wayland", fps_floor=30)
gl_case("es2-gears", "es2gears_wayland", fps_floor=30)
gl_case("gtk4-widget-factory", "gtk4-widget-factory", animated=False, seconds=25)


def xwayland_case(name, client, animated, gl=False, args=()):
    @case(name, "experimental" if gl else "x11", f"rootful Xwayland (an X11 'screen' as one window of the compositor) running {client}" + (" over DRI3 (experimental: glamor Xwayland + shim + Zink, about 1 frame/s so far)" if gl else ""))
    def fn(ctx):
        ctx.need_tool("Xwayland")
        ctx.need_tool(client)
        ctx.start_compositor()
        ctx.adb.logcat_clear()
        ctx.termux_run(*(["GL=1", "GLAMOR=1"] if gl else []), "sh", f"{DEV}/run_x.sh", name, "26", client, *args)
        ctx.wait_marker(name, "started", 20)
        ctx.front()
        time.sleep(10)
        img0 = ctx.shot("a")
        time.sleep(1.2)
        img1 = ctx.shot("b")
        ctx.check("the X window is drawn (not a blank screen)", shots.color_count(img0) > 3, f"{shots.color_count(img0)} colours")
        ctx.check("the X client's pixels are there", shots.count_not_color(img0, (0, 0, 600, 600), (0, 0, 0), 30, 4) > 200, "only the black X root window")
        if animated:
            ctx.check("the picture moves", ImageChops.difference(img0, img1).getbbox() is not None, "two frames 1.2 s apart are identical")
        ctx.wait_marker(name, "logdone", 40)
        ctx.termux_run("pkill", "Xwayland")
    return fn


xwayland_case("xwayland-xeyes", "xeyes", animated=False)
xwayland_case("xwayland-vkmark", "vkmark", animated=True, gl=True, args=("--winsys", "xcb", "-b", "cube:duration=30"))


def wm(ctx, cmd):
    ctx.adb.broadcast("com.termux.wayland.WM", cmd=cmd)
    time.sleep(2.5)


def near(img, box, rgb, tol=45, step=2):
    """Pixels of `box` within `tol` of an RGB colour."""
    n = 0
    x0, y0, x1, y1 = box
    for y in range(y0, y1, step):
        for x in range(x0, x1, step):
            p = img.getpixel((x, y))
            if abs(p[0] - rgb[0]) <= tol and abs(p[1] - rgb[1]) <= tol and abs(p[2] - rgb[2]) <= tol:
                n += 1
    return n


@case("windows-panel", "windows", "a layer-shell panel and two floating windows: nothing under the panel, focus indicator, workspaces")
def windows_panel(ctx):
    ctx.need_tool("foot")
    ctx.need_tool("mousepad")
    ctx.start_compositor()
    ctx.termux_run("sh", f"{DEV}/run_panel.sh", "top", "48")
    ctx.check("the panel maps", ctx.wait_marker("panel", "mapped", 20) is not None, "; ".join(ctx.lines("panel")[-3:]))
    conf = [l for l in ctx.lines("panel") if "configured" in l]
    logical_w = int(re.search(r"configured (\d+)x", conf[-1]).group(1)) if conf else 683
    ctx.termux_run("sh", f"{DEV}/run_app.sh", "foot", "foot")
    ctx.wait_marker("foot", "started", 20)
    ctx.termux_run("CLEAN_XDG=1", "GDK_BACKEND=wayland", "sh", f"{DEV}/run_app.sh", "mousepad", "mousepad")
    ctx.wait_marker("mousepad", "started", 20)
    ctx.front()
    time.sleep(12)
    img = ctx.shot("windows")
    w, h = img.size
    scale = w / logical_w  # the output scale, from the panel's configured (logical) width
    panel_h = int(48 * scale)  # the panel's exclusive zone in pixels
    blue = (0x20, 0x40, 0xc0)
    ctx.check("the panel is drawn at the top", near(img, (w // 3, 5, w - 40, panel_h - 5), blue, 70) > 500, "no blue bar at the top")
    ctx.check("nothing but windows below the panel", near(img, (0, panel_h + 12, w, h), blue, 40) < 30, "the panel colour appears below its zone")
    ctx.check("windows are drawn below the panel", shots.count_not_color(img, (0, panel_h + 12, w, h), (0, 0, 0), 20, 8) > 2000, "blank")
    accent = (0x4a, 0x9e, 0xff)
    acc = near(img, (0, panel_h, w, h), accent, 40, 1)
    ctx.metric("accent_pixels", acc)
    ctx.check("the focused GTK window draws its own frame (no compositor border)", acc <= 150, f"accent pixels {acc}")

    # focus moves to foot, which has no decoration of its own: the compositor's accent border appears on it
    wm(ctx, "window:next")
    img2 = ctx.shot("next-window")
    acc2 = near(img2, (0, panel_h, w, h), accent, 40, 1)
    ctx.check("window:next puts the focus border on the other window", acc2 > 150, f"accent pixels {acc2}")

    # workspace 2 is empty: only the panel is left; workspace 1 brings the windows back
    wm(ctx, "workspace:2")
    img3 = ctx.shot("workspace-2")
    ctx.check("an empty workspace shows no windows", shots.count_not_color(img3, (0, panel_h + 12, w, h), (0, 0, 0), 20, 8) < 200, "windows are still visible")
    ctx.check("the panel stays", near(img3, (w // 3, 5, w - 40, panel_h - 5), blue, 70) > 500, "the panel is gone")
    wm(ctx, "workspace:1")
    img4 = ctx.shot("workspace-1")
    ctx.check("the windows come back", shots.count_not_color(img4, (0, panel_h + 12, w, h), (0, 0, 0), 20, 8) > 2000, "still empty")

    ctx.termux_run("pkill", "foot")
    ctx.termux_run("pkill", "-9", "mousepad")
    ctx.termux_run("pkill", "panel_client")
    time.sleep(2)


@case("virtual-input", "input", "zwp_virtual_keyboard_v1 types into foot (a logcat line typed by a virtual keyboard), zwlr_virtual_pointer_v1 moves and clicks without error")
def virtual_input(ctx):
    ctx.need_tool("foot")
    ctx.start_compositor()
    ctx.termux_run("sh", f"{DEV}/run_app.sh", "foot", "foot")
    ctx.wait_marker("foot", "started", 20)
    ctx.front()
    time.sleep(4)
    ctx.adb.logcat_clear()
    ctx.termux_run("sh", f"{DEV}/run_vinput.sh", "type", "/system/bin/log", "-t", "vkok", "typed")
    ok = ctx.wait_marker("vinput", "typed", 20)
    ctx.check("the virtual keyboard client ran", ok is not None, "; ".join(ctx.lines("vinput")[-3:]))
    time.sleep(3)
    ctx.check("foot received the typed command and ran it", "typed" in ctx.adb.logcat("-s", "vkok"), "no line with tag vkok in logcat")
    ctx.termux_run("sh", f"{DEV}/run_vinput.sh", "point")
    ctx.check("the virtual pointer client ran", ctx.wait_marker("vinput", "pointed", 20) is not None, "; ".join(ctx.lines("vinput")[-3:]))
    img = ctx.shot("after-pointer")
    ctx.check("the screen still shows content", shots.color_count(img) > 5, "blank screen")
    ctx.kill_clients("foot")


@case("screencopy", "capture", "zwlr_screencopy: a client copies the whole screen and a region; wlr-randr reads and changes the scale")
def screencopy(ctx):
    ctx.need_tool("foot")
    ctx.start_compositor()
    ctx.termux_run("sh", f"{DEV}/run_app.sh", "foot", "foot")
    ctx.wait_marker("foot", "started", 20)
    ctx.front()
    time.sleep(5)
    ctx.fullscreen()
    img = ctx.shot("screen")
    w, h = img.size
    ctx.termux_run("sh", f"{DEV}/run_capture.sh")
    line = ctx.wait_marker("capture", "", 20)
    m = re.search(r"capture: (\d+)x(\d+) nonblack=(\d+) avg=(\d+),(\d+),(\d+)", line or "")
    ctx.check("the capture client got a frame", m is not None, line or "no output")
    if m:
        cw, ch, nonblack = int(m.group(1)), int(m.group(2)), int(m.group(3))
        ctx.check("the capture has the screen's size", (cw, ch) == (w, h), f"capture {cw}x{ch}, screenshot {w}x{h}")
        ctx.check("the capture shows the terminal (not black)", nonblack > 50, f"{nonblack} % non-black")
        # its average colour is the screenshot's, give or take the cursor and text
        from PIL import ImageStat
        avg = ImageStat.Stat(img.convert("RGB")).mean
        got = [int(m.group(i)) for i in (4, 5, 6)]
        ctx.check("its colours match the screenshot", all(abs(a - b) < 12 for a, b in zip(avg, got)), f"screenshot {[round(a) for a in avg]}, capture {got}")
    ctx.adb.logcat_clear()
    ctx.termux_run("sh", f"{DEV}/run_capture.sh", "region", "10", "10", "200", "100")
    line = ctx.wait_marker("capture", "", 20)
    ctx.check("a region has its own size", line is not None and re.search(r"capture: (\d+)x(\d+)", line) is not None and int(re.search(r"capture: (\d+)x", line).group(1)) < w, line or "no output")

    # the standard protocol too: ext_image_copy_capture_v1 (what newer grim / OBS use)
    ctx.adb.logcat_clear()
    ctx.termux_run("sh", f"{DEV}/run_capture.sh", "ext")
    line = ctx.wait_marker("capture", "", 20)
    m = re.search(r"capture: (\d+)x(\d+) nonblack=(\d+)", line or "")
    ctx.check("ext_image_copy_capture gives a frame of the screen's size that is not black", m is not None and (int(m.group(1)), int(m.group(2))) == (w, h) and int(m.group(3)) > 50, line or "no output")

    # wlr-randr: the head, then a scale change and back
    if ctx.tools.get("wlr-randr") not in (None, "no"):
        ctx.adb.logcat_clear()
        ctx.termux_run("sh", f"{DEV}/run_randr.sh")
        ctx.wait_marker("randr", "end", 20)
        text = "\n".join(ctx.lines("randr"))
        ctx.check("wlr-randr lists the Android display", "Android-1" in text and re.search(r"\d+x\d+ px", text) is not None, text[-200:])
        sc = re.search(r"Scale: ([0-9.]+)", text)
        if sc:
            orig = float(sc.group(1))
            ctx.adb.logcat_clear()
            ctx.termux_run("sh", f"{DEV}/run_randr.sh", "--output", "Android-1", "--scale", "1.0" if orig != 1.0 else "1.25")
            ctx.wait_marker("randr", "end", 20)
            time.sleep(2)
            ctx.adb.logcat_clear()
            ctx.termux_run("sh", f"{DEV}/run_randr.sh")
            ctx.wait_marker("randr", "end", 20)
            changed = re.search(r"Scale: ([0-9.]+)", "\n".join(ctx.lines("randr")))
            ctx.check("wlr-randr changed the scale", changed is not None and abs(float(changed.group(1)) - orig) > 0.05, f"was {orig}, now {changed.group(1) if changed else None}")
            img2 = ctx.shot("rescaled")
            ctx.check("the screen still shows content after the scale change", shots.color_count(img2) > 3, "blank")
            # back to what it was, and forget the saved choice (the app goes back to automatic)
            ctx.termux_run("sh", f"{DEV}/run_randr.sh", "--output", "Android-1", "--scale", str(orig))
            ctx.wait_marker("randr", "end", 20)
            ctx.adb.sh("am broadcast -a com.termux.wayland.SCALE -p com.termux.wayland --ei scale120 0")
    ctx.kill_clients("foot")


@case("xfce-panel-native", "desktop", "a real xfce4-panel session: panel at the top, taskbar button per window (foreign-toplevel), click minimizes and restores, menu popup")
def xfce_panel_native(ctx):
    ctx.need_tool("xfce4-panel")
    ctx.need_tool("foot")
    ctx.start_compositor()
    ctx.termux_run("sh", f"{DEV}/run_cli.sh", "stop", "--session-only")
    time.sleep(2)
    ctx.termux_run("sh", f"{DEV}/run_cli.sh", "start", "xfce")
    time.sleep(10)
    ctx.termux_run("sh", f"{DEV}/run_app.sh", "foot", "foot")
    ctx.wait_marker("foot", "started", 20)
    ctx.front()
    time.sleep(6)
    wm(ctx, "window:maximize")
    img = ctx.shot("session")
    w, h = img.size
    panel_h = int(h * 0.02)  # the top panel is about 2 % of this tall screen

    def filled(image, box):
        """Share of the box that is not black (sampled every 4th pixel)."""
        area = (box[2] - box[0]) * (box[3] - box[1]) / 16
        return shots.count_not_color(image, box, (0, 0, 0), 12, 4) / max(area, 1)

    area_below = (0, panel_h + 60, w, h // 2)  # under the panel and the window's title bar

    def terminal(image):
        """Share of the area that has the terminal's dark grey background (the wallpaper behind it is blue)."""
        return near(image, area_below, (0x24, 0x24, 0x24), 8, 4) / ((area_below[2] - area_below[0]) * (area_below[3] - area_below[1]) / 16)
    ctx.check("the panel is drawn at the top", filled(img, (0, 0, w, panel_h)) > 0.5, f"{filled(img, (0, 0, w, panel_h)):.0%} of the top strip is drawn")
    ctx.check("the terminal is below the panel", terminal(img) > 0.8, f"{terminal(img):.0%} is terminal")
    ctx.check("a dock is drawn at the bottom", filled(img, (w // 4, h - 100, 3 * w // 4, h)) > 0.3, "no dock")

    # the taskbar button of the window sits in the left half of the top panel: a click minimizes, another restores
    x, y = int(w * 0.35), panel_h // 2 + 2
    ctx.adb.sh(f"input tap {x} {y}")
    time.sleep(3)
    gone = ctx.shot("minimized")
    ctx.check("clicking the taskbar button minimizes the window", terminal(gone) < 0.05, f"{terminal(gone):.0%} is still terminal")
    ctx.adb.sh(f"input tap {x} {y}")
    time.sleep(3)
    back = ctx.shot("restored")
    ctx.check("clicking it again brings the window back", terminal(back) > 0.8, f"{terminal(back):.0%} is terminal")

    # the Applications menu is a popup of the panel
    ctx.adb.sh(f"input tap {int(w * 0.05)} {y}")
    time.sleep(2)
    menu = ctx.shot("menu")
    ctx.check("the Applications menu opens", ImageChops.difference(back, menu).getbbox() is not None and shots.count_not_color(menu, (0, panel_h, w // 2, h // 3), (0x24, 0x24, 0x24), 20, 4) > 1500, "nothing opened")
    ctx.adb.key(4)  # back closes the popup
    ctx.termux_run("sh", f"{DEV}/run_cli.sh", "stop", "--session-only")
    ctx.kill_clients("foot")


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


# ---- Android lifecycle: foreground service, background pacing, swapchain recreation --------------------

@case("service-foreground", "lifecycle", "the compositor runs in a foreground service with a notification and survives the app going to the background")
def service_foreground(ctx):
    ctx.start_compositor()
    st = ctx.adb.service_state()
    ctx.check("the compositor service runs in the foreground", st["running"] and st["foreground"], str(st))
    ctx.check("specialUse foreground service type", st["types"] == "0x40000000", st["types"])
    ctx.check("with an ongoing notification", ctx.adb.has_notification(), "no notification of com.termux.wayland")
    ctx.adb.home()
    time.sleep(4)
    st = ctx.adb.service_state()
    ctx.check("still a foreground service in the background", st["running"] and st["foreground"], str(st))
    ctx.front()
    time.sleep(3)
    ctx.check("the compositor process survived (same service)", ctx.adb.service_state()["running"])
    swaps = ctx.adb.logcat("-s", "twl").count("swapchain format")
    ctx.check("the swapchain was recreated on return", swaps >= 2, f"{swaps} swapchain creations in the log")

    # the notification's Stop action: the service ends and the notification goes away (later cases start it afresh)
    dump = ctx.adb.sh("dumpsys notification --noredact | grep -A60 -m1 'pkg=com.termux.wayland'")
    ctx.check("the notification has its Keyboard, Settings and Stop actions", "actions=3" in dump and all(t in dump for t in ("Keyboard", "Settings", "Stop")), "actions missing on the notification")
    ctx.adb.broadcast("com.termux.wayland.STOP_SERVICE")  # what the Stop button does (the button click itself is not automated)
    time.sleep(3)
    ctx.check("Stop ends the service", not ctx.adb.service_state()["running"], str(ctx.adb.service_state()))
    ctx.check("and removes the notification", not ctx.adb.has_notification(), "notification still there")


def background_rows(rows):
    """Compositor seconds in which nothing was drawn, callbacks were still sent (the window-less timer) and the client kept
    committing frames: a stalled client commits nothing."""
    return [r for r in rows if r["frames"] == 0 and r["cb_done"] >= 30 and r["commits"] >= 30]


@case("background-vkmark-fifo", "lifecycle", "vkmark (FIFO needs frame callbacks) survives HOME and returning to the app")
def background_vkmark(ctx):
    label = "bg-vkmark"
    ctx.start_compositor()
    ctx.termux_run("PANVK_KBASE_WL_NONFIFO_IMAGES=8", "sh", f"{DEV}/run_vk.sh", label, "-b", "cube:duration=45", "--winsys", "wayland", "-p", "fifo")
    time.sleep(2)
    ctx.front()
    time.sleep(6)
    before = [ctx.shot("before-0")]
    time.sleep(2)
    before.append(ctx.shot("before-1"))
    ctx.check("animated before going to the background", ImageChops.difference(*before).getbbox() is not None, "two frames identical")

    ctx.adb.home()
    time.sleep(6)  # in the background: no window, the compositor answers frame callbacks from its timer
    ctx.check("vkmark still runs in the background", bool(ctx.adb.pidof("vkmark")), "the process is gone")
    ctx.front()
    time.sleep(5)
    after = [ctx.shot("after-0")]
    time.sleep(2)
    after.append(ctx.shot("after-1"))
    bbox = shots.window_bbox(after[0])
    ctx.check("the window is back after returning", bbox is not None, "black screen: the swapchain was not recreated")
    ctx.check("and animated again", ImageChops.difference(*after).getbbox() is not None, "two frames identical after returning")
    if bbox:
        ctx.check("centred again", shots.is_centered(bbox, after[0].size, tol=8), f"bbox {bbox}")

    done = ctx.wait_marker(label, "exit", 55)
    if done is None:
        ctx.hang(["vkmark"], "vkmark stalled after the background round trip")
        return
    ctx.check("vkmark exited cleanly", done.startswith(f"{label}: exit 0"), done)
    rows = logs.parse_stats(ctx.adb.logcat("-s", "twl"))
    bg = background_rows(rows)
    ctx.metric("background_seconds_with_timer_callbacks", len(bg))
    ctx.check("the client kept rendering in the background (timer callbacks, commits, nothing drawn)", len(bg) >= 2, f"{len(bg)} such seconds; a stalled client commits nothing")


@case("background-foot", "lifecycle", "foot keeps working after HOME and returning: content kept, typing still reaches it")
def background_foot(ctx):
    ctx.need_tool("foot")
    ctx.start_compositor()
    ctx.termux_run("sh", f"{DEV}/run_app.sh", "foot", "foot")
    ctx.wait_marker("foot", "started", 20)
    ctx.front()
    time.sleep(5)
    ctx.fullscreen()
    bg = shots.dominant_color(ctx.shot("start"))
    ctx.adb.text("echo before background")
    ctx.adb.key(66)
    time.sleep(1)
    one = ctx.shot("typed-before")
    box1 = shots.text_bbox(one, (0, 0, one.size[0], 1100), bg)
    ctx.check("text before", box1 is not None, "no text")

    ctx.adb.home()
    time.sleep(5)
    ctx.check("foot is still running", ctx.wait_marker("foot", "exit", 0.1) is None, "foot exited while in the background")
    ctx.front()
    time.sleep(3)
    back = ctx.shot("returned")
    ctx.check("earlier content is still there", shots.text_bbox(back, (0, 0, back.size[0], 1100), bg) is not None, "empty terminal after returning")
    ctx.adb.text("echo after")
    ctx.adb.key(66)
    time.sleep(1)
    two = ctx.shot("typed-after")
    box2 = shots.text_bbox(two, (0, 0, two.size[0], 1100), bg)
    ctx.check("typing reaches foot after returning", box1 is not None and box2 is not None and box2[3] > box1[3], f"before {box1}, after {box2}")
    ctx.kill_clients("foot")


@case("gpu-fault-recovery", "lifecycle", "an injected GPU fault: the Vulkan device is rebuilt, windows keep their content and keep working")
def gpu_fault_recovery(ctx):
    ctx.need_tool("foot")
    ctx.start_compositor()
    ctx.termux_run("sh", f"{DEV}/run_app.sh", "foot", "foot")
    ctx.wait_marker("foot", "started", 20)
    ctx.front()
    time.sleep(5)
    ctx.fullscreen()
    ctx.adb.text("echo before the fault")
    ctx.adb.key(66)
    time.sleep(1.5)
    before = ctx.shot("before")
    bg = shots.dominant_color(before)
    box = shots.text_bbox(before, (0, 0, before.size[0], 1100), bg)
    ctx.check("text before", box is not None, "no text")
    for i in range(3):
        ctx.adb.logcat_clear()
        wm(ctx, "gpu:fault")
        log = ctx.adb.logcat("-s", "twl")
        ctx.check(f"fault {i}: the device is rebuilt", "Vulkan device rebuilt" in log and "could not be restored" not in log, log.strip()[-300:])
    after = ctx.shot("after")
    diff = ImageChops.difference(before.crop((0, 100, *before.size)), after.crop((0, 100, *after.size))).convert("L")
    changed = sum(1 for v in diff.getdata() if v > 40)
    ctx.metric("pixels_changed", changed)
    ctx.check("the window shows the same content", changed < 20000, f"{changed} pixels differ")
    ctx.adb.text("echo after the fault")
    ctx.adb.key(66)
    time.sleep(1.5)
    typed = ctx.shot("typed-after")
    box2 = shots.text_bbox(typed, (0, 0, typed.size[0], 1100), bg)
    ctx.check("typing still works and is drawn", box is not None and box2 is not None and box2[3] > box[3], f"before {box}, after {box2}")
    ctx.kill_clients("foot")


@case("clipboard-bridge", "lifecycle", "Wayland <-> Android clipboard: a client's copy reaches Android, an Android copy reaches a client")
def clipboard_bridge(ctx):
    ctx.start_compositor()
    ctx.front()
    time.sleep(2)

    # Wayland -> Android: a client takes the selection, Android's clipboard must hold the text
    ctx.termux_run("sh", f"{DEV}/run_clip.sh", "set", "wayland-says-hi")
    ctx.front()
    ctx.wait_marker("clip-set", "set: selection owned", 20)
    time.sleep(2)
    ctx.adb.logcat_clear()
    ctx.adb.broadcast("com.termux.wayland.CLIP_GET")
    time.sleep(1.5)
    got = ctx.adb.logcat("-s", "twl-clip")
    ctx.check("a client's copy reaches the Android clipboard", "text=wayland-says-hi" in got, got.strip().splitlines()[-1] if got.strip() else "no CLIP_GET output (is the app focused?)")

    # Android -> Wayland: Android copies, the focused client is offered the text
    ctx.termux_run("pkill", "clip_client")
    time.sleep(1)
    ctx.termux_run("sh", f"{DEV}/run_clip.sh", "get")
    ctx.front()
    ctx.wait_marker("clip-get", "get: ready", 20)
    time.sleep(2)
    ctx.adb.broadcast("com.termux.wayland.CLIP_SET", text="android-says-hi")
    line = ctx.wait_marker("clip-get", "clip: android-says-hi", 10)
    ctx.check("an Android copy is offered to the focused client", line is not None, "; ".join(ctx.lines("clip-get")[-3:]))

    # rich content: an Android copy with html is offered as text/html too
    ctx.adb.broadcast("com.termux.wayland.CLIP_SET_HTML", text="rich-says-hi", html="<b>rich-says-hi</b>")
    line = ctx.wait_marker("clip-get", "clip: rich-says-hi", 10)
    types = [l for l in ctx.lines("clip-get") if l.startswith("clip-get: types:")]
    ctx.check("an Android copy with html is offered as text/html and text", line is not None and bool(types) and "text/html" in types[-1] and "text/plain" in types[-1], "; ".join(ctx.lines("clip-get")[-4:]))

    # no echo: the text that came from Wayland did not bounce back as a new Android -> Wayland copy
    ctx.adb.logcat_clear()
    ctx.adb.broadcast("com.termux.wayland.CLIP_GET")
    time.sleep(1.5)
    ctx.check("clipboard unchanged by the round trip", "text=rich-says-hi" in ctx.adb.logcat("-s", "twl-clip"))

    # an image: Android copies a PNG (a content URI), the client is offered image/png and the bytes are a valid PNG
    ctx.adb.broadcast("com.termux.wayland.CLIP_SET_PNG")
    line = ctx.wait_marker("clip-get", "png: ", 10)
    types = [l for l in ctx.lines("clip-get") if l.startswith("clip-get: types:")]
    ctx.check("an Android image copy is offered as image/png with a valid PNG", line is not None and "valid" in line and bool(types) and "image/png" in types[-1], "; ".join(ctx.lines("clip-get")[-4:]))
    # and back: a client copies image/png, Android's clipboard holds an image
    ctx.termux_run("pkill", "clip_client")
    time.sleep(1)
    ctx.termux_run("sh", f"{DEV}/run_clip.sh", "set-png")
    ctx.front()
    ctx.wait_marker("clip-set-png", "set: selection owned", 20)
    time.sleep(2)
    ctx.adb.logcat_clear()
    ctx.adb.broadcast("com.termux.wayland.CLIP_GET_IMAGE")
    time.sleep(1.5)
    got = ctx.adb.logcat("-s", "twl-clip")
    ctx.check("a client's image copy reaches the Android clipboard as a PNG", "image=png" in got and "valid" in got, got.strip().splitlines()[-1] if got.strip() else "no CLIP_GET_IMAGE output")
    ctx.kill_clients("clip_client")


@case("stylus", "input", "a stylus (adb input stylus) reaches a client as zwp_tablet_v2 events: proximity, down, motion, up")
def stylus(ctx):
    ctx.start_compositor()
    ctx.termux_run("sh", f"{DEV}/run_input.sh", "tablet")
    ctx.front()
    ready = ctx.wait_marker("input-tablet", "tablet: ready", 25)
    ctx.check("the tablet client mapped its window", ready is not None, "; ".join(ctx.lines("input-tablet")[-3:]))
    time.sleep(3)
    announced = "\n".join(ctx.lines("input-tablet"))  # the tool is announced when the client binds, before any stylus event
    ctx.adb.logcat_clear()
    ctx.adb.sh("input stylus swipe 300 900 900 1500 600")
    time.sleep(2)
    text = "\n".join(ctx.lines("input-tablet"))
    ctx.check("the tool is announced to the client", "tablet: tool_added" in announced + text, (announced + text)[-300:])
    ctx.check("it enters proximity and touches down", "tablet: proximity_in" in text and "tablet: down" in text, text[-300:])
    ctx.check("motion events arrive while it is down", text.count("tablet: motion") >= 3, text[-300:])
    ctx.check("pressure is reported", "tablet: pressure" in text, text[-300:])
    ctx.check("it lifts again", "tablet: up" in text, text[-300:])
    ctx.kill_clients("input_client")


@case("dnd", "input", "drag and drop between two halves of one client's window, started by a touch drag: enter, drop, the data arrives, the source is told it finished")
def dnd(ctx):
    ctx.start_compositor()
    ctx.termux_run("sh", f"{DEV}/run_input.sh", "dnd")
    ctx.front()
    ready = ctx.wait_marker("input-dnd", "dnd: ready", 25)
    ctx.check("the client mapped its window", ready is not None, "; ".join(ctx.lines("input-dnd")[-3:]))
    time.sleep(3)
    ctx.adb.logcat_clear()
    ctx.adb.sh("input swipe 250 1200 1000 1200 1200")  # a touch drag from the left half to the right half
    time.sleep(3)
    text = "\n".join(ctx.lines("input-dnd"))
    ctx.check("the drag started from the left half", "dnd: started" in text, text[-300:])
    ctx.check("the right half was entered", "dnd: enter" in text, text[-300:])
    ctx.check("the drop arrived with the data", "dnd: drop" in text and "dnd: got dnd-payload" in text, text[-300:])
    ctx.check("the source was told it finished", "dnd: finished" in text, text[-300:])
    ctx.kill_clients("input_client")


@case("multitouch", "input", "real multi-touch (a uinput touch screen): two fingers are two wl_touch points in direct mode; pinch, two-finger scroll and three-finger swipe become pointer events and gestures in trackpad mode")
def multitouch(ctx):
    ctx.start_compositor()
    ctx.adb.broadcast("com.termux.wayland.TOUCH_MODE", mode="direct")
    ctx.termux_run("sh", f"{DEV}/run_input.sh", "touch")
    ctx.front()
    ctx.check("the client mapped its window", ctx.wait_marker("input-touch", "touch: ready", 25) is not None, "; ".join(ctx.lines("input-touch")[-3:]))
    time.sleep(3)

    ctx.adb.sh(f"{DEV}/uimt 2 640 1200 400 0 0 12 20", timeout=30)
    time.sleep(1)
    text = "\n".join(ctx.lines("input-touch"))
    downs = {l.split()[-1] for l in text.splitlines() if "touch: down" in l}
    motions = {l.split()[-1] for l in text.splitlines() if "touch: motion" in l}
    ctx.check("two fingers are two touch points", len(downs) >= 2, text[-300:])
    ctx.check("both of them move and lift", len(motions) >= 2 and text.count("touch: up") >= 2, text[-300:])

    ctx.adb.broadcast("com.termux.wayland.TOUCH_MODE", mode="trackpad")
    time.sleep(2)
    ctx.adb.sh(f"{DEV}/uimt 1 640 1200 0 0 10 10 8", timeout=30)  # one finger moves the pointer onto the client first, like a user would
    time.sleep(1)
    ctx.adb.logcat_clear()
    ctx.adb.sh(f"{DEV}/uimt 2 640 1200 160 12 0 0 20", timeout=30)  # the fingers move apart: a pinch
    time.sleep(1)
    text = "\n".join(ctx.lines("input-touch"))
    ctx.check("a pinch reaches the client as a pinch gesture", "gesture: pinch begin 2" in text and "gesture: pinch update" in text and "gesture: pinch end" in text, text[-300:])
    scales = [float(l.split()[-1]) for l in text.splitlines() if "gesture: pinch update" in l]
    ctx.check("spreading the fingers grows the scale", bool(scales) and scales[-1] > 1.3, str(scales[-3:]))

    ctx.adb.logcat_clear()
    ctx.adb.sh(f"{DEV}/uimt 2 640 1200 200 0 0 25 20", timeout=30)  # two fingers moving together: scroll
    time.sleep(1)
    text = "\n".join(ctx.lines("input-touch"))
    ctx.check("two-finger drag scrolls", text.count("pointer: axis") >= 3, text[-300:])

    # HyperOS / MIUI take three-finger gestures for themselves (screenshot): switch that off for this step and put it back
    sys_gesture = ctx.adb.sh("settings get system enable_three_gesture").strip()
    if sys_gesture == "1":
        ctx.adb.sh("settings put system enable_three_gesture 0")
    try:
        ctx.adb.logcat_clear()
        ctx.adb.sh(f"{DEV}/uimt 3 640 1200 200 0 -15 0 20", timeout=30)  # three fingers sideways: swipe
        time.sleep(1)
    finally:
        if sys_gesture == "1":
            ctx.adb.sh("settings put system enable_three_gesture 1")
    text = "\n".join(ctx.lines("input-touch"))
    ctx.check("three fingers swipe", "gesture: swipe begin 3" in text and "gesture: swipe end" in text, text[-300:])
    ctx.check("the swipe reports its motion (leftwards)", text.count("gesture: swipe update") >= 3 and "gesture: swipe update -" in text, text[-300:])
    ctx.adb.broadcast("com.termux.wayland.TOUCH_MODE", mode="direct")
    ctx.kill_clients("input_client")


@case("xwayland-rootless", "desktop", "rootless Xwayland (xeyes): X windows are windows of the compositor (title bars, focus border), closing one from the compositor ends the X client")
def xwayland_rootless(ctx):
    ctx.need_tool("Xwayland")
    ctx.need_tool("xeyes")
    ctx.start_compositor()
    ctx.termux_run("sh", f"{DEV}/run_xr.sh", "75")
    ctx.front()
    ctx.check("the rootless X server starts", ctx.wait_marker("xr", "xserver socket", 30) is not None, "; ".join(ctx.lines("xr")[-3:]))
    ctx.check("xeyes starts", ctx.wait_marker("xr", "xeyes up", 40) is not None, "; ".join(ctx.lines("xr")[-3:]))
    time.sleep(8)
    img = ctx.shot("rootless")
    w, h = img.size
    white = (0xff, 0xff, 0xff)
    ctx.check("the xeyes window (white eyes) is on screen", near(img, (0, 0, w, h // 2), white, 12, 3) > 1500, "no white eye pixels")
    accent = (0x4a, 0x9e, 0xff)
    ctx.metric("accent_pixels", near(img, (0, 0, w, h), accent, 40, 2))
    ctx.check("the X windows have the compositor's border (focus colour or idle grey)", near(img, (0, 0, w, h), accent, 40, 2) > 150, "no focus border: the window manager did not manage the X windows")
    # pointer input reaches the X client: xeyes' pupils follow the pointer. A mouse click moves the real wl_pointer to a known place: first
    # the bottom left, then the top right of the window's content
    box = shots.window_bbox(img)
    if not ctx.check("the X window can be located", box is not None and box[2] - box[0] < w, f"bbox {box}"):
        return
    bw, bh = box[2] - box[0], box[3] - box[1]
    p1 = (box[0] + bw // 10, box[3] - bh // 10)
    p2 = (box[2] - bw // 10, box[1] + bh // 4)
    ctx.adb.sh(f"input mouse tap {p1[0]} {p1[1]}")
    time.sleep(1.5)
    a = ctx.shot("pointer-1")
    ctx.adb.sh(f"input mouse tap {p2[0]} {p2[1]}")
    time.sleep(1.5)
    b = ctx.shot("pointer-2")
    from PIL import ImageChops, ImageDraw
    diff = ImageChops.difference(a.convert("L"), b.convert("L"))
    for x, y in (p1, p2):  # the drawn cursor itself must not count
        ImageDraw.Draw(diff).rectangle((x - 40, y - 40, x + 80, y + 90), fill=0)
    changed = sum(1 for v in diff.crop(box).getdata() if v > 60)
    ctx.metric("pupil_pixels_changed", changed)
    ctx.check("the X client sees the pointer (the pupils follow it)", changed > 300, f"{changed} pixels changed")
    ctx.check("the X window keeps the focus border while the pointer is over it", near(b, (0, 0, w, h // 2), accent, 40, 2) > 150, "the focus border is gone")
    # close whichever has the focus until xeyes is gone (the compositor sends WM_DELETE_WINDOW)
    for _ in range(2):
        wm(ctx, "window:close")
        if ctx.wait_marker("xr", "xeyes gone", 6) is not None:
            break
        wm(ctx, "window:next")
    ctx.check("closing a window from the compositor ends the X client", ctx.wait_marker("xr", "xeyes gone", 10) is not None, "; ".join(ctx.lines("xr")[-4:]))
    ctx.termux_run("sh", f"{DEV}/run_xr.sh", "stop")


@case("xwayland-keyboard", "desktop", "keyboard input reaches an X client in rootless Xwayland: text typed on the Android keyboard path runs a command in xterm")
def xwayland_keyboard(ctx):
    ctx.need_tool("Xwayland")
    ctx.need_tool("xterm")
    ctx.start_compositor()
    ctx.termux_run("XR_CLIENT=xterm", "sh", f"{DEV}/run_xr.sh", "60")
    ctx.front()
    ctx.check("the rootless X server starts", ctx.wait_marker("xr", "xserver socket", 30) is not None, "; ".join(ctx.lines("xr")[-3:]))
    time.sleep(14)  # the window manager attaches, xterm starts and maps
    img = ctx.shot("xterm")
    w, h = img.size
    accent = (0x4a, 0x9e, 0xff)
    ctx.check("the xterm window is managed and focused (title bar and focus border)", near(img, (0, 0, w, h // 2), accent, 40, 2) > 150, "no focus border")
    ctx.adb.logcat_clear()
    ctx.adb.text("/system/bin/log -t xrtype typed-in-xterm")
    ctx.adb.key(66)
    time.sleep(3)
    got = ctx.adb.logcat("-s", "xrtype")
    ctx.check("the typed command ran inside xterm (the X client got the key events)", "typed-in-xterm" in got, got.strip()[-200:] or "no line with tag xrtype")
    ctx.termux_run("sh", f"{DEV}/run_xr.sh", "stop")


@case("stress-cycles", "lifecycle", "the app is killed and restarted (stale socket), then 8 background/foreground cycles and 6 rotations: a client keeps rendering and typing works")
def stress_cycles(ctx):
    ctx.need_tool("foot")
    ctx.start_compositor()
    ctx.termux_run("sh", f"{DEV}/run_app.sh", "foot", "foot")
    ctx.wait_marker("foot", "started", 20)
    ctx.front()
    time.sleep(4)
    # the app process is killed (a crash, or the user swiping it away): the socket file stays behind, the client loses its connection
    ctx.adb.force_stop(adblib.APP)
    time.sleep(2)
    ctx.termux_run("pkill", "foot")
    ctx.adb.start(adblib.APP_ACTIVITY)
    time.sleep(4)
    ctx.adb.logcat_clear()
    ctx.termux_run("sh", f"{DEV}/run_app.sh", "foot", "foot")
    ctx.check("after a kill and restart a new client connects", ctx.wait_marker("foot", "started", 20) is not None, "; ".join(ctx.lines("foot")[-3:]))
    ctx.front()
    time.sleep(4)
    ctx.fullscreen()
    bg = shots.dominant_color(ctx.shot("restarted"))
    ctx.check("and its window is drawn", shots.text_bbox(ctx.shot("restarted-2"), (0, 0, 700, 80), bg) is not None, "no prompt after the restart")

    for i in range(8):
        ctx.adb.home()
        time.sleep(1.5)
        ctx.front()
        time.sleep(1.5)
    ctx.check("foot survived 8 background/foreground cycles", ctx.wait_marker("foot", "exit", 0.1) is None, "foot exited")
    ctx.adb.text("echo after cycles")
    ctx.adb.key(66)
    time.sleep(1.5)
    ctx.check("typing still reaches it", shots.text_bbox(ctx.shot("after-cycles"), (0, 0, 700, 400), bg) is not None, "no text")

    for i in range(3):
        ctx.adb.setting("user_rotation", "1")
        time.sleep(3)
        ctx.adb.setting("user_rotation", "0")
        time.sleep(3)
    ctx.adb.text("echo after rotations")
    ctx.adb.key(66)
    time.sleep(1.5)
    img = ctx.shot("after-rotations")
    ctx.check("after 6 rotations the window is portrait, drawn and takes input", img.size[0] < img.size[1] and shots.text_bbox(img, (0, 0, 700, 600), bg) is not None, f"size {img.size}")
    ctx.check("foot is still running", ctx.wait_marker("foot", "exit", 0.1) is None, "foot exited")
    ctx.kill_clients("foot")


def cpu_ticks(ctx, pid):
    """utime + stime (clock ticks) of a process, summed over its threads' process line in /proc/<pid>/stat."""
    out = ctx.adb.sh(f"cat /proc/{pid}/stat").split()
    return int(out[13]) + int(out[14]) if len(out) > 15 else None


@case("idle-power", "lifecycle", "an idle desktop (a terminal showing a prompt) costs almost no CPU: the compositor does not redraw or wake up while nothing changes")
def idle_power(ctx):
    ctx.need_tool("foot")
    ctx.start_compositor()
    ctx.termux_run("sh", f"{DEV}/run_app.sh", "foot", "foot")
    ctx.wait_marker("foot", "started", 20)
    ctx.front()
    time.sleep(8)
    pids = ctx.adb.pidof(adblib.APP)
    ctx.check("the app process is found", bool(pids), "no pid")
    if not pids:
        return
    pid = pids[0]
    t0 = cpu_ticks(ctx, pid)
    time.sleep(30)
    t1 = cpu_ticks(ctx, pid)
    if t0 is None or t1 is None:
        ctx.check("CPU time can be read", False, f"{t0} {t1}")
        return
    ticks = t1 - t0  # 100 ticks = 1 s of one core
    ctx.metric("idle_cpu_ticks_30s", ticks)
    ctx.metric("idle_cpu_percent", round(ticks / 30.0, 2))
    ctx.check("idle CPU use is under 2 % of one core", ticks / 30.0 < 2.0, f"{ticks / 30.0:.1f} %", "warn")
    ctx.check("idle CPU use is under 5 % of one core", ticks / 30.0 < 5.0, f"{ticks / 30.0:.1f} %")
    ctx.kill_clients("foot")


@case("touch-move", "windows", "a finger drags a floating window by its title bar (compositor bar for foot, the window's own header for a GTK terminal)")
def touch_move(ctx):
    ctx.need_tool("foot")
    ctx.start_compositor()
    ctx.adb.broadcast("com.termux.wayland.TOUCH_MODE", mode="direct")
    # a fixed small size: at the automatic scale the default window is as wide as the screen
    ctx.termux_run("sh", f"{DEV}/run_app.sh", "foot", "foot", "--window-size-chars=40x20")
    ctx.wait_marker("foot", "started", 20)
    ctx.front()
    time.sleep(5)
    a = ctx.shot("before")
    w, h = a.size
    bb = shots.window_bbox(a)
    if not ctx.check("the floating window is on screen", bb is not None and bb[2] - bb[0] < w, f"bbox {bb}"):
        return
    # the compositor's title bar is the top strip of the window; a third in from the left is clear of its buttons
    x, y = bb[0] + (bb[2] - bb[0]) // 3, bb[1] + 20
    ctx.adb.sh(f"input swipe {x} {y} {x + 250} {y + 500} 700")
    time.sleep(2)
    b = ctx.shot("after")
    diff = ImageChops.difference(a.convert("L"), b.convert("L"))
    changed = sum(1 for v in diff.getdata() if v > 40)
    ctx.metric("pixels_changed", changed)
    ctx.check("a finger on the title bar moves the window", changed > 20000, f"{changed} pixels changed")
    ctx.kill_clients("foot")
