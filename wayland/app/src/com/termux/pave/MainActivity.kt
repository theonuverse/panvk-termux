package com.termux.pave

import android.Manifest
import androidx.activity.ComponentActivity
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
import androidx.compose.material3.MaterialTheme
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.platform.ComposeView

/** Full-screen SurfaceView that shows the compositor (Rust) and forwards input to it; the soft keyboard is toggled with a three-finger tap. */
class MainActivity : ComponentActivity(), SurfaceHolder.Callback {
    private lateinit var controls: ComposeView
    private var buttons = 0
    private lateinit var view: ImeSurfaceView
    /** the black sides of "inside the rounded corners", in px (0 = off), and whether the phone lies */
    private var sides by mutableStateOf(0)
    private var lying by mutableStateOf(false)
    private lateinit var container: FrameLayout
    private var invertScroll = false
    private var imeWithHw = false
    private var fullscreen = true
    private var imeBottom = 0
    private var keysPinned by mutableStateOf(false)

    // three-finger tap = toggle the soft keyboard
    private var tapStart = 0L
    private lateinit var hint: android.widget.TextView
    private val hintTick = object : Runnable {
        override fun run() {
            updateHint()
            hint.postDelayed(this, 1000)
        }
    }
    private var tapArmed = false
    private var threeDown = false   // three or more fingers are down (a tap candidate or a swipe)
    private var tapSuppress = false
    private var tapX = 0f
    private var tapY = 0f
    private var fourStart = 0L
    private var fourArmed = false

    // trackpad mode: fingers move a drawn pointer; the mode is remembered (4-finger tap switches)
    private var trackpadMode by mutableStateOf(false)
    private val handler = android.os.Handler(android.os.Looper.getMainLooper())
    private val trackpad = Trackpad(object : Trackpad.Sink {
        override fun motion(x: Float, y: Float) = Native.pointerMotion(x, y)
        override fun button(button: Int, pressed: Boolean) = Native.pointerButton(button, pressed)
        override fun scroll(dx: Float, dy: Float) = Native.pointerAxis(if (invertScroll) -dx else dx, if (invertScroll) -dy else dy)
        override fun gesture(kind: Int, phase: Int, a: Float, b: Float, c: Float, d: Float) = Native.gesture(kind, phase, a, b, c, d)
    })
    private val flingTick = object : Runnable {
        override fun run() { if (trackpad.tick(android.os.SystemClock.uptimeMillis())) handler.postDelayed(this, 16) }
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        TwlConfigAndroid.init(this)
        ThemeState.load(this)
        instance = this
        // the compositor lives in a foreground service; this activity only shows it
        if (checkSelfPermission(Manifest.permission.POST_NOTIFICATIONS) != android.content.pm.PackageManager.PERMISSION_GRANTED) {
            requestPermissions(arrayOf(Manifest.permission.POST_NOTIFICATIONS), 1)
        }
        startForegroundService(Intent(this, CompositorService::class.java))
        ClipboardBridge.init(this)
        DisplayBridge.activity = this
        applyKeepScreenOn()
        trackpad.density = resources.displayMetrics.density
        trackpad.speed = getSharedPreferences("settings", MODE_PRIVATE).getFloat("trackpad_speed", 1f)
        // the config (shared with the pave command) decides; "auto" keeps what the last use left in the preferences
        trackpadMode = when (TwlConfig.load()["touch"]) {
            "trackpad" -> true
            "direct" -> false
            else -> getSharedPreferences("settings", MODE_PRIVATE).getString("touch_mode", "direct") == "trackpad"
        }
        view = ImeSurfaceView(this)
        view.onRawKey = { e -> !isSystemKey(e.keyCode) && dispatchKeyEvent(e) }
        view.holder.addCallback(this)
        view.setOnTouchListener { _, e -> onTouch(e); true }
        view.setOnGenericMotionListener { _, e -> onGenericMotion(e) }
        view.setOnCapturedPointerListener { _, e -> onCaptured(e) }
        ImeBridge.view = view
        // the soft keyboard shrinks the compositor's window instead of covering it: the output follows (apps reflow)
        window.setDecorFitsSystemWindows(false)
        container = FrameLayout(this)
        container.addView(view, FrameLayout.LayoutParams(FrameLayout.LayoutParams.MATCH_PARENT, FrameLayout.LayoutParams.MATCH_PARENT))
        keysPinned = getSharedPreferences("settings", MODE_PRIVATE).getBoolean("extra_keys", false)
        container.setOnApplyWindowInsetsListener { _, insets ->
            imeBottom = insets.getInsets(WindowInsets.Type.ime()).bottom
            // with the system bars shown the desktop keeps out from under them (the keyboard's inset already covers the bottom one)
            val bars = insets.getInsets(WindowInsets.Type.systemBars())
            if (fullscreen) container.setPadding(0, 0, 0, 0) else container.setPadding(bars.left, bars.top, bars.right, if (imeBottom > 0) 0 else bars.bottom)
            layoutDesktop()
            insets
        }
        // first-run help: what to do while no program is connected, or why the socket is missing
        hint = android.widget.TextView(this).apply {
            setTextColor(0xFFFFFFFF.toInt()); textSize = 16f; gravity = android.view.Gravity.CENTER
            setPadding(48, 32, 48, 32); isClickable = false; isFocusable = false; visibility = View.GONE
            background = android.graphics.drawable.GradientDrawable().apply { setColor(0xCC1C1C1C.toInt()); cornerRadius = 36f }
        }
        container.addView(hint, FrameLayout.LayoutParams(FrameLayout.LayoutParams.WRAP_CONTENT, FrameLayout.LayoutParams.WRAP_CONTENT, android.view.Gravity.CENTER).apply { setMargins(48, 48, 48, 48) })
        controls = ComposeView(this)
        controls.setContent {
            TwlTheme {
                DisplayControls(
                    trackpad = trackpadMode,
                    keysShown = keysPinned,
                    accent = MaterialTheme.colorScheme.primary,
                    onKeyboard = { view.toggleKeyboard() },
                    onMode = { if (it != trackpadMode) setTouchMode(it) },
                    onKeys = { setExtraKeysPinned(!keysPinned) },
                    onSettings = { startActivity(Intent(this, SettingsActivity::class.java)) },
                    onTerminal = { packageManager.getLaunchIntentForPackage("com.termux")?.let { startActivity(it) } },
                    barSize = with(LocalDensity.current) { sides.toDp() },
                    lying = lying,
                )
            }
        }
        container.addView(controls, FrameLayout.LayoutParams(FrameLayout.LayoutParams.MATCH_PARENT, FrameLayout.LayoutParams.MATCH_PARENT))
        setContentView(container)
        // the saved display and pointer settings hold from the start, not only after a visit to the settings screen
        applyDisplaySettings()
        view.requestFocus()
        if (intent?.action == ACTION_TOGGLE_KEYBOARD) view.post { view.toggleKeyboard() }
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        if (intent.action == ACTION_TOGGLE_KEYBOARD) view.toggleKeyboard()
    }

