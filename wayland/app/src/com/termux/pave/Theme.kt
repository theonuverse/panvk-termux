package com.termux.pave

import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.MaterialExpressiveTheme
import androidx.compose.material3.MotionScheme
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.graphics.Color

/** The appearance the user chose in Settings: "system" (follow Android), "light" or "dark" (SharedPreferences "settings", key "theme"). */
object ThemeState {
    var mode by mutableStateOf("system")

    fun load(ctx: android.content.Context) {
        mode = ctx.getSharedPreferences("settings", android.content.Context.MODE_PRIVATE).getString("theme", "system") ?: "system"
    }

    fun set(ctx: android.content.Context, m: String) {
        ctx.getSharedPreferences("settings", android.content.Context.MODE_PRIVATE).edit().putString("theme", m).apply()
        mode = m
    }
}

/** Whether the theme is dark now: the chosen mode, else Android's. */
@Composable
fun themeIsDark(): Boolean = when (ThemeState.mode) {
    "dark" -> true
    "light" -> false
    else -> isSystemInDarkTheme()
}

/**
 * Material 3 Expressive theme in the colours of Termux itself (black and grey, white marks, like the Termux and Termux:X11 icons), the same on every
 * phone: no wallpaper colours. Expressive spring motion.
 */
@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
fun TwlTheme(content: @Composable () -> Unit) {
    val scheme = if (themeIsDark()) {
        darkColorScheme(
            primary = Color(0xFFE0E0E0), onPrimary = Color(0xFF1C1C1C), primaryContainer = Color(0xFF3A3A3A), onPrimaryContainer = Color(0xFFFFFFFF),
            secondary = Color(0xFFA8A8A8), onSecondary = Color(0xFF1C1C1C), secondaryContainer = Color(0xFF2E2E2E), onSecondaryContainer = Color(0xFFE0E0E0),
            tertiary = Color(0xFFA8A8A8), background = Color(0xFF000000), onBackground = Color(0xFFE6E6E6),
            surface = Color(0xFF000000), onSurface = Color(0xFFE6E6E6), surfaceVariant = Color(0xFF2A2A2A), onSurfaceVariant = Color(0xFFBDBDBD),
            surfaceContainerLowest = Color(0xFF000000), surfaceContainerLow = Color(0xFF111111), surfaceContainer = Color(0xFF1C1C1C),
            surfaceContainerHigh = Color(0xFF262626), surfaceContainerHighest = Color(0xFF303030), outline = Color(0xFF8A8A8A), outlineVariant = Color(0xFF3A3A3A),
        )
    } else {
        lightColorScheme(
            primary = Color(0xFF1C1C1C), onPrimary = Color(0xFFFFFFFF), primaryContainer = Color(0xFFE0E0E0), onPrimaryContainer = Color(0xFF1C1C1C),
            secondary = Color(0xFF616161), onSecondary = Color(0xFFFFFFFF), secondaryContainer = Color(0xFFEDEDED), onSecondaryContainer = Color(0xFF1C1C1C),
            tertiary = Color(0xFF616161), background = Color(0xFFFAFAFA), onBackground = Color(0xFF1C1C1C),
            surface = Color(0xFFFAFAFA), onSurface = Color(0xFF1C1C1C), surfaceVariant = Color(0xFFE8E8E8), onSurfaceVariant = Color(0xFF4A4A4A),
            surfaceContainerLowest = Color(0xFFFFFFFF), surfaceContainerLow = Color(0xFFF4F4F4), surfaceContainer = Color(0xFFEEEEEE),
            surfaceContainerHigh = Color(0xFFE8E8E8), surfaceContainerHighest = Color(0xFFE0E0E0), outline = Color(0xFF757575), outlineVariant = Color(0xFFCFCFCF),
        )
    }
    MaterialExpressiveTheme(colorScheme = scheme, motionScheme = MotionScheme.expressive(), content = content)
}
