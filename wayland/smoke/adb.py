"""adb and Termux helpers for the smoke runner.

Everything user specific comes from the environment, nothing is hard coded:
  ADB               path of adb (default: "adb" from PATH)
  SMOKE_STAGE_WIN   folder visible to a *Windows* adb.exe (e.g. C:\\Users\\me\\smoke), used when running under WSL
  SMOKE_STAGE_WSL   the same folder as seen from WSL (e.g. /mnt/c/Users/me/smoke)
"""
import shlex
import os
import re
import shutil
import subprocess
import time

TERMUX = "com.termux"
APP = "com.termux.wayland"
TERMUX_ACTIVITY = f"{TERMUX}/.app.TermuxActivity"
APP_ACTIVITY = f"{APP}/.MainActivity"
DEVICE_DIR = "/data/local/tmp"


class AdbError(RuntimeError):
    pass


class Adb:
    def __init__(self, adb=None, stage_win=None, stage_wsl=None):
        self.adb = adb or os.environ.get("ADB") or shutil.which("adb") or shutil.which("adb.exe")
        if not self.adb:
            raise AdbError("adb not found: put it in PATH or set ADB")
        self.stage_win = stage_win or os.environ.get("SMOKE_STAGE_WIN")
        self.stage_wsl = stage_wsl or os.environ.get("SMOKE_STAGE_WSL")
        self.windows_adb = self.adb.lower().endswith(".exe")
        if self.windows_adb and not (self.stage_win and self.stage_wsl):
            raise AdbError("a Windows adb.exe cannot read WSL paths: set SMOKE_STAGE_WIN and SMOKE_STAGE_WSL (a folder both can see)")

    # ---- raw ---------------------------------------------------------------------------------
    def run(self, *args, timeout=60, binary=False, check=True):
        p = subprocess.run([self.adb, *args], capture_output=True, timeout=timeout)
        if check and p.returncode != 0:
            raise AdbError(f"adb {' '.join(args)} failed: {p.stderr.decode(errors='replace').strip()}")
        return p.stdout if binary else p.stdout.decode(errors="replace").replace("\r", "")

    def sh(self, cmd, timeout=60, check=False):
        return self.run("shell", cmd, timeout=timeout, check=check).strip()

    # ---- device state ------------------------------------------------------------------------
    def devices(self):
        out = self.run("devices")
        return [l.split()[0] for l in out.splitlines()[1:] if l.strip().endswith("device")]

    def getprop(self, name):
        return self.sh(f"getprop {name}")

    def setting(self, name, value=None):
        if value is None:
            return self.sh(f"settings get system {name}")
        self.sh(f"settings put system {name} {value}")

    def pidof(self, name):
        return self.sh(f"pidof {name}").split()

    def screen_ready(self):
        """(awake, unlocked)"""
        power = self.sh("dumpsys power | grep -m1 mWakefulness=")
        window = self.sh("dumpsys window | grep -m1 -E 'mDreamingLockscreen|isStatusBarKeyguard|KeyguardShowing'")
        awake = "Awake" in power
        locked = bool(re.search(r"(mDreamingLockscreen|isStatusBarKeyguard|KeyguardShowing)=?(true)", window))
        return awake, not locked

    def wake(self):
        self.sh("input keyevent KEYCODE_WAKEUP")

    # ---- files -------------------------------------------------------------------------------
    def push(self, local, remote, mode="755"):
        if self.windows_adb:
            os.makedirs(self.stage_wsl, exist_ok=True)
            name = os.path.basename(local)
            shutil.copyfile(local, os.path.join(self.stage_wsl, name))
            src = self.stage_win.rstrip("\\/") + "\\" + name
        else:
            src = local
        self.run("push", src, remote, timeout=120)
        self.sh(f"chmod {mode} {remote}")

    def sha256(self, remote):
        out = self.sh(f"sha256sum {remote} 2>/dev/null")
        return out.split()[0] if out else ""

    # ---- UI ----------------------------------------------------------------------------------
    def start(self, component):
        self.sh(f"am start -n {component}")

    def home(self):
        """The HOME key: the compositor app goes to the background (its surface is destroyed)."""
        self.key(3)

    def service_state(self, pkg=APP):
        """{'running': bool, 'foreground': bool, 'types': str} of the app's foreground service."""
        out = self.sh(f"dumpsys activity services {pkg}")
        m = re.search(r"isForeground=(true|false).*?types=(0x[0-9a-f]+)", out)
        return {"running": "ServiceRecord" in out, "foreground": bool(m and m[1] == "true"), "types": m[2] if m else ""}

    def has_notification(self, pkg=APP):
        """Is there an active notification of `pkg`? (`dumpsys notification` also lists removed ones in an archive section.)"""
        out = self.run("shell", "dumpsys notification --noredact", timeout=60, check=False)
        active = out.split("Notification List:", 1)[-1]
        for marker in ("Archived notifications", "mArchive"):
            active = active.split(marker, 1)[0]
        return f"pkg={pkg}" in active

    def broadcast(self, action, pkg=APP, **extras):
        """am broadcast to one package (the app's DebugReceiver needs the adb shell's DUMP permission)."""
        ex = " ".join(f"--ei {k} {v}" if isinstance(v, int) else f"--es {k} {shlex.quote(str(v))}" for k, v in extras.items())
        return self.sh(f"am broadcast -a {action} -p {pkg} {ex}")

    def force_stop(self, pkg):
        self.sh(f"am force-stop {pkg}")

    def screencap(self):
        return self.run("exec-out", "screencap", "-p", binary=True, timeout=30)

    def text(self, s):
        """`input text` for plain words: spaces become %s; characters the shell would interpret are refused."""
        if re.search(r"""[;&|<>()$`"'\\*?\[\]{}!~#]""", s):
            raise AdbError(f"refusing to type shell-special characters: {s!r}")
        self.sh("input text '" + s.replace(" ", "%s") + "'")

    def key(self, code):
        self.sh(f"input keyevent {code}")

    # ---- logcat ------------------------------------------------------------------------------
    def logcat_clear(self):
        self.run("logcat", "-c", check=False)

    def logcat(self, *filters):
        return self.run("logcat", "-d", *filters, timeout=60, check=False)

    def smoke_lines(self):
        """Lines the device scripts logged with the tag 'smoke' (message part only)."""
        out = self.logcat("-s", "smoke")
        return [re.sub(r"^.*? smoke *: ", "", l) for l in out.splitlines() if " smoke " in l or " smoke:" in l]

    def threads(self, pid):
        return self.sh(f"top -H -b -n 1 -p {pid} 2>/dev/null | tail -n +7 | cut -c1-100")


class Termux:
    """Types one command line into Termux. Anything complicated lives in a script in /data/local/tmp."""

    def __init__(self, adb):
        self.adb = adb

    def run(self, *tokens):
        line = " ".join(tokens)
        self.adb.start(TERMUX_ACTIVITY)
        time.sleep(1.5)
        self.adb.text("clear")
        self.adb.key(66)
        self.adb.text(line)
        self.adb.key(66)