    /**
     * The compositor's window keeps above the soft keyboard and, inside the corners, out of the phone's two short sides
     * (left and right when it lies, top and bottom when it stands): they are black, as wide as the corners' radius and the
     * camera's cut-out are deep, as in kvmdroid. The floating buttons stay above the keyboard and may use the sides.
     */
    private fun layoutDesktop() {
        lying = resources.configuration.orientation == android.content.res.Configuration.ORIENTATION_LANDSCAPE
        sides = blackSides()
        val lp = view.layoutParams as FrameLayout.LayoutParams
        val across = if (lying) sides else 0
        val along = if (lying) 0 else sides
        lp.setMargins(across, along, across, maxOf(imeBottom, along))
        view.layoutParams = lp
        container.setBackgroundColor(if (sides > 0) android.graphics.Color.BLACK else android.graphics.Color.TRANSPARENT)
        // the first-run hint is centred on what is left of the desktop
        if (::hint.isInitialized) {
            (hint.layoutParams as? FrameLayout.LayoutParams)?.let { it.bottomMargin = 48 + imeBottom / 2; hint.layoutParams = it }
        }
        if (::controls.isInitialized) {
            (controls.layoutParams as? FrameLayout.LayoutParams)?.let { it.bottomMargin = imeBottom; controls.layoutParams = it }
        }
    }

