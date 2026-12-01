package com.termux.wayland

import java.io.File

/**
 * `~/.config/termux-wayland/config` in Termux's home: the one config file shared with the `termux-wayland` command and its text UI
 * (`key=value` lines). The app shares Termux's user id, so it reads and writes it directly. Every key has a default.
 */
object TwlConfig {
    val file = File("/data/data/com.termux/files/home/.config/termux-wayland/config")
    val defaults = linkedMapOf("session" to "xfce", "autostart" to "on", "gpu" to "on", "touch" to "trackpad", "scale" to "auto", "wallpaper" to "on", "menu" to "on")

    fun parse(text: String): Map<String, String> {
        val m = LinkedHashMap(defaults)
        for (raw in text.lines()) {
            val line = raw.trim()
            if (line.isEmpty() || line.startsWith("#")) continue
            val i = line.indexOf('=')
            if (i > 0) {
                val k = line.substring(0, i).trim()
                if (k in defaults) m[k] = line.substring(i + 1).trim()
            }
        }
        return m
    }

    fun format(m: Map<String, String>): String =
        "# termux-wayland: change with `termux-wayland config set <key> <value>` or in the text UI\n" + defaults.keys.joinToString("") { "$it=${m[it] ?: defaults[it]}\n" }

    /**
     * The device test runner (wayland/smoke) turns test mode on (see [TwlConfigAndroid]): until it ends the config reads as a clean test
     * configuration (no autostart, direct touch, no wallpaper) and nothing is written, so a test run can never change the owner's file.
     */
    @Volatile var testModeCheck: () -> Boolean = { false }
    fun testMode(): Boolean = testModeCheck()

    private val testValues = mapOf("session" to "none", "autostart" to "off", "touch" to "direct", "wallpaper" to "off", "scale" to "auto", "menu" to "off")

    fun load(): Map<String, String> {
        if (testMode()) return LinkedHashMap(defaults).also { it.putAll(testValues) }
        return try { parse(file.readText()) } catch (e: Exception) { LinkedHashMap(defaults) }
    }

    fun set(key: String, value: String) {
        if (testMode()) return
        val m = load().toMutableMap()
        m[key] = value
        try { file.parentFile?.mkdirs(); file.writeText(format(m)) } catch (_: Exception) {}
    }

    fun on(key: String): Boolean = load()[key] == "on"

    /** The output scale in 120ths when the config names one (a percentage from 100 to 400); null = automatic. */
    fun scale120(m: Map<String, String> = load()): Int? = m["scale"]?.toIntOrNull()?.takeIf { it in 100..400 }?.let { it * 120 / 100 }
}
