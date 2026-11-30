import com.termux.wayland.StickyKeys
import com.termux.wayland.StickyKeys.Companion.ALT
import com.termux.wayland.StickyKeys.Companion.CTRL

var failed = 0
fun check(name: String, ok: Boolean) { println((if (ok) "ok   " else "FAIL ") + name); if (!ok) failed++ }

fun main() {
    fun mk(): Pair<StickyKeys, ArrayList<String>> { val l = ArrayList<String>(); return StickyKeys { c, d -> l.add("$c${if (d) "d" else "u"}") } to l }
    run { val (s, l) = mk(); s.tapModifier(CTRL); s.pressKey(31)
        check("ctrl+c: ctrl down, key, ctrl up", l == listOf("113d", "31d", "31u", "113u") && !s.active) }
    run { val (s, l) = mk(); s.tapModifier(CTRL); s.tapModifier(CTRL); s.pressKey(31); s.pressKey(31)
        check("second tap locks: ctrl stays for several keys", l == listOf("113d", "31d", "31u", "31d", "31u") && s.state(CTRL) == StickyKeys.State.LOCK) }
    run { val (s, l) = mk(); s.tapModifier(CTRL); s.tapModifier(CTRL); s.tapModifier(CTRL)
        check("third tap releases", l == listOf("113d", "113u") && !s.active) }
    run { val (s, l) = mk(); s.tapModifier(CTRL); s.tapModifier(ALT); s.pressKey(61)
        check("two modifiers both used up", l == listOf("113d", "57d", "61d", "61u", "113u", "57u") || l == listOf("113d", "57d", "61d", "61u", "57u", "113u")) }
    run { val (s, l) = mk(); s.tapModifier(CTRL); s.afterKey()
        check("hardware key uses up an armed modifier", l == listOf("113d", "113u")) }
    run { val (s, l) = mk(); s.tapModifier(CTRL); s.tapModifier(CTRL); s.afterKey()
        check("a locked modifier survives hardware keys", s.state(CTRL) == StickyKeys.State.LOCK && l == listOf("113d")) }
    run { val (s, l) = mk(); s.tapModifier(CTRL); s.tapModifier(ALT); s.tapModifier(ALT); s.releaseAll()
        check("releaseAll lets go of everything", !s.active && l.count { it.endsWith("u") } == 2) }
    check("char to key", StickyKeys.keyForChar('c') == 31 && StickyKeys.keyForChar('C') == 31 && StickyKeys.keyForChar('0') == 7 && StickyKeys.keyForChar('é') == null)
    println(if (failed == 0) "all ok" else "$failed failed")
    if (failed != 0) System.exit(1)
}