    private fun blackSides(): Int {
        val on = getSharedPreferences("settings", MODE_PRIVATE).getBoolean("inside_corners", false)
        if (!on || !fullscreen || android.os.Build.VERSION.SDK_INT < android.os.Build.VERSION_CODES.S) return 0
        val insets = windowManager.currentWindowMetrics.windowInsets
        val radius = listOf(
            android.view.RoundedCorner.POSITION_TOP_LEFT, android.view.RoundedCorner.POSITION_TOP_RIGHT,
            android.view.RoundedCorner.POSITION_BOTTOM_LEFT, android.view.RoundedCorner.POSITION_BOTTOM_RIGHT,
        ).maxOf { insets.getRoundedCorner(it)?.radius ?: 0 }
        val cut = insets.getInsets(WindowInsets.Type.displayCutout())
        return maxOf(radius, if (lying) maxOf(cut.left, cut.right) else maxOf(cut.top, cut.bottom))
    }

    fun setExtraKeysPinned(on: Boolean) {
        keysPinned = on
        getSharedPreferences("settings", MODE_PRIVATE).edit().putBoolean("extra_keys", on).apply()
        if (!on) ImeBridge.sticky.releaseAll()
    }

    /** Says what to do while nothing is connected, or what is wrong when the Wayland socket cannot be created. */
    private fun updateHint() {
        val socket = java.io.File(Compositor.SOCKET)
        val text = when {
            !socket.exists() -> "Cannot create the Wayland socket:\n${Compositor.SOCKET}\n\nTermux must be installed (the GitHub build, same signature) and opened once."
            Native.clientCount() == 0 -> "Pave is running.\n\nOpen Termux and run:\n\npave"
            else -> null
        }
        hint.text = text ?: ""
        hint.visibility = if (text != null) View.VISIBLE else View.GONE
    }

    fun applyKeepScreenOn() = DisplayBridge.apply(this)

    private fun applySystemBars() {
        val bars = window.insetsController ?: return
        if (fullscreen) {
            window.addFlags(WindowManager.LayoutParams.FLAG_FULLSCREEN)
            bars.systemBarsBehavior = android.view.WindowInsetsController.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE
            bars.hide(WindowInsets.Type.systemBars())
        } else {
            // the theme starts without a status bar
            window.clearFlags(WindowManager.LayoutParams.FLAG_FULLSCREEN)
            bars.show(WindowInsets.Type.systemBars())
        }
        if (::container.isInitialized) container.requestApplyInsets()
    }

    /** Applies the display, pointer and keyboard switches of the settings screen (the same ones Termux:X11 offers) to the running app. */
    fun applyDisplaySettings() {
        val p = getSharedPreferences("settings", MODE_PRIVATE)
        requestedOrientation = when (p.getString("orientation", "auto")) {
            "landscape" -> android.content.pm.ActivityInfo.SCREEN_ORIENTATION_USER_LANDSCAPE
            "portrait" -> android.content.pm.ActivityInfo.SCREEN_ORIENTATION_USER_PORTRAIT
            else -> android.content.pm.ActivityInfo.SCREEN_ORIENTATION_UNSPECIFIED
        }
        val a = window.attributes
        a.layoutInDisplayCutoutMode = WindowManager.LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_ALWAYS
        if (p.getBoolean("high_refresh", true)) {
            val cur = display.mode
            display.supportedModes.filter { it.physicalWidth == cur.physicalWidth && it.physicalHeight == cur.physicalHeight }.maxByOrNull { it.refreshRate }?.let { a.preferredDisplayModeId = it.modeId }
        }
        window.attributes = a
        invertScroll = p.getBoolean("invert_scroll", false)
        imeWithHw = p.getBoolean("ime_hw", false)
        fullscreen = p.getBoolean("fullscreen", true)
        applySystemBars()
        layoutDesktop()
        ClipboardBridge.sync = p.getBoolean("clip_sync", true)
    }

    /** Home / recents: a small floating picture of the desktop keeps running over other apps (the setting "Picture-in-picture"). */
    override fun onUserLeaveHint() {
        super.onUserLeaveHint()
        if (getSharedPreferences("settings", MODE_PRIVATE).getBoolean("pip", false) && packageManager.hasSystemFeature(android.content.pm.PackageManager.FEATURE_PICTURE_IN_PICTURE)) {
            runCatching { enterPictureInPictureMode(android.app.PictureInPictureParams.Builder().build()) }
        }
    }

