package com.termux.wayland

/** The choices the settings screen offers and how a saved value maps onto them (pure Kotlin, host-tested). */
object SettingsModel {
    /** scale in 120ths; 0 = automatic (display density) */
    val scales = listOf(0, 120, 150, 180, 210, 240, 300, 360)
    val speeds = listOf(0.5f, 0.75f, 1f, 1.5f, 2f, 3f)
    val modes = listOf("full", "floating", "tiling")
    val touchModes = listOf("direct", "trackpad")

    fun scaleLabel(s: Int) = if (s == 0) "Automatic" else "${s * 100 / 120} %"
    fun speedLabel(v: Float) = "${Math.round(v * 100)} %"
    fun modeLabel(m: String) = when (m) { "full" -> "Full screen apps"; "floating" -> "Floating windows"; "tiling" -> "Tiling"; else -> m }
    fun modeShort(m: String) = when (m) { "full" -> "Full screen"; "floating" -> "Floating"; "tiling" -> "Tiling"; else -> m }
    fun touchLabel(m: String) = if (m == "trackpad") "Trackpad" else "Direct touch"

    /** index of the option closest to a saved value (a scale a client chose may not be in the list) */
    fun nearest(options: List<Int>, v: Int): Int =
        if (v == 0) 0 else options.indices.drop(1).minByOrNull { Math.abs(options[it] - v) } ?: 0
    fun nearestSpeed(v: Float): Int = speeds.indices.minByOrNull { Math.abs(speeds[it] - v) } ?: 2
}
