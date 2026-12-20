package com.moh.companion.net

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class MohSocketRelocationTest {

    @Test
    fun relocationIsNotDueWithoutFailures() {
        assertFalse(MohSocket.isRelocationDue(0))
    }

    @Test
    fun relocationIsDueOnEveryThirdConsecutiveFailure() {
        assertEquals(3, MohSocket.RELOCATE_AFTER_FAILURES)
        val due = (0..12).filter { MohSocket.isRelocationDue(it) }
        assertEquals(listOf(3, 6, 9, 12), due)
    }

    @Test
    fun earlyFailuresDoNotTriggerRelocation() {
        assertFalse(MohSocket.isRelocationDue(1))
        assertFalse(MohSocket.isRelocationDue(2))
        assertFalse(MohSocket.isRelocationDue(4))
        assertTrue(MohSocket.isRelocationDue(3))
    }
}