    /** A new scale from the settings screen: tell the compositor now (the surface keeps its size). */
    fun reapplyScale() {
        val h = view.holder
        if (!h.surface.isValid) return
        Native.windowChanged(h.surface, view.width, view.height, Compositor.scale(this))
    }

    fun setTrackpadSpeed(v: Float) { trackpad.speed = v }

    // Programs live in Termux's process group. While this app is in front Android otherwise treats Termux as a background
    // app, which pins the whole desktop to the little cores. A binding from a visible activity lifts Termux with us.
    private val termuxLink = object : android.content.ServiceConnection {
        override fun onServiceConnected(name: android.content.ComponentName?, service: android.os.IBinder?) {}
        override fun onServiceDisconnected(name: android.content.ComponentName?) {}
    }
    private var termuxBound = false

    override fun onStart() {
        super.onStart()
        val i = Intent().setClassName("com.termux", "com.termux.app.TermuxService")
        termuxBound = runCatching { bindService(i, termuxLink, BIND_AUTO_CREATE or BIND_IMPORTANT) }
            .onFailure { android.util.Log.w("twl", "cannot bind Termux: $it") }.getOrDefault(false)
    }

    override fun onStop() {
        if (termuxBound) runCatching { unbindService(termuxLink) }
        termuxBound = false
        super.onStop()
    }

    override fun onResume() {
        super.onResume()
        controls.visibility = if (TwlConfig.load()["menu"] == "off") View.GONE else View.VISIBLE
        hint.post(hintTick)
    }

    override fun onPause() {
        hint.removeCallbacks(hintTick)
        super.onPause()
    }

    override fun onDestroy() {
        if (DisplayBridge.activity === this) DisplayBridge.activity = null
        if (instance === this) instance = null
        ImeBridge.sticky.releaseAll()
        if (ImeBridge.view === view) ImeBridge.view = null
        super.onDestroy()
    }

    @Suppress("DEPRECATION")
    override fun onWindowFocusChanged(hasFocus: Boolean) {
        super.onWindowFocusChanged(hasFocus)
        if (hasFocus) view.applyCapture()
        if (hasFocus) ClipboardBridge.pushToWayland() // only the focused app may read the clipboard
        if (hasFocus) applySystemBars()
    }

    override fun surfaceCreated(holder: SurfaceHolder) {}

    override fun surfaceChanged(holder: SurfaceHolder, format: Int, width: Int, height: Int) {
        // idempotent: normally the service already started the compositor
        if (!Compositor.start(this)) return
        Native.refreshRate(Math.round(display.refreshRate * 1000f))
        Layouts.apply(this)
        val first = trackpad.width <= 1
        trackpad.width = width
        trackpad.height = height
        if (first) trackpad.place(width / 2f, height / 2f)
        if (trackpadMode) showCursor(true)
        Native.windowChanged(holder.surface, width, height, Compositor.scale(this))
    }

    override fun surfaceDestroyed(holder: SurfaceHolder) = Native.windowLost()

    override fun dispatchKeyEvent(e: KeyEvent): Boolean {
        if (isSystemKey(e.keyCode)) return super.dispatchKeyEvent(e)
        // An event without a scan code comes from no physical key (injected, or sent by a keyboard app): it means a
        // character, not a position, so it is typed as that character whatever layout the compositor uses.
        val char = e.unicodeChar
        if (e.scanCode == 0 && char >= 32 && char and android.view.KeyCharacterMap.COMBINING_ACCENT == 0 &&
            !e.isCtrlPressed && !e.isAltPressed && !e.isMetaPressed && !ImeBridge.sticky.active) {
            if (e.action == KeyEvent.ACTION_DOWN) Native.typeText(String(Character.toChars(char)))
            return true
        }
        if (e.action == KeyEvent.ACTION_DOWN || e.action == KeyEvent.ACTION_UP) {
            Native.key(e.keyCode, e.action == KeyEvent.ACTION_DOWN)
            // a key from a hardware keyboard uses up the modifiers armed in the keys panel
            if (e.action == KeyEvent.ACTION_UP && !StickyKeys.isModifier(e.keyCode) && ImeBridge.sticky.active) {
                ImeBridge.sticky.afterKey()
            }
        }
        return true
    }

