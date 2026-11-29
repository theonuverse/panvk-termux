package com.termux.wayland

import android.Manifest
import android.app.Activity
import android.content.Intent
import android.os.Bundle
import android.view.InputDevice
import android.view.KeyEvent
import android.view.MotionEvent
import android.view.SurfaceHolder
import android.view.View
import android.view.WindowInsets
import android.view.WindowManager
import android.widget.FrameLayout

/** Full-screen SurfaceView that shows the compositor (Rust) and forwards input to it; the soft keyboard is toggled with a three-finger tap. */
class MainActivity : Activity(), SurfaceHolder.Callback {
    private var buttons = 0
    private lateinit var view: ImeSurfaceView

    // three-finger tap = toggle the soft keyboard
    private var tapStart = 0L
    private var tapArmed = false
    private var tapSuppress = false
    private var tapX = 0f
    private var tapY = 0f

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        // the compositor lives in a foreground service; this activity only shows it
        if (checkSelfPermission(Manifest.permission.POST_NOTIFICATIONS) != android.content.pm.PackageManager.PERMISSION_GRANTED) {
            requestPermissions(arrayOf(Manifest.permission.POST_NOTIFICATIONS), 1)
        }
        startForegroundService(Intent(this, CompositorService::class.java))
        ClipboardBridge.init(this)
        DisplayBridge.activity = this
        applyKeepScreenOn()
        // draw into the camera cutout area too (otherwise a black strip stays at the top)
        window.attributes = window.attributes.also { it.layoutInDisplayCutoutMode = WindowManager.LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_ALWAYS }
        view = ImeSurfaceView(this)
        view.holder.addCallback(this)
        view.setOnTouchListener { _, e -> onTouch(e); true }
        view.setOnGenericMotionListener { _, e -> onGenericMotion(e) }
        view.setOnCapturedPointerListener { _, e -> onCaptured(e) }
        ImeBridge.view = view
        // the soft keyboard shrinks the compositor's window instead of covering it: the output follows (apps reflow)
        window.setDecorFitsSystemWindows(false)
        val container = FrameLayout(this)
        container.addView(view, FrameLayout.LayoutParams(FrameLayout.LayoutParams.MATCH_PARENT, FrameLayout.LayoutParams.MATCH_PARENT))
        container.setOnApplyWindowInsetsListener { _, insets ->
            val lp = view.layoutParams as FrameLayout.LayoutParams
            lp.bottomMargin = insets.getInsets(WindowInsets.Type.ime()).bottom
            view.layoutParams = lp
            insets
        }
        setContentView(container)
        view.requestFocus()
        if (intent?.action == ACTION_TOGGLE_KEYBOARD) view.post { view.toggleKeyboard() }
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        if (intent.action == ACTION_TOGGLE_KEYBOARD) view.toggleKeyboard()
        if (intent.action == ACTION_CYCLE_MODE) cycleWindowMode()
    }

    /** Full -> floating -> tiling -> full (the notification's Windows button); the choice is remembered. */
    fun cycleWindowMode() {
        val prefs = getSharedPreferences("settings", MODE_PRIVATE)
        val next = when (prefs.getString("wm_mode", "full")) { "full" -> "floating"; "floating" -> "tiling"; else -> "full" }
        prefs.edit().putString("wm_mode", next).apply()
        Native.wm("mode:$next")
    }

    fun applyKeepScreenOn() = DisplayBridge.apply(this)

    override fun onDestroy() {
        if (DisplayBridge.activity === this) DisplayBridge.activity = null
        if (ImeBridge.view === view) ImeBridge.view = null
        super.onDestroy()
    }

    @Suppress("DEPRECATION")
    override fun onWindowFocusChanged(hasFocus: Boolean) {
        super.onWindowFocusChanged(hasFocus)
        if (hasFocus) view.applyCapture()
        if (hasFocus) ClipboardBridge.pushToWayland() // only the focused app may read the clipboard
        if (hasFocus) window.decorView.systemUiVisibility = (View.SYSTEM_UI_FLAG_IMMERSIVE_STICKY
            or View.SYSTEM_UI_FLAG_FULLSCREEN or View.SYSTEM_UI_FLAG_HIDE_NAVIGATION
            or View.SYSTEM_UI_FLAG_LAYOUT_STABLE or View.SYSTEM_UI_FLAG_LAYOUT_FULLSCREEN
            or View.SYSTEM_UI_FLAG_LAYOUT_HIDE_NAVIGATION)
    }

    override fun surfaceCreated(holder: SurfaceHolder) {}

    override fun surfaceChanged(holder: SurfaceHolder, format: Int, width: Int, height: Int) {
        // idempotent: normally the service already started the compositor
        if (!Compositor.start(this)) return
        Native.refreshRate(Math.round(display.refreshRate * 1000f))
        Layouts.apply(this)
        Native.wm("mode:" + getSharedPreferences("settings", MODE_PRIVATE).getString("wm_mode", "full"))
        Native.windowChanged(holder.surface, width, height, Compositor.scale(this))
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

    /** Three fingers down and up again within 400 ms without moving: toggle the keyboard. Returns true while the gesture owns the touches. */
    private fun threeFingerTap(e: MotionEvent): Boolean {
        when (e.actionMasked) {
            MotionEvent.ACTION_POINTER_DOWN -> {
                if (e.pointerCount == 3) {
                    tapStart = e.eventTime
                    tapArmed = true
                    tapSuppress = true
                    tapX = (0 until 3).map { e.getX(it) }.average().toFloat()
                    tapY = (0 until 3).map { e.getY(it) }.average().toFloat()
                    // the first two fingers were forwarded as touches already: cancel them
                    for (i in 0 until 3) Native.touch(2, e.getPointerId(i), e.getX(i), e.getY(i))
                } else if (e.pointerCount > 3) tapArmed = false
            }
            MotionEvent.ACTION_MOVE -> if (tapArmed && e.pointerCount >= 3) {
                val x = (0 until e.pointerCount).map { e.getX(it) }.average().toFloat()
                val y = (0 until e.pointerCount).map { e.getY(it) }.average().toFloat()
                if (Math.hypot((x - tapX).toDouble(), (y - tapY).toDouble()) > 40 * resources.displayMetrics.density) tapArmed = false
            }
            MotionEvent.ACTION_POINTER_UP, MotionEvent.ACTION_UP -> {
                if (tapArmed && e.eventTime - tapStart < 400) view.toggleKeyboard()
                tapArmed = false
                if (e.actionMasked == MotionEvent.ACTION_UP) tapSuppress = false
            }
            MotionEvent.ACTION_CANCEL -> { tapArmed = false; tapSuppress = false }
        }
        return tapSuppress
    }

    private fun onTouch(e: MotionEvent) {
        if (e.getToolType(0) == MotionEvent.TOOL_TYPE_FINGER || e.getToolType(0) == MotionEvent.TOOL_TYPE_STYLUS) showCursor(false)
        if (e.getToolType(0) != MotionEvent.TOOL_TYPE_MOUSE && threeFingerTap(e)) return
        if (e.getToolType(0) == MotionEvent.TOOL_TYPE_MOUSE) return mouse(e)
        when (e.actionMasked) {
            MotionEvent.ACTION_DOWN, MotionEvent.ACTION_POINTER_DOWN -> touch(0, e, e.actionIndex)
            MotionEvent.ACTION_MOVE -> for (i in 0 until e.pointerCount) touch(1, e, i)
            MotionEvent.ACTION_UP, MotionEvent.ACTION_POINTER_UP -> touch(2, e, e.actionIndex)
            MotionEvent.ACTION_CANCEL -> for (i in 0 until e.pointerCount) touch(2, e, i)
        }
    }

    private fun touch(action: Int, e: MotionEvent, i: Int) = Native.touch(action, e.getPointerId(i), e.getX(i), e.getY(i))

    private var cursorShown = false
    /** The compositor draws a pointer while a mouse is the last device used, not after a finger touched the screen. */
    private fun showCursor(on: Boolean) {
        if (on != cursorShown) {
            cursorShown = on
            Native.showCursor(on)
        }
    }

    private fun mouse(e: MotionEvent) {
        showCursor(true)
        Native.pointerMotion(e.x, e.y)
        buttons(e)
    }

    /** Captured pointer (a Wayland client locked it): x/y are deltas, unbounded by the screen edges. */
    private fun onCaptured(e: MotionEvent): Boolean {
        when (e.actionMasked) {
            MotionEvent.ACTION_MOVE -> if (e.source and InputDevice.SOURCE_MOUSE_RELATIVE == InputDevice.SOURCE_MOUSE_RELATIVE) {
                // Android batches captured motion: every historical sample is a delta too, so all of them are summed
                var dx = e.x
                var dy = e.y
                for (i in 0 until e.historySize) { dx += e.getHistoricalX(i); dy += e.getHistoricalY(i) }
                Native.pointerRelative(dx, dy)
            }
            MotionEvent.ACTION_DOWN, MotionEvent.ACTION_UP, MotionEvent.ACTION_BUTTON_PRESS, MotionEvent.ACTION_BUTTON_RELEASE -> buttons(e)
            MotionEvent.ACTION_SCROLL -> Native.pointerAxis(e.getAxisValue(MotionEvent.AXIS_HSCROLL) * 10f, -e.getAxisValue(MotionEvent.AXIS_VSCROLL) * 10f)
            else -> return false
        }
        return true
    }

    private fun buttons(e: MotionEvent) {
        // MotionEvent reports the set of pressed buttons; send the bits that changed
        val changed = buttons xor e.buttonState
        for (bit in intArrayOf(MotionEvent.BUTTON_PRIMARY, MotionEvent.BUTTON_SECONDARY, MotionEvent.BUTTON_TERTIARY)) {
            if (changed and bit != 0) Native.pointerButton(bit, e.buttonState and bit != 0)
        }
        buttons = e.buttonState
    }

    private fun onGenericMotion(e: MotionEvent): Boolean {
        when (e.actionMasked) {
            MotionEvent.ACTION_HOVER_MOVE -> {
                showCursor(true)
                Native.pointerMotion(e.x, e.y)
            }
            // Android scrolls up for positive AXIS_VSCROLL, Wayland scrolls down for positive values
            MotionEvent.ACTION_SCROLL -> Native.pointerAxis(e.getAxisValue(MotionEvent.AXIS_HSCROLL) * 10f, -e.getAxisValue(MotionEvent.AXIS_VSCROLL) * 10f)
            else -> return false
        }
        return true
    }


    companion object {
        /** Sent by the notification's Keyboard button (the activity is a singleTask: onNewIntent). */
        const val ACTION_TOGGLE_KEYBOARD = "com.termux.wayland.TOGGLE_KEYBOARD"
        /** Sent by the notification's Windows button */
        const val ACTION_CYCLE_MODE = "com.termux.wayland.CYCLE_MODE"
    }
}
