package com.moh.companion.ui.theme

import android.app.Activity
import android.content.Context
import android.content.ContextWrapper
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.getValue
import androidx.compose.ui.platform.LocalView
import androidx.core.view.WindowCompat
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.moh.companion.data.local.ThemeMode
import com.moh.companion.ui.LocalAppContainer

/**
 * Применяет режим темы, выбранный пользователем (системная / светлая / тёмная), поверх [MohTheme].
 * Иконки системных панелей подстраиваются под выбранную тему.
 */
@Composable
fun MohThemeHost(content: @Composable () -> Unit) {
    val container = LocalAppContainer.current
    val mode by container.themePrefs.flow.collectAsStateWithLifecycle(initialValue = ThemeMode.SYSTEM)
    val dark = mode.isDark(isSystemInDarkTheme())
    MohTheme(darkTheme = dark) {
        SystemBarStyle(dark = dark)
        content()
    }
}

@Composable
private fun SystemBarStyle(dark: Boolean) {
    val view = LocalView.current
    val window = view.context.findActivity()?.window ?: return
    SideEffect {
        val controller = WindowCompat.getInsetsController(window, view)
        controller.isAppearanceLightStatusBars = !dark
        controller.isAppearanceLightNavigationBars = !dark
    }
}

private fun Context.findActivity(): Activity? {
    var current: Context? = this
    while (current is ContextWrapper) {
        if (current is Activity) return current
        current = current.baseContext
    }
    return null
}
