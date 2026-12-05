package com.termux.wayland

import android.view.Surface

/** JNI bridge to libtwl_core.so (core/src/android.rs). */
object Native {
    init { System.loadLibrary("twl_core") }

    /** scale: output scale in 120ths (240 = 2.0); the logical size clients see is the pixel size divided by it */
    external fun start(socketPath: String, width: Int, height: Int, scale: Int): Boolean
    external fun stop()
    /** How many Wayland clients are connected */
    external fun clientCount(): Int
    /** Input method text: committed, being composed (empty clears), deleted around the cursor, composition finished. */
    external fun imeCommit(text: String)
    external fun typeText(text: String)
    external fun imeComposing(text: String, cursor: Int)
    external fun imeDelete(before: Int, after: Int)
    external fun imeFinish()
    /** The Android clipboard text changed: it becomes the Wayland selection. */
    external fun clipboardFromAndroid(text: String)
    /** The Android clipboard changed: these items (mime type, bytes: text/plain, text/html, image/png) become the Wayland selection. */
    external fun clipboardDataFromAndroid(mimes: Array<String>, data: Array<ByteArray>)
    /** A window manager command: window:next|prev|close|maximize|minimize|fullscreen|snap-left|snap-right, workspace:1..4, switcher:open|next|commit|cancel */
    external fun wm(cmd: String)
    /** The keyboard layout, an id of the embedded layouts (us, us-intl, dvorak, gb, de, fr, es, it, tr, br, se, pl) */
    external fun setLayout(id: String)
    /** A mouse or trackpad is in use (draw the pointer image) or only touch (do not) */
    external fun showCursor(on: Boolean)
    /** The display's refresh rate in millihertz (wl_output.mode, presentation feedback) */
    external fun refreshRate(mhz: Int)
    external fun windowChanged(surface: Surface, width: Int, height: Int, scale: Int)
    /** Blocks until the swapchain is destroyed. */
    external fun windowLost()
    external fun pointerMotion(x: Float, y: Float)
    external fun pointerButton(androidButton: Int, pressed: Boolean)
    /** Motion of the captured pointer (View.requestPointerCapture), in pixels */
    external fun pointerRelative(dx: Float, dy: Float)
    external fun pointerAxis(dx: Float, dy: Float)
    external fun key(androidKeyCode: Int, pressed: Boolean)
    /** Trackpad gesture. kind: 0 swipe, 1 pinch, 2 hold. phase: 0 begin (a = fingers), 1 update (a,b = dx,dy pixels; c = scale; d = rotation degrees), 2 end, 3 cancelled */
    external fun gesture(kind: Int, phase: Int, a: Float, b: Float, c: Float, d: Float)
    /** The stylus. phase: 0 hover, 1 down, 2 move, 3 up, 4 out; pressure 0..1; tilt degrees; buttons: bit 0 first barrel button, bit 1 second */
    external fun stylus(eraser: Boolean, phase: Int, x: Float, y: Float, pressure: Float, tiltX: Float, tiltY: Float, buttons: Int)
    /** action: 0 down, 1 move, 2 up */
    external fun touch(action: Int, id: Int, x: Float, y: Float)
}
