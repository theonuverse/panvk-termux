package com.termux.wayland

/**
 * Trackpad mode: finger gestures on the screen move a drawn pointer instead of touching directly (Termux:X11's "trackpad" behaviour).
 * Pure Kotlin (no Android types) so `app/test/TrackpadTest.kt` can run it on the host.
 *
 *  - one finger moves the pointer (speed-dependent acceleration), tap = left click
 *  - tap then touch again within 300 ms = button held while that finger moves (drag); a still second touch is a double click
 *  - a finger held still for 450 ms holds the left button too (drag by holding: moves a window by its title bar)
 *  - two fingers: moving together scrolls (content follows the fingers, with fling), spreading or pinching is a pinch gesture
 *    (scale, rotation), a quick still tap = right click
 *  - three fingers: a tap is handled by the activity (keyboard); moving them is a swipe gesture (`swipeMove`); four fingers: mode switch (activity)
 */
class Trackpad(private val sink: Sink, var density: Float = 1f) {
    interface Sink {
        fun motion(x: Float, y: Float)
        fun button(button: Int, pressed: Boolean)
        fun scroll(dx: Float, dy: Float)
        /** Wayland pointer gesture: kind 0 swipe / 1 pinch; phase 0 begin (a = fingers), 1 update (a,b = dx,dy; c = scale; d = rotation degrees), 2 end, 3 cancelled */
        fun gesture(kind: Int, phase: Int, a: Float, b: Float, c: Float, d: Float) {}
    }

    /** Output size in pixels: the pointer stays inside. */
    var width = 1
    var height = 1
    var x = 0f
        private set
    var y = 0f
        private set
    /** pointer speed multiplier from the settings */
    var speed = 1f

    private class Finger(var x: Float, var y: Float, val downTime: Long)

    private val fingers = LinkedHashMap<Int, Finger>()
    private var gestureStart = 0L
    private var travelled = 0f      // how far the fingers moved since the gesture began (slop test)
    private var maxFingers = 0
    private var lastTapUp = -1000L
    private var lastTapX = 0f
    private var lastTapY = 0f
    private var dragging = false    // left button held by tap-and-drag, or by holding a finger still
    private var holdFired = false
    private var pinchedThisGesture = false
    private var scrolling = false
    private var lastMove = 0L
    private var vx = 0f             // scroll velocity (px/ms) for the fling
    private var vy = 0f
    private var flingActive = false
    private var flingLast = 0L
    private var pinching = false
    private var pinchStartDist = 1f
    private var pinchLastAngle = 0f
    private var swiping = false
    private var swipeX = 0f
    private var swipeY = 0f

    private val slop get() = 10f * density
    private val tapTime = 250L
    private val dragWindow = 300L

    fun place(px: Float, py: Float) {
        x = px.coerceIn(0f, (width - 1).toFloat().coerceAtLeast(0f))
        y = py.coerceIn(0f, (height - 1).toFloat().coerceAtLeast(0f))
        sink.motion(x, y)
    }

    /** Stops a running fling and releases anything held (a gesture that another handler takes over). */
    fun cancel() {
        if (dragging) sink.button(PRIMARY, false)
        dragging = false
        scrolling = false
        flingActive = false
        if (pinching) sink.gesture(1, 3, 0f, 0f, 0f, 0f)
        pinching = false
        swipeEnd(true)
        fingers.clear()
        maxFingers = 0
    }

    /** Three or more fingers moving (the activity calls this once a three-finger tap is ruled out): a swipe gesture by the centroid's motion. */
    fun swipeMove(fingerCount: Int, cx: Float, cy: Float) {
        if (!swiping) {
            swiping = true
            sink.gesture(0, 0, fingerCount.toFloat(), 0f, 0f, 0f)
        } else {
            sink.gesture(0, 1, cx - swipeX, cy - swipeY, 1f, 0f)
        }
        swipeX = cx
        swipeY = cy
    }

    fun swipeEnd(cancelled: Boolean = false) {
        if (swiping) sink.gesture(0, if (cancelled) 3 else 2, 0f, 0f, 0f, 0f)
        swiping = false
    }

    private fun dist(): Float {
        val f = fingers.values.toList()
        return Math.hypot((f[0].x - f[1].x).toDouble(), (f[0].y - f[1].y).toDouble()).toFloat().coerceAtLeast(1f)
    }

    private fun angle(): Float {
        val f = fingers.values.toList()
        return Math.toDegrees(Math.atan2((f[1].y - f[0].y).toDouble(), (f[1].x - f[0].x).toDouble())).toFloat()
    }

    fun down(id: Int, px: Float, py: Float, time: Long) {
        flingActive = false
        if (fingers.isEmpty()) {
            gestureStart = time
            travelled = 0f
            maxFingers = 0
            scrolling = false
            holdFired = false
            pinchedThisGesture = false
            // second touch soon after a tap near the first: hold the button now
            if (time - lastTapUp < dragWindow && Math.hypot((px - lastTapX).toDouble(), (py - lastTapY).toDouble()) < 40 * density) {
                dragging = true
                sink.button(PRIMARY, true)
            }
        } else if (dragging) {
            // a second finger ends the drag
            dragging = false
            sink.button(PRIMARY, false)
        }
        fingers[id] = Finger(px, py, time)
        maxFingers = maxOf(maxFingers, fingers.size)
        if (fingers.size == 2) {
            // a fresh baseline: the first finger settling on the glass must not count against the two-finger tap
            travelled = 0f
            scrolling = false; vx = 0f; vy = 0f; pinching = false
            pinchStartDist = dist()
            pinchLastAngle = angle()
        }
    }

