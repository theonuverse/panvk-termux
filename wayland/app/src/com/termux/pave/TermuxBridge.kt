package com.termux.pave

import android.content.Context
import android.content.Intent
import android.util.Log

/**
 * Starts things in Termux. The app cannot run Termux's binaries itself (Android blocks exec from app data), so it asks Termux's RunCommandService,
 * which works because the app shares Termux's user id. Termux must allow it: `allow-external-apps=true` in ~/.termux/termux.properties
 * (the installer sets it).
 */
object TermuxBridge {
    private const val HOME = "/data/data/com.termux/files/home"
    private const val DIR = "/data/data/com.termux/files/usr/bin/"
    /** `pave`, or `termux-wayland` from before the rename */
    private val BIN get() = DIR + (if (java.io.File(DIR + "pave").exists()) "pave" else "termux-wayland")

    /** Runs `pave <args>` in the background in Termux. Returns false when Termux refuses or the command is not installed. */
    fun run(context: Context, vararg args: String): Boolean {
        if (!java.io.File(BIN).exists()) {
            Log.i("twl", "pave is not installed in Termux: no autostart")
            return false
        }
        val i = Intent("com.termux.RUN_COMMAND")
            .setClassName("com.termux", "com.termux.app.RunCommandService")
            .putExtra("com.termux.RUN_COMMAND_PATH", BIN)
            .putExtra("com.termux.RUN_COMMAND_ARGUMENTS", arrayOf(*args))
            .putExtra("com.termux.RUN_COMMAND_WORKDIR", HOME)
            .putExtra("com.termux.RUN_COMMAND_BACKGROUND", true)
        return try {
            context.startService(i) != null
        } catch (e: Exception) {
            Log.w("twl", "Termux refused the command: $e")
            false
        }
    }

    /** The configured desktop session starts by itself when the compositor does (config: autostart=on). */
    fun autostart(context: Context) {
        if (TwlConfig.on("autostart")) {
            Log.i("twl", "autostart: asking Termux to start the session")
            run(context, "autostart")
        }
    }
}
