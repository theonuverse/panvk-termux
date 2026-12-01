import com.termux.wayland.KeyboardPolicy as K

var failed = 0
fun check(name: String, ok: Boolean) { println((if (ok) "ok   " else "FAIL ") + name); if (!ok) failed++ }

fun main() {
    check("a short still single-finger touch is a tap", K.isTap(120, 4f, 10f, 1))
    check("a long press, a drag or two fingers are not", !K.isTap(600, 2f, 10f, 1) && !K.isTap(100, 40f, 10f, 1) && !K.isTap(100, 2f, 10f, 2))
    check("a tap that turned a text field on opens the keyboard", K.showAfterTap(true, 0, enabledAtMs = 1_050, tapDownMs = 1_000))
    check("a field that was already on before the tap does not (focusing a window must not pop it up)", !K.showAfterTap(true, 0, enabledAtMs = 200, tapDownMs = 1_000))
    check("the client may enable slightly before the finger lands (the press focused it)", K.showAfterTap(true, 0, enabledAtMs = 900, tapDownMs = 1_000))
    check("no text input, no keyboard", !K.showAfterTap(false, 0, 1_050, 1_000))
    check("a tap in a terminal always opens it", K.showAfterTap(true, K.PURPOSE_TERMINAL, enabledAtMs = 10, tapDownMs = 1_000))
    check("a keyboard the user hid stays hidden: a later tap elsewhere does not bring it back", !K.showAfterTap(true, 0, enabledAtMs = 1_050, tapDownMs = 9_000))
    println(if (failed == 0) "all ok" else "$failed failed")
    if (failed != 0) System.exit(1)
}
