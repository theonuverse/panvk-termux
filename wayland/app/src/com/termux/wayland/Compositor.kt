package com.termux.wayland

import android.content.Context
import android.view.WindowManager
import kotlin.math.roundToInt

/** Starts the compositor thread (idempotent: the service and the activity may both call it, in either order). */
object Compositor {
    /** Termux's $PREFIX/tmp: clients run with XDG_RUNTIME_DIR=$PREFIX/tmp WAYLAND_DISPLAY=wayland-0. */
    const val SOCKET = "/data/data/com.termux/files/usr/tmp/wayland-0"

    /** Integer output scale from the display density: the logical size clients see is the pixel size divided by it. */
    fun scale(context: Context): Int = (context.resources.displayMetrics.density / 1.5f).roundToInt().coerceIn(1, 3)

    fun start(context: Context): Boolean {
        val bounds = context.getSystemService(WindowManager::class.java).currentWindowMetrics.bounds
        return Native.start(SOCKET, bounds.width(), bounds.height(), scale(context))
    }
}