    fun move(id: Int, px: Float, py: Float, time: Long) {
        val f = fingers[id] ?: return
        val dx = px - f.x
        val dy = py - f.y
        f.x = px
        f.y = py
        when (fingers.size) {
            1 -> {
                travelled += Math.hypot(dx.toDouble(), dy.toDouble()).toFloat()
                if (travelled < slop && !dragging) return // still a tap
                val dt = (time - lastMove).coerceIn(1, 100)
                lastMove = time
                val v = Math.hypot(dx.toDouble(), dy.toDouble()).toFloat() / dt / density // dp per ms
                val gain = speed * (1f + minOf(v / 1.2f, 2f))
                place(x + dx * gain, y + dy * gain)
            }
            2 -> {
                // the two fingers' mean displacement: only the first of them to report carries half each
                val mx = dx / 2
                val my = dy / 2
                if (pinching) {
                    val a = angle()
                    var da = a - pinchLastAngle
                    if (da > 180f) da -= 360f else if (da < -180f) da += 360f
                    pinchLastAngle = a
                    sink.gesture(1, 1, mx, my, dist() / pinchStartDist, da)
                    return
                }
                travelled += Math.hypot(mx.toDouble(), my.toDouble()).toFloat()
                if (!scrolling && Math.abs(dist() - pinchStartDist) > slop * 2) {
                    // the fingers moved apart or together more than they moved along: a pinch, not a scroll
                    pinching = true
                    pinchedThisGesture = true
                    sink.gesture(1, 0, 2f, 0f, 0f, 0f)
                    sink.gesture(1, 1, 0f, 0f, dist() / pinchStartDist, 0f)
                    return
                }
                if (!scrolling && travelled < slop) return
                scrolling = true
                val dt = (time - lastMove).coerceIn(1, 100)
                lastMove = time
                vx = vx * 0.6f + mx / dt * 0.4f
                vy = vy * 0.6f + my / dt * 0.4f
                emitScroll(mx, my)
            }
        }
    }

    /** Wayland: positive axis scrolls down; fingers moving down drag the content down, so the axis is negated. */
    private fun emitScroll(dx: Float, dy: Float) = sink.scroll(-dx * SCROLL_GAIN, -dy * SCROLL_GAIN)

    fun up(id: Int, time: Long) {
        val f = fingers.remove(id) ?: return
        val wasPinch = pinching
        if (pinching) {
            pinching = false
            sink.gesture(1, 2, 0f, 0f, 0f, 0f)
        }
        if (fingers.isEmpty()) {
            when {
                dragging -> {
                    dragging = false
                    sink.button(PRIMARY, false)
                    lastTapUp = -1000L
                    if (travelled < slop && time - gestureStart < tapTime) {
                        // second tap of a double click: press and release already went out; nothing else
                    }
                }
                maxFingers == 1 && travelled < slop && time - f.downTime < tapTime -> {
                    click(PRIMARY)
                    lastTapUp = time
                    lastTapX = f.x
                    lastTapY = f.y
                }
                maxFingers == 2 && !scrolling && !wasPinch && !pinchedThisGesture && travelled < slop * 1.6f && time - gestureStart < TWO_FINGER_TAP_MS -> click(SECONDARY)
                maxFingers == 2 && scrolling -> startFling(time)
            }
            maxFingers = 0
            scrolling = false
        }
    }

    private fun click(button: Int) {
        sink.button(button, true)
        sink.button(button, false)
    }

    private fun startFling(time: Long) {
        val v = Math.hypot(vx.toDouble(), vy.toDouble())
        // only a flick that is still moving when the fingers leave
        if (v * 1000 < 400 * density || time - lastMove > 60) return
        flingActive = true
        flingLast = time
    }

    /**
     * A finger held still for [HOLD_MS] presses the left button (drag by holding: the finger then moves the held button, a title bar follows).
     * The activity calls this once, that long after a single finger went down. Returns true when the button went down (give feedback).
     */
    fun holdCheck(time: Long): Boolean {
        if (fingers.size != 1 || maxFingers != 1 || dragging || holdFired || scrolling) return false
        if (travelled >= slop || time - gestureStart < HOLD_MS - 20) return false
        holdFired = true
        dragging = true
        sink.button(PRIMARY, true)
        return true
    }

    /** Call about every 16 ms while it returns true: advances the fling. */
    fun tick(time: Long): Boolean {
        if (!flingActive) return false
        val dt = (time - flingLast).coerceIn(0, 50)
        flingLast = time
        val decay = Math.pow(0.995, dt.toDouble()).toFloat() // per ms
        vx *= decay
        vy *= decay
        emitScroll(vx * dt, vy * dt)
        if (Math.hypot(vx.toDouble(), vy.toDouble()) * 1000 < 40 * density) flingActive = false
        return flingActive
    }

    val flinging get() = flingActive

    companion object {
        const val PRIMARY = 1   // MotionEvent.BUTTON_PRIMARY
        const val SECONDARY = 2 // MotionEvent.BUTTON_SECONDARY
        /** a finger held still this long (ms) holds the left button */
        const val HOLD_MS = 450L
        /** a two-finger tap (right click) may take this long, from the first finger down to the last up: real fingers land and lift a little apart */
        const val TWO_FINGER_TAP_MS = 450L
        /** scroll units (Wayland axis value) per finger pixel */
        const val SCROLL_GAIN = 0.6f
    }
}
