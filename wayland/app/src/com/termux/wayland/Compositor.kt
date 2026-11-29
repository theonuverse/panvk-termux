package com.termux.wayland

import android.content.Context
import android.view.WindowManager

/** Starts the compositor thread (idempotent: the service and the activity may both call it, in either order). */
object Compositor {
    /** Termux's $PREFIX/tmp: clients run with XDG_RUNTIME_DIR=$PREFIX/tmp WAYLAND_DISPLAY=wayland-0. */
    const val SOCKET = "/data/data/com.termux/files/usr/tmp/wayland-0"

    /** Output scale in 120ths (wp_fractional_scale): display density / 1.5, in steps of 1/8, between 1.0 and 3.0. The logical size clients see is the pixel size divided by it. */
    fun scale(context: Context): Int = (Math.round(context.resources.displayMetrics.density / 1.5f * 8).coerceIn(8, 24) * 15)

    fun start(context: Context): Boolean {
        val bounds = context.getSystemService(WindowManager::class.java).currentWindowMetrics.bounds
        return Native.start(SOCKET, bounds.width(), bounds.height(), scale(context))
    }
}
