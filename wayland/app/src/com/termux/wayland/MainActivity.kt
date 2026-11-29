package com.termux.wayland

import android.app.Activity
import android.os.Bundle
import android.view.KeyEvent
import android.view.MotionEvent
import android.view.SurfaceHolder
import android.view.SurfaceView
import android.view.View
import android.view.WindowManager
import kotlin.math.roundToInt

/** Full-screen SurfaceView that hosts the compositor (Rust) and forwards input to it. */
class MainActivity : Activity(), SurfaceHolder.Callback {
    private var buttons = 0

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        window.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
        // draw into the camera cutout area too (otherwise a black strip stays at the top)
        window.attributes = window.attributes.also { it.layoutInDisplayCutoutMode = WindowManager.LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_ALWAYS }
        val view = SurfaceView(this)
        view.holder.addCallback(this)
        view.setOnTouchListener { _, e -> onTouch(e); true }
        view.setOnGenericMotionListener { _, e -> onGenericMotion(e) }
        setContentView(view)
        view.requestFocus()
    }

    @Suppress("DEPRECATION")
    override fun onWindowFocusChanged(hasFocus: Boolean) {
        super.onWindowFocusChanged(hasFocus)
        if (hasFocus) window.decorView.systemUiVisibility = (View.SYSTEM_UI_FLAG_IMMERSIVE_STICKY
            or View.SYSTEM_UI_FLAG_FULLSCREEN or View.SYSTEM_UI_FLAG_HIDE_NAVIGATION
            or View.SYSTEM_UI_FLAG_LAYOUT_STABLE or View.SYSTEM_UI_FLAG_LAYOUT_FULLSCREEN
            or View.SYSTEM_UI_FLAG_LAYOUT_HIDE_NAVIGATION)
    }

    override fun surfaceCreated(holder: SurfaceHolder) {}

    override fun surfaceChanged(holder: SurfaceHolder, format: Int, width: Int, height: Int) {
        val scale = (resources.displayMetrics.density / 1.5f).roundToInt().coerceIn(1, 3)
        if (!Native.start(SOCKET, width, height, scale)) return
        Native.windowChanged(holder.surface, width, height, scale)
    }

    override fun surfaceDestroyed(holder: SurfaceHolder) = Native.windowLost()

    override fun dispatchKeyEvent(e: KeyEvent): Boolean {
        when (e.keyCode) {
            KeyEvent.KEYCODE_BACK, KeyEvent.KEYCODE_HOME, KeyEvent.KEYCODE_VOLUME_UP,
            KeyEvent.KEYCODE_VOLUME_DOWN, KeyEvent.KEYCODE_POWER -> return super.dispatchKeyEvent(e)
        }
        if (e.action == KeyEvent.ACTION_DOWN || e.action == KeyEvent.ACTION_UP) {
            Native.key(e.keyCode, e.action == KeyEvent.ACTION_DOWN)
        }
        return true
    }

    private fun onTouch(e: MotionEvent) {
        if (e.getToolType(0) == MotionEvent.TOOL_TYPE_MOUSE) return mouse(e)
        when (e.actionMasked) {
            MotionEvent.ACTION_DOWN, MotionEvent.ACTION_POINTER_DOWN -> touch(0, e, e.actionIndex)
            MotionEvent.ACTION_MOVE -> for (i in 0 until e.pointerCount) touch(1, e, i)
            MotionEvent.ACTION_UP, MotionEvent.ACTION_POINTER_UP -> touch(2, e, e.actionIndex)
            MotionEvent.ACTION_CANCEL -> for (i in 0 until e.pointerCount) touch(2, e, i)
        }
    }

    private fun touch(action: Int, e: MotionEvent, i: Int) = Native.touch(action, e.getPointerId(i), e.getX(i), e.getY(i))

    private fun mouse(e: MotionEvent) {
        Native.pointerMotion(e.x, e.y)
        // MotionEvent reports the set of pressed buttons; send the bits that changed
        val changed = buttons xor e.buttonState
        for (bit in intArrayOf(MotionEvent.BUTTON_PRIMARY, MotionEvent.BUTTON_SECONDARY, MotionEvent.BUTTON_TERTIARY)) {
            if (changed and bit != 0) Native.pointerButton(bit, e.buttonState and bit != 0)
        }
        buttons = e.buttonState
    }

    private fun onGenericMotion(e: MotionEvent): Boolean {
        when (e.actionMasked) {
            MotionEvent.ACTION_HOVER_MOVE -> Native.pointerMotion(e.x, e.y)
            // Android scrolls up for positive AXIS_VSCROLL, Wayland scrolls down for positive values
            MotionEvent.ACTION_SCROLL -> Native.pointerAxis(e.getAxisValue(MotionEvent.AXIS_HSCROLL) * 10f, -e.getAxisValue(MotionEvent.AXIS_VSCROLL) * 10f)
            else -> return false
        }
        return true
    }

    companion object {
        /** Termux's $PREFIX/tmp: clients run with XDG_RUNTIME_DIR=$PREFIX/tmp WAYLAND_DISPLAY=wayland-0. */
        const val SOCKET = "/data/data/com.termux/files/usr/tmp/wayland-0"
    }
}
