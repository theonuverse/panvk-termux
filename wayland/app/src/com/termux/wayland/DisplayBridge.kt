package com.termux.wayland

import android.content.Context
import android.os.Handler
import android.os.Looper
import android.os.VibrationEffect
import android.os.VibratorManager
import android.view.WindowManager

/** What Wayland clients ask of the display: keep the screen on (idle inhibit) and ring the system bell. Called from the compositor thread. */
object DisplayBridge {
    private val main = Handler(Looper.getMainLooper())
    @Volatile var activity: MainActivity? = null
    @Volatile private var inhibited = false

    /** The screen stays on while the user has asked for it (setting, default on) or a client inhibits idling. */
    fun keepScreenOn(context: Context): Boolean =
        inhibited || context.getSharedPreferences("settings", Context.MODE_PRIVATE).getBoolean("keep_screen_on", true)

    /** Called from the compositor thread (JNI): the bare desktop was right-clicked at (x, y) pixels. */
    @JvmStatic
    fun onDesktopMenu(x: Float, y: Float) {
        main.post { activity?.showDesktopMenu(x, y) }
    }

    @JvmStatic
    fun onIdleInhibit(on: Boolean) {
        inhibited = on
        main.post { activity?.applyKeepScreenOn() }
    }

    @JvmStatic
    fun onBell() {
        val a = activity ?: return
        main.post { a.getSystemService(VibratorManager::class.java).defaultVibrator.vibrate(VibrationEffect.createOneShot(30, VibrationEffect.DEFAULT_AMPLITUDE)) }
    }

    fun apply(a: MainActivity) {
        if (keepScreenOn(a)) a.window.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON) else a.window.clearFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
    }
}
