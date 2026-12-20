package com.moh.companion.notify

import com.moh.companion.data.local.NotifyPrefs

/** Фильтр до публикации: мастер-выключатель, категория, «не уведомлять, пока открыто», тихие часы. */
object NotifyPolicy {

    fun shouldPost(category: NotifyCategory, prefs: NotifyPrefs, minuteOfDay: Int, appVisible: Boolean): Boolean {
        if (!prefs.masterEnabled) return false
        if (!prefs.isEnabled(category)) return false
        if (prefs.suppressWhenOpen && appVisible) return false
        if (prefs.quietEnabled && !category.bypassesQuietHours &&
            inQuietHours(minuteOfDay, prefs.quietFromMinutes, prefs.quietToMinutes)
        ) {
            return false
        }
        return true
    }

    /** Интервал [from, to) в минутах от полуночи; если from > to, интервал переходит через полночь. */
    fun inQuietHours(now: Int, from: Int, to: Int): Boolean = when {
        from == to -> false
        from < to -> now >= from && now < to
        else -> now >= from || now < to
    }
}

/** Окно дедупликации: одна и та же пара (ключ) не публикуется дважды за [windowMs]. */
class RecentKeys(
    private val windowMs: Long,
    private val clock: () -> Long = { System.currentTimeMillis() },
) {
    private val seen = HashMap<String, Long>()

    /** true, если ключ встречен впервые в окне. */
    @Synchronized
    fun firstSeen(key: String): Boolean {
        val now = clock()
        seen.entries.removeAll { now - it.value > windowMs }
        if (seen.containsKey(key)) return false
        seen[key] = now
        return true
    }
}
