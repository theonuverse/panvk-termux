package com.termux.wayland

import android.content.Context
import android.view.InputDevice
import java.util.Locale

/** Picks the keyboard layout the compositor uses: the language of a hardware keyboard if Android knows it, else the phone's language. */
object Layouts {
    /** layout ids the compositor embeds (core/data/layouts) */
    val ids = listOf("us", "us-intl", "dvorak", "gb", "de", "fr", "es", "it", "tr", "br", "se", "pl")

    fun forLocale(l: Locale): String = when (l.language) {
        "de" -> "de"
        "fr" -> "fr"
        "es" -> "es"
        "it" -> "it"
        "tr" -> "tr"
        "pt" -> "br"
        "sv" -> "se"
        "pl" -> "pl"
        "en" -> if (l.country == "GB" || l.country == "IE") "gb" else "us"
        else -> "us"
    }

    /** The layout for the attached hardware keyboard (its language tag), else for the phone's locale; a saved choice wins. */
    fun pick(context: Context): String {
        val saved = context.getSharedPreferences("settings", Context.MODE_PRIVATE).getString("layout", null)
        if (saved != null && saved in ids) return saved
        // InputDevice.getKeyboardLanguageTag() exists from Android 14; the build compiles against an older android.jar, so it is called by reflection
        val tag = InputDevice.getDeviceIds().asSequence().mapNotNull { InputDevice.getDevice(it) }
            .firstOrNull { !it.isVirtual && it.keyboardType == InputDevice.KEYBOARD_TYPE_ALPHABETIC }
            ?.let { runCatching { InputDevice::class.java.getMethod("getKeyboardLanguageTag").invoke(it) as? String }.getOrNull() }
        return forLocale(if (tag != null) Locale.forLanguageTag(tag) else Locale.getDefault())
    }

    fun apply(context: Context) = Native.setLayout(pick(context))
}
