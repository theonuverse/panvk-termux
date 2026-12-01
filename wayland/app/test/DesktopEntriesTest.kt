import com.termux.wayland.AppEntry
import com.termux.wayland.DesktopEntries as D

var failed = 0
fun check(name: String, ok: Boolean) { println((if (ok) "ok   " else "FAIL ") + name); if (!ok) failed++ }

fun main() {
    val mousepad = D.parse("[Desktop Entry]\nType=Application\nName=Mousepad\nName[de]=Textbearbeiter\nExec=mousepad %F\nCategories=GTK;Utility;TextEditor;\n")
    check("a normal application", mousepad == AppEntry("Mousepad", "mousepad", listOf("GTK", "Utility", "TextEditor")))
    check("hidden, terminal programs and non-applications are skipped",
        D.parse("[Desktop Entry]\nName=X\nExec=x\nNoDisplay=true\n") == null && D.parse("[Desktop Entry]\nName=X\nExec=htop\nTerminal=true\n") == null &&
        D.parse("[Desktop Entry]\nType=Link\nName=X\nURL=http://x\n") == null && D.parse("[Desktop Entry]\nName=NoCommand\n") == null)
    check("only the Desktop Entry group counts", D.parse("[Desktop Action new]\nName=Other\nExec=other\n[Desktop Entry]\nName=Real\nExec=real\n")?.name == "Real")
    check("placeholders are removed, a literal percent stays", D.cleanExec("firefox --new-window %u") == "firefox --new-window" && D.cleanExec("printf 100%% done %f") == "printf 100% done")
    val e = listOf(AppEntry("Browser", "b", listOf("Network", "WebBrowser")), AppEntry("Term", "t", listOf("System", "TerminalEmulator")), AppEntry("Files", "f", listOf("Utility", "FileManager")), AppEntry("Odd", "o", listOf("Foo")))
    check("sections follow the main category", D.section(e[0]) == "Internet" && D.section(e[1]) == "System" && D.section(e[3]) == "Other")
    check("grouped in menu order with Other last", D.grouped(e).map { it.first } == listOf("Internet", "System", "Accessories", "Other"))
    check("quick entries: terminal, files, browser", D.quick(e).map { it.name } == listOf("Term", "Files", "Browser"))
    println(if (failed == 0) "all ok" else "$failed failed")
    if (failed != 0) System.exit(1)
}
