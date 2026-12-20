package com.moh.companion.notify

import com.moh.companion.data.local.NotifyPrefs
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class NotifyPolicyTest {

    private fun prefs(
        master: Boolean = true,
        quiet: Boolean = false,
        from: Int = 23 * 60,
        to: Int = 7 * 60,
        suppressWhenOpen: Boolean = true,
        overrides: Map<NotifyCategory, Boolean> = emptyMap(),
    ) = NotifyPrefs(
        masterEnabled = master,
        categories = NotifyCategory.entries.associateWith { overrides[it] ?: it.defaultEnabled },
        quietEnabled = quiet,
        quietFromMinutes = from,
        quietToMinutes = to,
        suppressWhenOpen = suppressWhenOpen,
    )

    private val noon = 12 * 60
    private val lateNight = 23 * 60 + 30

    @Test
    fun defaultsFollowThePlan() {
        val p = prefs()
        assertTrue(p.isEnabled(NotifyCategory.TURN_DONE))
        assertTrue(p.isEnabled(NotifyCategory.QUESTION))
        assertFalse(p.isEnabled(NotifyCategory.SECRETARY_DONE))
        assertFalse(p.isEnabled(NotifyCategory.TASK_PROGRESS))
    }

    @Test
    fun masterSwitchBlocksEverything() {
        for (category in NotifyCategory.entries) {
            assertFalse(NotifyPolicy.shouldPost(category, prefs(master = false), noon, appVisible = false))
        }
    }

    @Test
    fun disabledCategoryIsBlockedOthersPass() {
        val p = prefs(overrides = mapOf(NotifyCategory.TURN_DONE to false))
        assertFalse(NotifyPolicy.shouldPost(NotifyCategory.TURN_DONE, p, noon, appVisible = false))
        assertTrue(NotifyPolicy.shouldPost(NotifyCategory.TURN_ERROR, p, noon, appVisible = false))
    }

    @Test
    fun suppressWhenAppIsOpen() {
        assertFalse(NotifyPolicy.shouldPost(NotifyCategory.TURN_DONE, prefs(), noon, appVisible = true))
        assertTrue(NotifyPolicy.shouldPost(NotifyCategory.TURN_DONE, prefs(suppressWhenOpen = false), noon, appVisible = true))
    }

    @Test
    fun quietHoursOvernightSuppressOnlyNonQuestionCategories() {
        val quiet = prefs(quiet = true)
        assertFalse(NotifyPolicy.shouldPost(NotifyCategory.TURN_DONE, quiet, lateNight, appVisible = false))
        assertFalse(NotifyPolicy.shouldPost(NotifyCategory.TURN_DONE, quiet, 6 * 60 + 59, appVisible = false))
        assertTrue(NotifyPolicy.shouldPost(NotifyCategory.TURN_DONE, quiet, 7 * 60, appVisible = false))
        assertTrue(NotifyPolicy.shouldPost(NotifyCategory.TURN_DONE, quiet, noon, appVisible = false))
        assertTrue(NotifyPolicy.shouldPost(NotifyCategory.QUESTION, quiet, lateNight, appVisible = false))
        assertFalse(NotifyPolicy.shouldPost(NotifyCategory.SECRETARY_QUESTION, quiet, lateNight, appVisible = false))
    }

    @Test
    fun quietHoursDisabledDoNotSuppress() {
        assertTrue(NotifyPolicy.shouldPost(NotifyCategory.TURN_DONE, prefs(quiet = false), lateNight, appVisible = false))
    }

    @Test
    fun quietHoursIntervalsWithoutMidnight() {
        assertTrue(NotifyPolicy.inQuietHours(12 * 60, 9 * 60, 17 * 60))
        assertFalse(NotifyPolicy.inQuietHours(18 * 60, 9 * 60, 17 * 60))
        assertFalse(NotifyPolicy.inQuietHours(12 * 60, 12 * 60, 12 * 60))
    }

    @Test
    fun recentKeysSuppressDuplicatesWithinWindow() {
        var now = 0L
        val recent = RecentKeys(windowMs = 10_000, clock = { now })
        assertTrue(recent.firstSeen("TURN_ERROR|s1"))
        now = 5_000
        assertFalse(recent.firstSeen("TURN_ERROR|s1"))
        assertTrue(recent.firstSeen("TURN_DONE|s1"))
        now = 16_000
        assertTrue(recent.firstSeen("TURN_ERROR|s1"))
        assertEquals(true, recent.firstSeen("TURN_ERROR|s2"))
    }

    @Test
    fun quietHoursStartIsInclusiveAndEndIsExclusive() {
        val quiet = prefs(quiet = true)
        assertFalse(NotifyPolicy.shouldPost(NotifyCategory.TURN_DONE, quiet, 23 * 60, appVisible = false))
        assertTrue(NotifyPolicy.shouldPost(NotifyCategory.TURN_DONE, quiet, 23 * 60 - 1, appVisible = false))
        assertFalse(NotifyPolicy.shouldPost(NotifyCategory.TURN_DONE, quiet, 7 * 60 - 1, appVisible = false))
        assertTrue(NotifyPolicy.shouldPost(NotifyCategory.TURN_DONE, quiet, 7 * 60, appVisible = false))
    }

    @Test
    fun quietHoursWithoutMidnightBlockOnlyInsideTheWindow() {
        val daytime = prefs(quiet = true, from = 9 * 60, to = 17 * 60)
        assertFalse(NotifyPolicy.shouldPost(NotifyCategory.TURN_DONE, daytime, 12 * 60, appVisible = false))
        assertTrue(NotifyPolicy.shouldPost(NotifyCategory.TURN_DONE, daytime, 17 * 60, appVisible = false))
        assertTrue(NotifyPolicy.shouldPost(NotifyCategory.TURN_DONE, daytime, 8 * 60 + 59, appVisible = false))
    }

    @Test
    fun equalQuietBoundsMeanNoQuietHours() {
        val p = prefs(quiet = true, from = 10 * 60, to = 10 * 60)
        assertTrue(NotifyPolicy.shouldPost(NotifyCategory.TURN_DONE, p, 10 * 60, appVisible = false))
    }

    @Test
    fun questionPassesQuietHoursButNotTheOpenAppRule() {
        val quiet = prefs(quiet = true)
        assertTrue(NotifyPolicy.shouldPost(NotifyCategory.QUESTION, quiet, lateNight, appVisible = false))
        // ответ на вопрос уже виден в открытом приложении: не публикуем даже вопрос
        assertFalse(NotifyPolicy.shouldPost(NotifyCategory.QUESTION, quiet, lateNight, appVisible = true))
    }

    @Test
    fun openAppRuleAppliesToEveryCategory() {
        for (category in NotifyCategory.entries) {
            assertFalse("category=$category", NotifyPolicy.shouldPost(category, prefs(), noon, appVisible = true))
        }
    }

    @Test
    fun openAppRuleCanBeSwitchedOff() {
        val p = prefs(suppressWhenOpen = false)
        assertTrue(NotifyPolicy.shouldPost(NotifyCategory.QUESTION, p, noon, appVisible = true))
        assertTrue(NotifyPolicy.shouldPost(NotifyCategory.TURN_DONE, p, noon, appVisible = true))
    }

    @Test
    fun openAppRuleIsOnByDefault() {
        assertTrue(prefs().suppressWhenOpen)
    }

    @Test
    fun quietAndOpenRulesAreIndependent() {
        val both = prefs(quiet = true, suppressWhenOpen = false)
        assertFalse(NotifyPolicy.shouldPost(NotifyCategory.TURN_DONE, both, lateNight, appVisible = true))
        val openOnly = prefs(quiet = false, suppressWhenOpen = true)
        assertFalse(NotifyPolicy.shouldPost(NotifyCategory.TURN_DONE, openOnly, noon, appVisible = true))
        assertTrue(NotifyPolicy.shouldPost(NotifyCategory.TURN_DONE, openOnly, noon, appVisible = false))
    }
}
