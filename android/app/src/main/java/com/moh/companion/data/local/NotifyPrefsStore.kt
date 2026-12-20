package com.moh.companion.data.local

import android.content.Context
import androidx.datastore.core.DataStore
import androidx.datastore.preferences.core.Preferences
import androidx.datastore.preferences.core.booleanPreferencesKey
import androidx.datastore.preferences.core.edit
import androidx.datastore.preferences.core.intPreferencesKey
import androidx.datastore.preferences.preferencesDataStore
import com.moh.companion.notify.NotifyCategory
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.map

private val Context.notifyDataStore: DataStore<Preferences> by preferencesDataStore(name = "notify_prefs")

/** Настройки уведомлений: мастер, категории, тихие часы, «не уведомлять, пока открыто». */
data class NotifyPrefs(
    val masterEnabled: Boolean = true,
    val categories: Map<NotifyCategory, Boolean> = NotifyCategory.entries.associateWith { it.defaultEnabled },
    val quietEnabled: Boolean = false,
    /** Минуты от полуночи. Интервал может переходить через полночь. */
    val quietFromMinutes: Int = 23 * 60,
    val quietToMinutes: Int = 7 * 60,
    val suppressWhenOpen: Boolean = true,
) {
    fun isEnabled(category: NotifyCategory): Boolean = categories[category] ?: category.defaultEnabled
}

class NotifyPrefsStore(context: Context) {
    private val store = context.applicationContext.notifyDataStore

    val flow: Flow<NotifyPrefs> = store.data.map { it.toPrefs() }

    suspend fun setMaster(enabled: Boolean) {
        store.edit { it[KEY_MASTER] = enabled }
    }

    suspend fun setCategory(category: NotifyCategory, enabled: Boolean) {
        store.edit { it[booleanPreferencesKey("cat_${category.event}")] = enabled }
    }

    suspend fun setQuiet(enabled: Boolean, fromMinutes: Int, toMinutes: Int) {
        store.edit { p ->
            p[KEY_QUIET_ENABLED] = enabled
            p[KEY_QUIET_FROM] = fromMinutes
            p[KEY_QUIET_TO] = toMinutes
        }
    }

    suspend fun setSuppressWhenOpen(enabled: Boolean) {
        store.edit { it[KEY_SUPPRESS_OPEN] = enabled }
    }

    private fun Preferences.toPrefs(): NotifyPrefs = NotifyPrefs(
        masterEnabled = this[KEY_MASTER] ?: true,
        categories = NotifyCategory.entries.associateWith { c ->
            this[booleanPreferencesKey("cat_${c.event}")] ?: c.defaultEnabled
        },
        quietEnabled = this[KEY_QUIET_ENABLED] ?: false,
        quietFromMinutes = this[KEY_QUIET_FROM] ?: (23 * 60),
        quietToMinutes = this[KEY_QUIET_TO] ?: (7 * 60),
        suppressWhenOpen = this[KEY_SUPPRESS_OPEN] ?: true,
    )

    companion object {
        private val KEY_MASTER = booleanPreferencesKey("master")
        private val KEY_QUIET_ENABLED = booleanPreferencesKey("quiet_enabled")
        private val KEY_QUIET_FROM = intPreferencesKey("quiet_from")
        private val KEY_QUIET_TO = intPreferencesKey("quiet_to")
        private val KEY_SUPPRESS_OPEN = booleanPreferencesKey("suppress_when_open")
    }
}
