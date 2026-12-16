package com.termux.pave

import android.os.Handler
import android.os.Looper
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.setValue

/** What the active Wayland text input wants (zwp_text_input_v3), as reported by the compositor. cursor/anchor are UTF-8 byte offsets. */
data class ImeState(val enabled: Boolean, val purpose: Int, val hint: Int, val text: String, val cursor: Int, val anchor: Int)

/** The compositor reports the active text input here (through JNI, on its own thread); the view reacts on the main thread. */
object ImeBridge {
    @Volatile var state = ImeState(false, 0, 0, "", 0, 0)
        private set
    /** uptime (ms) when the active text input last turned on or changed type: what `KeyboardPolicy` compares with the last tap */
    @Volatile var enabledAtMs = 0L
        private set
    @Volatile var view: ImeSurfaceView? = null
    /** counts the changes of [sticky], for the keys panel to redraw */
    var stickyVersion by mutableIntStateOf(0)
        private set
    /** a pointer lock/confine is active: the view captures the pointer (unbounded relative motion) */
    @Volatile var wantCapture = false
        private set
    /** modifiers armed in the keys panel; typed text and hardware keys use them up */
    val sticky = StickyKeys { code, down -> Native.key(code, down) }.also { it.onChange = { stickyVersion++ } }
    private val main = Handler(Looper.getMainLooper())

    @JvmStatic
    fun onCapture(on: Boolean) {
        wantCapture = on
        main.post { view?.applyCapture() }
    }

    @JvmStatic
    fun onState(enabled: Boolean, purpose: Int, hint: Int, text: String, cursor: Int, anchor: Int) {
        val old = state
        val new = ImeState(enabled, purpose, hint, text, cursor, anchor)
        state = new
        if (new.enabled && (!old.enabled || old.purpose != new.purpose || old.hint != new.hint)) enabledAtMs = android.os.SystemClock.uptimeMillis()
        main.post { view?.onImeState(old, new) }
    }
}
