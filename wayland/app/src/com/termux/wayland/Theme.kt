package com.termux.wayland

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
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext

/** Material 3 Expressive theme: the system's Material You colours (Android 12+), the indigo palette of the PanPlay launcher otherwise; expressive spring motion. */
@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
fun TwlTheme(content: @Composable () -> Unit) {
    val dark = isSystemInDarkTheme()
    val ctx = LocalContext.current
    val scheme = when {
        Build.VERSION.SDK_INT >= 31 -> if (dark) dynamicDarkColorScheme(ctx) else dynamicLightColorScheme(ctx)
        dark -> darkColorScheme(primary = Color(0xFFB9C3FF), primaryContainer = Color(0xFF2536B1), surface = Color(0xFF121318), surfaceContainer = Color(0xFF1F1F25))
        else -> lightColorScheme(primary = Color(0xFF3A4FD1), primaryContainer = Color(0xFFDDE1FF), surface = Color(0xFFFBF8FF), surfaceContainer = Color(0xFFEFEDF5))
    }
    MaterialExpressiveTheme(colorScheme = scheme, motionScheme = MotionScheme.expressive(), content = content)
}
