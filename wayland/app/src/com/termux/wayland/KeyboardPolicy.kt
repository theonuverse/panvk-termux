package com.termux.wayland

/**
 * When the soft keyboard opens by itself. Android's own rule: a tap on a text field opens it, nothing else does. The compositor tells the app
 * when a client's text input turns on (`ImeBridge.enabledAtMs`); the keyboard opens only if a *tap* caused that, so focusing a window, scrolling,
 * dragging a window or tapping the panel never pops it up, and a keyboard the user hid stays hidden until the next tap on a field.
 * A terminal (text-input purpose "terminal") is the exception: a tap in a terminal always means typing. Pure Kotlin, host-tested.
 */
object KeyboardPolicy {
    /** zwp_text_input_v3 content_purpose "terminal" */
    const val PURPOSE_TERMINAL = 13
    /** the client enables its text input a little after the press that focused the field; allow that much before the finger went down */
    private const val LEAD_MS = 150L
    /** how long a touch may last and still be a tap */
    const val TAP_MS = 350L
    /** wait this long after the finger lifts: the client needs a moment to react to the click */
    const val SETTLE_MS = 250L

    fun isTap(durationMs: Long, travelPx: Float, slopPx: Float, fingers: Int) = fingers == 1 && durationMs < TAP_MS && travelPx <= slopPx

    /** After a tap that went down at `tapDownMs` (uptime): should the keyboard open now? */
    fun showAfterTap(enabled: Boolean, purpose: Int, enabledAtMs: Long, tapDownMs: Long): Boolean =
        enabled && (purpose == PURPOSE_TERMINAL || enabledAtMs >= tapDownMs - LEAD_MS)
}
