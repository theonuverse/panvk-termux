package com.termux.wayland

import android.content.Context
import android.view.WindowManager

/** Starts the compositor thread (idempotent: the service and the activity may both call it, in either order). */
object Compositor {
    /** Termux's $PREFIX/tmp: clients run with XDG_RUNTIME_DIR=$PREFIX/tmp WAYLAND_DISPLAY=wayland-0. */
    const val SOCKET = "/data/data/com.termux/files/usr/tmp/wayland-0"

    private var appContext: Context? = null

    /**
     * Output scale in 120ths (wp_fractional_scale): a scale a client chose (wlr-randr) and Android remembered, else display density / 1.5
     * in steps of 1/8, between 1.0 and 3.0. The logical size clients see is the pixel size divided by it.
     */
    fun scale(context: Context): Int {
        TwlConfig.scale120()?.let { return it }   // the config names a percentage
        val chosen = context.getSharedPreferences("settings", Context.MODE_PRIVATE).getInt("scale120", 0)
        if (chosen in 120..480) return chosen
        return Math.round(context.resources.displayMetrics.density / 1.5f * 8).coerceIn(8, 24) * 15
    }

    /** Called from the compositor thread (JNI) when a client changed the scale: remembered for the next start and window change. */
    @JvmStatic
    fun saveScale(scale120: Int) {
        appContext?.getSharedPreferences("settings", Context.MODE_PRIVATE)?.edit()?.putInt("scale120", scale120)?.apply()
    }

    fun start(context: Context): Boolean {
        TwlConfigAndroid.init(context)
        appContext = context.applicationContext
        val bounds = context.getSystemService(WindowManager::class.java).currentWindowMetrics.bounds
        return Native.start(SOCKET, bounds.width(), bounds.height(), scale(context))
    }
}
