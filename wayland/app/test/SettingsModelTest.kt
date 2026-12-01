import com.termux.wayland.SettingsModel as M

var failed = 0
fun check(name: String, ok: Boolean) { println((if (ok) "ok   " else "FAIL ") + name); if (!ok) failed++ }

fun main() {
    check("automatic scale stays at index 0", M.nearest(M.scales, 0) == 0)
    check("exact scale", M.scales[M.nearest(M.scales, 240)] == 240)
    check("odd scale from wlr-randr snaps to the closest", M.scales[M.nearest(M.scales, 225)] == 210 || M.scales[M.nearest(M.scales, 225)] == 240)
    check("scale labels", M.scaleLabel(0) == "Automatic" && M.scaleLabel(180) == "150 %")
    check("speed 1.0 is the default index", M.speeds[M.nearestSpeed(1f)] == 1f)
    check("speed snaps", M.speeds[M.nearestSpeed(1.6f)] == 1.5f)
    check("speed label", M.speedLabel(0.75f) == "75 %")
    check("mode labels", M.modes.all { M.modeLabel(it) != it })
    if (failed > 0) { println("$failed failed"); System.exit(1) }
    println("all ok")
}
