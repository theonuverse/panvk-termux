package com.termux.pave

import android.os.Build
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.MaterialExpressiveTheme
import androidx.compose.material3.MotionScheme
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.dynamicDarkColorScheme
import androidx.compose.material3.dynamicLightColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.platform.LocalContext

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
 * Material 3 Expressive with the phone's dynamic (wallpaper) colours and expressive spring motion, as in kvmdroid's `Theme.kt`.
 * Before Android 12 there are no dynamic colours: Material's own.
 */
@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
fun TwlTheme(content: @Composable () -> Unit) {
    val context = LocalContext.current
    val dark = themeIsDark()
    val colors = when {
        Build.VERSION.SDK_INT >= Build.VERSION_CODES.S -> if (dark) dynamicDarkColorScheme(context) else dynamicLightColorScheme(context)
        else -> if (dark) darkColorScheme() else lightColorScheme()
    }
    MaterialExpressiveTheme(colorScheme = colors, motionScheme = MotionScheme.expressive(), content = content)
}
