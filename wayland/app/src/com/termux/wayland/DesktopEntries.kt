package com.termux.wayland

import java.io.File

/** One application of the desktop menu, read from a freedesktop `.desktop` file. */
data class AppEntry(val name: String, val exec: String, val categories: List<String>)

/**
 * The applications installed in Termux (`$PREFIX/share/applications` and `~/.local/share/applications`), for the menu shown when the empty desktop is
 * right-clicked. Pure Kotlin (no Android types): `app/test/DesktopEntriesTest.kt` runs it on the host.
 */
object DesktopEntries {
    val dirs = listOf("/data/data/com.termux/files/usr/share/applications", "/data/data/com.termux/files/home/.local/share/applications").map(::File)

    /** An entry, or null for files that are not menu applications (hidden, terminal programs, links, no name or command). */
    fun parse(text: String): AppEntry? {
        var inEntry = false
        val kv = HashMap<String, String>()
        for (raw in text.lines()) {
            val line = raw.trim()
            if (line.startsWith("[")) { inEntry = line == "[Desktop Entry]"; continue }
            if (!inEntry || line.isEmpty() || line.startsWith("#")) continue
            val i = line.indexOf('=')
            if (i > 0) { val k = line.substring(0, i).trim(); if ('[' !in k) kv.putIfAbsent(k, line.substring(i + 1).trim()) }
        }
        if ((kv["Type"] ?: "Application") != "Application") return null
        if (kv["NoDisplay"] == "true" || kv["Hidden"] == "true" || kv["Terminal"] == "true") return null
        val name = kv["Name"]?.takeIf { it.isNotEmpty() } ?: return null
        val exec = cleanExec(kv["Exec"] ?: return null).takeIf { it.isNotEmpty() } ?: return null
        return AppEntry(name, exec, (kv["Categories"] ?: "").split(';').filter { it.isNotEmpty() })
    }

    /** The command without the file/URL placeholders (`%f`, `%U`, `%i`, ...); `%%` is a literal percent sign. */
    fun cleanExec(exec: String): String =
        exec.replace("%%", "\u0000").replace(Regex("%[fFuUdDnNickvm]"), "").replace("\u0000", "%").replace(Regex("\\s+"), " ").trim()

    fun scan(directories: List<File> = dirs): List<AppEntry> {
        val out = ArrayList<AppEntry>()
        for (d in directories) d.listFiles { f -> f.name.endsWith(".desktop") }?.forEach { f -> runCatching { parse(f.readText()) }.getOrNull()?.let(out::add) }
        return out.sortedBy { it.name.lowercase() }.distinctBy { it.name }
    }

    private val order = listOf(
        "Network" to "Internet", "Office" to "Office", "Graphics" to "Graphics", "AudioVideo" to "Multimedia", "Development" to "Development",
        "Game" to "Games", "Education" to "Education", "Science" to "Science", "Settings" to "Settings", "System" to "System", "Utility" to "Accessories",
    )

    /** The menu section of an entry: the first of the well-known main categories it lists, else "Other". */
    fun section(e: AppEntry): String = order.firstOrNull { it.first in e.categories }?.second ?: "Other"

    fun grouped(entries: List<AppEntry>): List<Pair<String, List<AppEntry>>> {
        val m = entries.groupBy(::section)
        val names = order.map { it.second } + "Other"
        return names.mapNotNull { n -> m[n]?.let { n to it } }
    }

    /** The entries that deserve a place at the top of the menu: a terminal, a file manager and a web browser, when installed. */
    fun quick(entries: List<AppEntry>): List<AppEntry> =
        listOf("TerminalEmulator", "FileManager", "WebBrowser").mapNotNull { c -> entries.firstOrNull { c in it.categories } }.distinct()
}
