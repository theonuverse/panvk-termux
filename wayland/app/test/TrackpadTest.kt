import com.termux.pave.Trackpad

class Rec : Trackpad.Sink {
    val log = ArrayList<String>()
    var sx = 0f; var sy = 0f
    override fun motion(x: Float, y: Float) { log.add("m"); }
    override fun button(button: Int, pressed: Boolean) { log.add("b$button${if (pressed) "d" else "u"}") }
    override fun scroll(dx: Float, dy: Float) { sx += dx; sy += dy; log.add("s") }
    val gestures = ArrayList<String>()
    override fun gesture(kind: Int, phase: Int, a: Float, b: Float, c: Float, d: Float) { gestures.add("$kind:$phase") }
}

var failed = 0
fun check(name: String, ok: Boolean) { println((if (ok) "ok   " else "FAIL ") + name); if (!ok) failed++ }
fun buttons(r: Rec) = r.log.filter { it.startsWith("b") }

fun main() {
    fun mk(): Pair<Trackpad, Rec> { val r = Rec(); val t = Trackpad(r, 1f); t.width = 1000; t.height = 2000; t.place(500f, 1000f); r.log.clear(); return t to r }

    run { val (t, r) = mk(); t.down(1, 100f, 100f, 0); t.up(1, 100)
        check("tap = left click", buttons(r) == listOf("b1d", "b1u")) }
    run { val (t, r) = mk(); t.down(1, 100f, 100f, 0); t.up(1, 400)
        check("slow press is not a tap", buttons(r).isEmpty()) }
    run { val (t, r) = mk(); t.down(1, 100f, 100f, 0)
        check("a finger held still presses the button after 450 ms", t.holdCheck(460) && buttons(r) == listOf("b1d"))
        t.move(1, 160f, 140f, 500); t.up(1, 700)
        check("moving drags with the button held, lifting releases it, no extra click", buttons(r) == listOf("b1d", "b1u")) }
    run { val (t, r) = mk(); t.down(1, 100f, 100f, 0); t.move(1, 150f, 100f, 100)
        check("a finger that moved first does not hold", !t.holdCheck(460) && buttons(r).isEmpty()) }
    run { val (t, r) = mk(); t.down(1, 100f, 100f, 0)
        check("too early does not hold", !t.holdCheck(200) && buttons(r).isEmpty()) }
    run { val (t, r) = mk(); t.down(1, 100f, 100f, 0); t.down(2, 300f, 100f, 50)
        check("two fingers never hold", !t.holdCheck(460) && buttons(r).isEmpty()) }
    run { val (t, r) = mk(); t.down(1, 100f, 100f, 0); t.move(1, 112f, 106f, 20); t.down(2, 300f, 100f, 80); t.move(2, 306f, 104f, 120); t.up(1, 300); t.up(2, 340)
        check("a loose two-finger tap (staggered, a little jitter, 340 ms) is a right click", buttons(r) == listOf("b2d", "b2u")) }
    run { val (t, r) = mk(); t.down(1, 100f, 100f, 0); t.down(2, 300f, 100f, 40); t.move(1, 100f, 160f, 80); t.move(2, 300f, 160f, 80); t.move(1, 100f, 260f, 120); t.move(2, 300f, 260f, 120); t.up(1, 200); t.up(2, 210)
        check("two fingers that scrolled are not a right click", buttons(r).isEmpty()) }
    run { val (t, r) = mk(); t.down(1, 100f, 100f, 0); t.move(1, 150f, 100f, 16); t.up(1, 40)
        check("moved finger moves pointer, no click", buttons(r).isEmpty() && t.x > 500f && t.y == 1000f) }
    run { val (slow, _) = mk(); slow.down(1, 100f, 100f, 0); for (i in 1..10) slow.move(1, 100f + i * 30, 100f, i * 100L)
        val (fast, _) = mk(); fast.down(1, 100f, 100f, 0); fast.move(1, 400f, 100f, 8)
        check("no acceleration: slow and fast move the pointer the same way", Math.abs(slow.x - fast.x) <= 30f && fast.x == 500f + 300f) }
    run { val (t, r) = mk(); t.down(1, 0f, 0f, 0); t.move(1, 2000f, 5000f, 16)
        check("pointer clamped to the output", t.x == 999f && t.y == 1999f) }
    run { val (t, r) = mk(); t.down(1, 100f, 100f, 0); t.up(1, 50); r.log.clear()
        t.down(1, 102f, 100f, 150); t.move(1, 200f, 100f, 170); t.move(1, 260f, 100f, 190); t.up(1, 300)
        check("tap + drag holds left button", buttons(r) == listOf("b1d", "b1u") && t.x > 500f && r.log.indexOf("m") > r.log.indexOf("b1d")) }
    run { val (t, r) = mk(); t.down(1, 100f, 100f, 0); t.up(1, 50); r.log.clear()
        t.down(1, 100f, 100f, 150); t.up(1, 200)
        check("double tap = press+release again", buttons(r) == listOf("b1d", "b1u")) }
    run { val (t, r) = mk(); t.down(1, 100f, 100f, 0); t.up(1, 50); r.log.clear()
        t.down(1, 600f, 900f, 100); t.up(1, 150)
        check("tap far away is a new tap, not a drag", buttons(r) == listOf("b1d", "b1u")) }
    run { val (t, r) = mk(); t.down(1, 100f, 100f, 0); t.down(2, 200f, 100f, 5); t.up(2, 60); t.up(1, 70)
        check("two-finger tap = right click", buttons(r) == listOf("b2d", "b2u")) }
    run { val (t, r) = mk(); t.down(1, 100f, 100f, 0); t.down(2, 200f, 100f, 5)
        for (i in 1..10) { t.move(1, 100f, 100f + i * 10, 10 + i * 16L); t.move(2, 200f, 100f + i * 10, 10 + i * 16L) }
        check("two-finger drag down scrolls (negative = content follows)", r.sy < 0f && r.sx == 0f && buttons(r).isEmpty() && t.x == 500f) }
    run { val (t, r) = mk(); t.down(1, 100f, 100f, 0); t.down(2, 200f, 100f, 5)
        for (i in 1..10) { t.move(1, 100f, 100f + i * 20, 10 + i * 16L); t.move(2, 200f, 100f + i * 20, 10 + i * 16L) }
        t.up(2, 175); t.up(1, 176)
        val before = r.sy; var now = 176L; var n = 0
        while (t.tick(now) && n < 2000) { now += 16; n++ }
        check("fast flick flings and ends", before != r.sy && n > 3 && n < 2000 && !t.flinging) }
    run { val (t, r) = mk(); t.down(1, 100f, 100f, 0); t.down(2, 200f, 100f, 5)
        for (i in 1..10) { t.move(1, 100f, 100f + i, 10 + i * 100L); t.move(2, 200f, 100f + i, 10 + i * 100L) }
        t.up(2, 1100); t.up(1, 1101)
        check("slow scroll does not fling", !t.flinging) }
    run { val (t, r) = mk(); t.down(1, 100f, 100f, 0); t.up(1, 40); t.down(1, 100f, 100f, 100); t.cancel()
        check("cancel releases a held button", buttons(r).last() == "b1u") }
    run { val (t, r) = mk(); t.down(1, 400f, 500f, 0); t.down(2, 600f, 500f, 5)
        for (i in 1..8) { t.move(1, 400f - i * 15, 500f, 10 + i * 16L); t.move(2, 600f + i * 15, 500f, 10 + i * 16L) }
        t.up(2, 200); t.up(1, 210)
        check("spreading two fingers is a pinch, not a scroll", r.gestures.first() == "1:0" && r.gestures.contains("1:1") && r.gestures.last() == "1:2" && r.sy == 0f && buttons(r).isEmpty()) }
    run { val (t, r) = mk(); t.down(1, 400f, 500f, 0); t.down(2, 600f, 500f, 5)
        for (i in 1..10) { t.move(1, 400f, 500f + i * 12, 10 + i * 16L); t.move(2, 600f, 500f + i * 12, 10 + i * 16L) }
        check("moving two fingers together is no pinch", r.gestures.isEmpty() && r.sy != 0f) }
    run { val (t, r) = mk(); t.swipeMove(3, 100f, 100f); t.swipeMove(3, 130f, 100f); t.swipeEnd()
        check("three-finger swipe: begin, update, end", r.gestures == listOf("0:0", "0:1", "0:2")) }
    run { val (t, r) = mk(); t.swipeMove(3, 100f, 100f); t.cancel()
        check("cancel ends a swipe as cancelled", r.gestures == listOf("0:0", "0:3")) }
    println(if (failed == 0) "all ok" else "$failed failed")
    if (failed != 0) System.exit(1)
}
