package com.moh.companion.notify

import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class ReplayGuardTest {

    @Test
    fun newFramesAreAccepted() {
        val guard = ReplayGuard()
        assertTrue(guard.accept(1, 1_000))
        assertTrue(guard.accept(2, 1_001))
    }

    @Test
    fun replayOfSeenFrameIsRejected() {
        val guard = ReplayGuard()
        assertTrue(guard.accept(5, 1_000))
        assertFalse(guard.accept(5, 1_000))
        assertFalse(guard.accept(4, 900))
    }

    @Test
    fun restartedPcWithNewerTimestampIsAccepted() {
        val guard = ReplayGuard()
        assertTrue(guard.accept(500, 1_000))
        // seq сбросился после перезапуска ПК, ts новее
        assertTrue(guard.accept(1, 2_000))
        assertTrue(guard.accept(2, 2_001))
    }

    @Test
    fun syntheticFramesWithZeroSeqAlwaysPass() {
        val guard = ReplayGuard()
        assertTrue(guard.accept(3, 100))
        assertTrue(guard.accept(0, 50))
        assertTrue(guard.accept(0, 50))
        assertFalse(guard.accept(3, 100))
    }

    @Test
    fun rejectedFrameDoesNotMoveTheWatermark() {
        val guard = ReplayGuard()
        assertTrue(guard.accept(10, 1_000))
        assertFalse(guard.accept(10, 1_000))
        assertTrue(guard.accept(11, 1_001))
    }
}