    /** Keys that stay Android's. */
    private fun isSystemKey(code: Int) = when (code) {
        KeyEvent.KEYCODE_BACK, KeyEvent.KEYCODE_HOME, KeyEvent.KEYCODE_VOLUME_UP,
        KeyEvent.KEYCODE_VOLUME_DOWN, KeyEvent.KEYCODE_POWER -> true
        else -> false
    }

    /** From KeyCaptureService (an accessibility key filter): Super, Alt+Tab, Esc ... that Android would take for itself. True = consumed. */
    fun injectKey(e: KeyEvent): Boolean {
        if (e.action == KeyEvent.ACTION_DOWN) android.util.Log.d("twl-keys", "capture key=${e.keyCode} meta=${e.metaState} focus=${hasWindowFocus()}")
        if (!hasWindowFocus()) return false
        when (e.keyCode) {
            KeyEvent.KEYCODE_BACK, KeyEvent.KEYCODE_HOME, KeyEvent.KEYCODE_VOLUME_UP, KeyEvent.KEYCODE_VOLUME_DOWN,
            KeyEvent.KEYCODE_POWER, KeyEvent.KEYCODE_APP_SWITCH -> return false
        }
        return dispatchKeyEvent(e)
    }

    /** Three fingers down and up again within 400 ms without moving: toggle the keyboard. Returns true while the gesture owns the touches. */
    private fun threeFingerTap(e: MotionEvent): Boolean {
        when (e.actionMasked) {
            MotionEvent.ACTION_POINTER_DOWN -> {
                if (e.pointerCount == 3) {
                    threeDown = true
                    tapStart = e.eventTime
                    tapArmed = true
                    tapSuppress = true
                    tapX = (0 until 3).map { e.getX(it) }.average().toFloat()
                    tapY = (0 until 3).map { e.getY(it) }.average().toFloat()
                    // the first two fingers were forwarded already (as touches, or as a trackpad gesture): cancel them
                    if (trackpadMode) trackpad.cancel() else for (i in 0 until 3) Native.touch(2, e.getPointerId(i), e.getX(i), e.getY(i))
                } else if (e.pointerCount == 4) {
                    tapArmed = false
                    fourArmed = true
                    fourStart = e.eventTime
                } else if (e.pointerCount > 4) fourArmed = false
            }
            MotionEvent.ACTION_MOVE -> if (threeDown && e.pointerCount >= 3) {
                val x = (0 until e.pointerCount).map { e.getX(it) }.average().toFloat()
                val y = (0 until e.pointerCount).map { e.getY(it) }.average().toFloat()
                if (tapArmed && Math.hypot((x - tapX).toDouble(), (y - tapY).toDouble()) > 40 * resources.displayMetrics.density) tapArmed = false
                // in trackpad mode three fingers that moved are a swipe gesture (every move after the tap is ruled out is an update)
                if (trackpadMode && !tapArmed && !fourArmed) trackpad.swipeMove(e.pointerCount, x, y)
            }
            MotionEvent.ACTION_POINTER_UP, MotionEvent.ACTION_UP -> {
                trackpad.swipeEnd()
                if (tapArmed && e.eventTime - tapStart < 400) view.toggleKeyboard()
                if (fourArmed && e.eventTime - fourStart < 400) toggleTouchMode()
                tapArmed = false
                fourArmed = false
                threeDown = false
                if (e.actionMasked == MotionEvent.ACTION_UP) tapSuppress = false
            }
            MotionEvent.ACTION_CANCEL -> { tapArmed = false; fourArmed = false; threeDown = false; tapSuppress = false }
        }
        return tapSuppress
    }

    private fun onTouch(e: MotionEvent) {
        trackTap(e)
        if (e.getToolType(0) == MotionEvent.TOOL_TYPE_STYLUS || (e.getToolType(0) == MotionEvent.TOOL_TYPE_FINGER && !trackpadMode)) showCursor(false)
        if (isStylus(e)) return stylus(e)
        if (e.getToolType(0) != MotionEvent.TOOL_TYPE_MOUSE && threeFingerTap(e)) return
        if (e.getToolType(0) == MotionEvent.TOOL_TYPE_MOUSE) return mouse(e)
        if (trackpadMode && e.getToolType(0) == MotionEvent.TOOL_TYPE_FINGER) return trackpadTouch(e)
        when (e.actionMasked) {
            MotionEvent.ACTION_DOWN, MotionEvent.ACTION_POINTER_DOWN -> touch(0, e, e.actionIndex)
            MotionEvent.ACTION_MOVE -> for (i in 0 until e.pointerCount) touch(1, e, i)
            MotionEvent.ACTION_UP, MotionEvent.ACTION_POINTER_UP -> touch(2, e, e.actionIndex)
            MotionEvent.ACTION_CANCEL -> for (i in 0 until e.pointerCount) touch(2, e, i)
        }
    }

