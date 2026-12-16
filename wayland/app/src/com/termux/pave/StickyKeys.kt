package com.termux.pave

/**
 * Sticky modifiers of the keys panel. Pure Kotlin (no Android types), tested by `app/test/StickyKeysTest.kt`.
 * Tapping a modifier arms it for the next key (ONCE); tapping it again locks it (LOCK); a third tap releases it.
 * The modifier is held down towards the compositor from the first tap, so Ctrl+click and Ctrl+key typed on the
 * soft keyboard both work; a ONCE modifier is released after the next ordinary key.
 * Key codes are Android `KeyEvent` codes (Native.key maps them to evdev).
 */
class StickyKeys(private val sink: (code: Int, down: Boolean) -> Unit) {
    enum class State { OFF, ONCE, LOCK }

    private val state = HashMap<Int, State>()

    fun state(code: Int) = state[code] ?: State.OFF

    /** told after every change, so the panel can redraw */
    var onChange: () -> Unit = {}

    /** any modifier held by the panel */
    val active get() = state.values.any { it != State.OFF }

    fun tapModifier(code: Int) {
        when (state(code)) {
            State.OFF -> { state[code] = State.ONCE; sink(code, true) }
            State.ONCE -> state[code] = State.LOCK
            State.LOCK -> { state[code] = State.OFF; sink(code, false) }
        }
        onChange()
    }

    /** An ordinary key from the bar: pressed and released with the armed modifiers held. */
    fun pressKey(code: Int) {
        sink(code, true)
        sink(code, false)
        afterKey()
    }

    /** An ordinary key went out some other way (hardware keyboard): armed modifiers are used up. */
    fun afterKey() {
        for ((m, s) in state.entries.toList()) {
            if (s == State.ONCE) { state[m] = State.OFF; sink(m, false); onChange() }
        }
    }

    fun releaseAll() {
        for ((m, s) in state.entries.toList()) if (s != State.OFF) sink(m, false)
        state.clear()
        onChange()
    }

    companion object {
        const val CTRL = 113   // KEYCODE_CTRL_LEFT
        const val ALT = 57     // KEYCODE_ALT_LEFT
        const val SHIFT = 59   // KEYCODE_SHIFT_LEFT
        const val SUPER = 117  // KEYCODE_META_LEFT

        fun isModifier(code: Int) = code in intArrayOf(CTRL, ALT, SHIFT, SUPER, 114, 58, 60, 118)

        /** The key that types a character on a US-style layout, for Ctrl+letter from the soft keyboard (null = no plain key). */
        fun keyForChar(c: Char): Int? = when (c) {
            in 'a'..'z' -> 29 + (c - 'a')
            in 'A'..'Z' -> 29 + (c - 'A')
            in '0'..'9' -> 7 + (c - '0')
            ' ' -> 62
            else -> null
        }
    }
}
