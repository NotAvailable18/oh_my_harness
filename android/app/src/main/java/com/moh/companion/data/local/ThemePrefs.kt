package com.moh.companion.data.local

import android.content.Context
import androidx.datastore.core.DataStore
import androidx.datastore.preferences.core.Preferences
import androidx.datastore.preferences.core.edit
import androidx.datastore.preferences.core.stringPreferencesKey
import androidx.datastore.preferences.preferencesDataStore
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.map

private val Context.themeDataStore: DataStore<Preferences> by preferencesDataStore(name = "theme_prefs")

/** Режим темы, выбранный пользователем. SYSTEM — следовать тёмной теме телефона. */
enum class ThemeMode(val storageKey: String, val label: String) {
    SYSTEM("system", "Системная"),
    LIGHT("light", "Светлая"),
    DARK("dark", "Тёмная");

    /** Тёмная ли тема для этого режима при данной системной настройке. */
    fun isDark(systemDark: Boolean): Boolean = when (this) {
        SYSTEM -> systemDark
        LIGHT -> false
        DARK -> true
    }

    companion object {
        /** Пустое или неизвестное значение означает SYSTEM. */
        fun fromStorageKey(key: String?): ThemeMode = entries.firstOrNull { it.storageKey == key } ?: SYSTEM
    }
}

/** Локальная настройка темы в DataStore. На ПК не отправляется. */
class ThemePrefs(context: Context) {
    private val store = context.applicationContext.themeDataStore
    private val keyMode = stringPreferencesKey("theme_mode")

    val flow: Flow<ThemeMode> = store.data.map { prefs -> ThemeMode.fromStorageKey(prefs[keyMode]) }

    suspend fun set(mode: ThemeMode) {
        store.edit { it[keyMode] = mode.storageKey }
    }
}
