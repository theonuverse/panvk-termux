package com.termux.wayland

import android.os.Handler
import android.os.Looper

/** What the active Wayland text input wants (zwp_text_input_v3), as reported by the compositor. cursor/anchor are UTF-8 byte offsets. */
data class ImeState(val enabled: Boolean, val purpose: Int, val hint: Int, val text: String, val cursor: Int, val anchor: Int)

/** The compositor reports the active text input here (through JNI, on its own thread); the view reacts on the main thread. */
object ImeBridge {
    @Volatile var state = ImeState(false, 0, 0, "", 0, 0)
        private set
    @Volatile var view: ImeSurfaceView? = null
    private val main = Handler(Looper.getMainLooper())

    @JvmStatic
    fun onState(enabled: Boolean, purpose: Int, hint: Int, text: String, cursor: Int, anchor: Int) {
        val old = state
        val new = ImeState(enabled, purpose, hint, text, cursor, anchor)
        state = new
        main.post { view?.onImeState(old, new) }
    }
}