    private fun isStylus(e: MotionEvent) = e.getToolType(0) == MotionEvent.TOOL_TYPE_STYLUS || e.getToolType(0) == MotionEvent.TOOL_TYPE_ERASER

    /** The stylus as a tablet tool (pressure, tilt, barrel buttons); the compositor turns it into a mouse for clients without tablet support. */
    private fun stylus(e: MotionEvent) {
        showCursor(false)
        val phase = when (e.actionMasked) {
            MotionEvent.ACTION_DOWN -> 1
            MotionEvent.ACTION_MOVE -> 2
            MotionEvent.ACTION_UP, MotionEvent.ACTION_CANCEL -> 3
            MotionEvent.ACTION_HOVER_ENTER, MotionEvent.ACTION_HOVER_MOVE -> 0
            MotionEvent.ACTION_HOVER_EXIT -> 4
            else -> return
        }
        val tilt = e.getAxisValue(MotionEvent.AXIS_TILT).toDouble()
        val orient = e.getAxisValue(MotionEvent.AXIS_ORIENTATION).toDouble()
        // tilt (from vertical) and orientation (direction of the tilt) to the two tilt angles of Wayland's tablet protocol
        val tiltX = Math.toDegrees(Math.asin((Math.sin(tilt) * Math.sin(orient)).coerceIn(-1.0, 1.0))).toFloat()
        val tiltY = Math.toDegrees(Math.asin((-Math.sin(tilt) * Math.cos(orient)).coerceIn(-1.0, 1.0))).toFloat()
        val barrel = (if (e.buttonState and MotionEvent.BUTTON_STYLUS_PRIMARY != 0) 1 else 0) or (if (e.buttonState and MotionEvent.BUTTON_STYLUS_SECONDARY != 0) 2 else 0)
        Native.stylus(e.getToolType(0) == MotionEvent.TOOL_TYPE_ERASER, phase, e.x, e.y, e.pressure.coerceIn(0f, 1f), tiltX, tiltY, barrel)
    }

    private fun trackpadTouch(e: MotionEvent) {
        showCursor(true)
        val t = e.eventTime
        when (e.actionMasked) {
            MotionEvent.ACTION_DOWN, MotionEvent.ACTION_POINTER_DOWN -> {
                trackpad.down(e.getPointerId(e.actionIndex), e.getX(e.actionIndex), e.getY(e.actionIndex), t)
                // a finger that stays still holds the left button (drag by holding)
                handler.removeCallbacks(holdTick)
                if (e.pointerCount == 1) handler.postDelayed(holdTick, Trackpad.HOLD_MS)
            }
            MotionEvent.ACTION_MOVE -> for (i in 0 until e.pointerCount) trackpad.move(e.getPointerId(i), e.getX(i), e.getY(i), t)
            MotionEvent.ACTION_UP, MotionEvent.ACTION_POINTER_UP -> {
                handler.removeCallbacks(holdTick)
                trackpad.up(e.getPointerId(e.actionIndex), t)
                if (trackpad.flinging) { handler.removeCallbacks(flingTick); handler.postDelayed(flingTick, 16) }
            }
            MotionEvent.ACTION_CANCEL -> { handler.removeCallbacks(holdTick); trackpad.cancel() }
        }
    }

    private val holdTick = Runnable {
        if (trackpad.holdCheck(android.os.SystemClock.uptimeMillis())) view.performHapticFeedback(android.view.HapticFeedbackConstants.LONG_PRESS)
    }

    /** Direct touch <-> trackpad (a four-finger tap); remembered. */
    private fun toggleTouchMode() {
        setTouchMode(!trackpadMode)
        android.widget.Toast.makeText(this, if (trackpadMode) "Trackpad mode" else "Touch mode", android.widget.Toast.LENGTH_SHORT).show()
    }

