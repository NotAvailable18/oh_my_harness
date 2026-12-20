package com.moh.companion.notify

import com.moh.companion.data.local.EventLog
import com.moh.companion.net.MohEnvelope
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class EventLogTest {

    private fun env(seq: Long, ts: Long = seq, name: String = "moh://event") =
        MohEnvelope(seq = seq, ts = ts, name = name)

    @Test
    fun keepsOnlyTheLast200Entries() {
        val log = EventLog()
        for (seq in 1L..250L) assertTrue(log.append(env(seq)))
        val entries = log.entries.value
        assertEquals(200, entries.size)
        assertEquals(51L, entries.first().seq)
        assertEquals(250L, entries.last().seq)
    }

    @Test
    fun replayedFrameIsNotAppended() {
        val log = EventLog()
        assertTrue(log.append(env(1)))
        assertFalse(log.append(env(1)))
        assertEquals(1, log.entries.value.size)
    }

    @Test
    fun clearEmptiesFeedButKeepsTheReplayWatermark() {
        val log = EventLog()
        for (seq in 1L..3L) log.append(env(seq))
        log.clear()
        assertTrue(log.entries.value.isEmpty())
        assertFalse(log.append(env(2)))
        assertTrue(log.append(env(4)))
    }

    @Test
    fun syntheticFramesWithZeroSeqAreAlwaysAppended() {
        val log = EventLog()
        assertTrue(log.append(env(seq = 0, ts = 10, name = MohEnvelope.LAGGED)))
        assertTrue(log.append(env(seq = 0, ts = 10, name = MohEnvelope.LAGGED)))
        assertEquals(2, log.entries.value.size)
    }
}
