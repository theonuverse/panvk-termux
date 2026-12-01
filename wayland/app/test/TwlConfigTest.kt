import com.termux.wayland.TwlConfig

var failed = 0
fun check(name: String, ok: Boolean) { println((if (ok) "ok   " else "FAIL ") + name); if (!ok) failed++ }

fun main() {
    check("defaults without a file", TwlConfig.parse("") == TwlConfig.defaults)
    val m = TwlConfig.parse("# c\nsession = plasma\nautostart=off\nbogus\nunknown=1\nscale=150\n")
    check("values override, unknown keys and junk are ignored", m["session"] == "plasma" && m["autostart"] == "off" && m["scale"] == "150" && m["unknown"] == null)
    check("format and parse round trip", TwlConfig.parse(TwlConfig.format(m)) == m)
    check("scale 150 is 180/120", TwlConfig.scale120(m) == 180)
    check("auto and out of range scales give null", TwlConfig.scale120(mapOf("scale" to "auto")) == null && TwlConfig.scale120(mapOf("scale" to "50")) == null)
    println(if (failed == 0) "all ok" else "$failed failed")
    if (failed != 0) System.exit(1)
}
