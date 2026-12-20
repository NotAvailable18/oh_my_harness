package com.moh.companion.ui.theme

import android.os.Build
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.dynamicDarkColorScheme
import androidx.compose.material3.dynamicLightColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext

private val White = Color(0xFFFFFFFF)

private val FallbackDark = darkColorScheme(
    primary = MohPrimary,
    onPrimary = White,
    secondary = MohSecondary,
    onSecondary = White,
    error = MohError,
    onError = White,
    background = MohDarkBase,
    onBackground = MohTextPrimary,
    surface = MohDarkSurface,
    onSurface = MohTextPrimary,
    surfaceVariant = MohDarkSurfaceContainer,
    onSurfaceVariant = MohTextSecondary,
    surfaceContainer = MohDarkSurfaceContainer,
    surfaceContainerHigh = MohDarkSurfaceContainerHigh,
)

private val FallbackLight = lightColorScheme(
    primary = MohPrimary,
    onPrimary = White,
    secondary = MohSecondary,
    onSecondary = White,
    error = MohError,
    onError = White,
)

/** Тема Moh: динамические цвета на Android 12+, иначе палитра проекта. Тёмная тема — по системе. */
@Composable
fun MohTheme(
    darkTheme: Boolean = isSystemInDarkTheme(),
    dynamicColor: Boolean = true,
    content: @Composable () -> Unit,
) {
    val context = LocalContext.current
    val colorScheme = when {
        dynamicColor && Build.VERSION.SDK_INT >= Build.VERSION_CODES.S ->
            if (darkTheme) dynamicDarkColorScheme(context) else dynamicLightColorScheme(context)
        darkTheme -> FallbackDark
        else -> FallbackLight
    }
    MaterialTheme(colorScheme = colorScheme, content = content)
}