    fun setTouchMode(on: Boolean) {
        trackpad.cancel()
        trackpadMode = on
        getSharedPreferences("settings", MODE_PRIVATE).edit().putString("touch_mode", if (trackpadMode) "trackpad" else "direct").apply()
        if (TwlConfig.load()["touch"] != "auto") TwlConfig.set("touch", if (trackpadMode) "trackpad" else "direct")
        showCursor(trackpadMode)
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
        for (bit in intArrayOf(MotionEvent.BUTTON_PRIMARY, MotionEvent.BUTTON_SECONDARY, MotionEvent.BUTTON_TERTIARY, MotionEvent.BUTTON_BACK, MotionEvent.BUTTON_FORWARD)) {
            if (changed and bit != 0) Native.pointerButton(bit, e.buttonState and bit != 0)
        }
        buttons = e.buttonState
    }

    private fun onGenericMotion(e: MotionEvent): Boolean {
        if (isStylus(e)) { stylus(e); return true }
        when (e.actionMasked) {
            MotionEvent.ACTION_HOVER_MOVE -> {
                showCursor(true)
                Native.pointerMotion(e.x, e.y)
            }
            // Android scrolls up for positive AXIS_VSCROLL, Wayland scrolls down for positive values
            MotionEvent.ACTION_SCROLL -> { val k = if (invertScroll) -1f else 1f; Native.pointerAxis(k * e.getAxisValue(MotionEvent.AXIS_HSCROLL) * 10f, k * -e.getAxisValue(MotionEvent.AXIS_VSCROLL) * 10f) }
            // some mice and Android versions report button changes only here, not as touch events: buttons() sends what changed, so both paths together are safe
            MotionEvent.ACTION_BUTTON_PRESS, MotionEvent.ACTION_BUTTON_RELEASE -> { showCursor(true); Native.pointerMotion(e.x, e.y); buttons(e) }
            else -> return false
        }
        return true
    }

    /** A hardware keyboard is attached: Android's soft keyboard is not wanted unless asked for. */
    private fun hardKeyboardAttached() = !imeWithHw && InputDevice.getDeviceIds().any { id ->
        InputDevice.getDevice(id)?.let { d -> !d.isVirtual && d.keyboardType == InputDevice.KEYBOARD_TYPE_ALPHABETIC && d.sources and InputDevice.SOURCE_KEYBOARD == InputDevice.SOURCE_KEYBOARD } == true
    }

    // one touch gesture, to tell a tap from a scroll, a drag or a long press
    private var gestureDown = 0L
    private var gestureX = 0f
    private var gestureY = 0f
    private var gestureTravel = 0f
    private var gestureFingers = 0

    /**
     * The soft keyboard opens after a tap (see `KeyboardPolicy`): when that tap is what turned a text field on, or in a terminal. Not when a
     * window merely got the focus, while scrolling or dragging, or after the user hid it.
     */
    private fun trackTap(e: MotionEvent) {
        when (e.actionMasked) {
            MotionEvent.ACTION_DOWN -> { gestureDown = e.eventTime; gestureX = e.x; gestureY = e.y; gestureTravel = 0f; gestureFingers = 1 }
            MotionEvent.ACTION_POINTER_DOWN -> gestureFingers = maxOf(gestureFingers, e.pointerCount)
            MotionEvent.ACTION_MOVE -> gestureTravel = maxOf(gestureTravel, Math.hypot((e.x - gestureX).toDouble(), (e.y - gestureY).toDouble()).toFloat())
            MotionEvent.ACTION_UP -> {
                val slop = 12f * resources.displayMetrics.density
                if (hardKeyboardAttached() || !KeyboardPolicy.isTap(e.eventTime - gestureDown, gestureTravel, slop, gestureFingers)) return
                val down = gestureDown
                handler.postDelayed({
                    val s = ImeBridge.state
                    if (KeyboardPolicy.showAfterTap(s.enabled, s.purpose, ImeBridge.enabledAtMs, down)) view.showForTap()
                }, KeyboardPolicy.SETTLE_MS)
            }
        }
    }

    companion object {
        /** Sent by the notification's Keyboard button (the activity is a singleTask: onNewIntent). */
        const val ACTION_TOGGLE_KEYBOARD = "com.termux.pave.TOGGLE_KEYBOARD"
        /** Sent by the notification's Windows button */
        /** the running activity, for KeyCaptureService and the debug receiver */
        @Volatile var instance: MainActivity? = null
    }
}
