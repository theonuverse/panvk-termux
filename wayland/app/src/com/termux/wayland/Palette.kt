package com.termux.wayland

import android.content.Context
import android.content.res.Configuration
import android.os.Build

/** Material 3 colours for the plain-View screens: the system's Material You colours on Android 12+, else the launcher's indigo palette. */
class Palette(private val c: Context) {
    val dark = (c.resources.configuration.uiMode and Configuration.UI_MODE_NIGHT_MASK) == Configuration.UI_MODE_NIGHT_YES
    private fun sys(id: Int) = c.getColor(id)
    private val dyn = Build.VERSION.SDK_INT >= 31
    val surface: Int; val tile: Int; val onSurface: Int; val onVariant: Int; val primary: Int; val onPrimary: Int; val primaryContainer: Int; val onPrimaryContainer: Int; val track: Int
    init {
        if (dyn) {
            surface = sys(if (dark) android.R.color.system_neutral1_900 else android.R.color.system_neutral1_10)
            tile = sys(if (dark) android.R.color.system_neutral2_800 else android.R.color.system_neutral2_100)
            onSurface = sys(if (dark) android.R.color.system_neutral1_100 else android.R.color.system_neutral1_900)
            onVariant = sys(if (dark) android.R.color.system_neutral2_200 else android.R.color.system_neutral2_700)
            primary = sys(if (dark) android.R.color.system_accent1_200 else android.R.color.system_accent1_600)
            onPrimary = sys(if (dark) android.R.color.system_accent1_800 else android.R.color.system_accent1_0)
            primaryContainer = sys(if (dark) android.R.color.system_accent1_700 else android.R.color.system_accent1_100)
            onPrimaryContainer = sys(if (dark) android.R.color.system_accent1_100 else android.R.color.system_accent1_900)
            track = sys(if (dark) android.R.color.system_neutral2_600 else android.R.color.system_neutral2_300)
        } else if (dark) {
            surface = 0xFF121318.toInt(); tile = 0xFF1F1F25.toInt(); onSurface = 0xFFE4E1E9.toInt(); onVariant = 0xFFC6C5D0.toInt()
            primary = 0xFFB9C3FF.toInt(); onPrimary = 0xFF08218F.toInt(); primaryContainer = 0xFF2536B1.toInt(); onPrimaryContainer = 0xFFDDE1FF.toInt(); track = 0xFF45464F.toInt()
        } else {
            surface = 0xFFFBF8FF.toInt(); tile = 0xFFEFEDF5.toInt(); onSurface = 0xFF1B1B21.toInt(); onVariant = 0xFF45464F.toInt()
            primary = 0xFF3A4FD1.toInt(); onPrimary = 0xFFFFFFFF.toInt(); primaryContainer = 0xFFDDE1FF.toInt(); onPrimaryContainer = 0xFF00105B.toInt(); track = 0xFFC6C5D0.toInt()
        }
    }
}
