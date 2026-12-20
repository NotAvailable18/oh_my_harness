package com.moh.companion.net

import org.junit.Assert.assertEquals
import org.junit.Assert.fail
import org.junit.Test

class BackoffTest {

    @Test
    fun doublesFromHalfSecondAndCapsAtThirtySeconds() {
        val actual = (0..8).map { Backoff.delayMs(it) }
        assertEquals(listOf(500L, 1000L, 2000L, 4000L, 8000L, 16000L, 30000L, 30000L, 30000L), actual)
    }

    @Test
    fun hugeAttemptStaysAtCap() {
        assertEquals(30_000L, Backoff.delayMs(1_000_000))
    }

    @Test
    fun rejectsNegativeAttempt() {
        try {
            Backoff.delayMs(-1)
            fail("expected IllegalArgumentException")
        } catch (e: IllegalArgumentException) {
            // ожидаемо
        }
    }
}
