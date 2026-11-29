"""Rules over `adb logcat -d` output: what must not be in the logs after a case, and the compositor's per-second stats."""
import re
from dataclasses import dataclass

LINE = re.compile(r"^\d\d-\d\d \d\d:\d\d:\d\d\.\d+\s+(\d+)\s+(\d+)\s+([VDIWEF])\s+(.*?)\s*: (.*)$")
CLIENTS = ("vkmark", "vkcube", "foot", "xfce4-terminal", "mousepad", "phone_client", "wayland-info")

# known noise from the system, not from us
ALLOW = [
    re.compile(r"mali_gralloc"),
    re.compile(r"chatty"),
]


@dataclass
class Finding:
    level: str  # "fail" | "warn"
    text: str


def parse(text):
    for raw in text.splitlines():
        m = LINE.match(raw)
        if m:
            yield {"pid": int(m[1]), "tid": int(m[2]), "prio": m[3], "tag": m[4], "msg": m[5], "raw": raw}


def check(text):
    """Findings for one case's logcat. Fails on: a crash of the compositor app or of a client, error lines of the compositor
    (tag twl), error lines of the driver (MESA / panvk). Warns on slow imports."""
    out = []
    for e in parse(text):
        raw, tag, msg, prio = e["raw"], e["tag"], e["msg"], e["prio"]
        if any(a.search(raw) for a in ALLOW):
            continue
        if "FATAL EXCEPTION" in msg or (tag == "AndroidRuntime" and prio == "E" and "com.termux.wayland" in raw):
            out.append(Finding("fail", f"java crash: {raw.strip()[:160]}"))
        elif tag == "DEBUG" and ("Fatal signal" in msg or "*** ***" in msg):
            out.append(Finding("fail", f"native crash: {raw.strip()[:160]}"))
        elif "Fatal signal" in msg and any(c in raw for c in CLIENTS):
            out.append(Finding("fail", f"client crash: {raw.strip()[:160]}"))
        elif tag.startswith("twl") and (prio in "EF" or "panicked" in msg):
            out.append(Finding("fail", f"compositor: {msg[:160]}"))
        elif tag in ("MESA", "panvk") and prio in "EF":
            out.append(Finding("fail", f"driver: {msg[:160]}"))
    for s in parse_stats(text):
        if s["imports"] and s["import_us"] > 1000:
            out.append(Finding("warn", f"slow dma-buf import: {s['import_us']} us average"))
            break
    return out


STATS = re.compile(
    r"stats/s: commits (\d+) frames (\d+) busy (\d+) skipped (\d+) ticks (\d+) imports (\d+) \(avg (\d+) us\) cb_done (\d+) released (\d+)"
)


def parse_stats(text):
    """The compositor's once-a-second counters (logcat tag twl)."""
    rows = []
    for m in STATS.finditer(text):
        c, f, b, s, t, i, us, cb, r = map(int, m.groups())
        rows.append({"commits": c, "frames": f, "busy": b, "skipped": s, "ticks": t, "imports": i, "import_us": us, "cb_done": cb, "released": r})
    return rows


def steady(rows):
    """Seconds in the middle of a run (drop the first and last), where the frame rate has settled."""
    return rows[2:-2] if len(rows) > 5 else rows
