package com.moh.companion.notify

import com.moh.companion.net.MohEnvelope
import com.moh.companion.net.MohJson
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class AgentActivityTest {

    private fun envelope(name: String, payload: String) =
        MohEnvelope(name = name, payload = MohJson.instance.parseToJsonElement(payload))

    private fun turn(type: String, sid: String = "s1") =
        envelope(NotifyMapper.EVENT, """{"type":"$type","sid":"$sid"}""")

    @Test
    fun roundStartsWorkAndDoneStopsIt() {
        val activity = AgentActivity()
        assertFalse(activity.busy)
        assertTrue(activity.onEvent(turn("round")))
        assertTrue(activity.busy)
        assertFalse(activity.onEvent(turn("delta")))
        assertTrue(activity.onEvent(turn("done")))
        assertFalse(activity.busy)
    }

    @Test
    fun turnEndAlsoStopsWork() {
        val activity = AgentActivity()
        activity.onEvent(turn("round"))
        assertTrue(activity.onEvent(turn("turn_end")))
        assertFalse(activity.busy)
    }

    @Test
    fun workContinuesUntilEverySessionFinishes() {
        val activity = AgentActivity()
        activity.onEvent(turn("round", "s1"))
        activity.onEvent(turn("round", "s2"))
        activity.onEvent(turn("done", "s1"))
        assertTrue(activity.busy)
        activity.onEvent(turn("done", "s2"))
        assertFalse(activity.busy)
    }

    @Test
    fun repeatedRoundOfTheSameSessionIsNoChange() {
        val activity = AgentActivity()
        assertTrue(activity.onEvent(turn("round")))
        assertFalse(activity.onEvent(turn("round")))
    }

    @Test
    fun ignoresFramesThatAreNotAgentEvents() {
        val activity = AgentActivity()
        assertFalse(activity.onEvent(envelope("queue_updated", """{"type":"round","sid":"s1"}""")))
        assertFalse(activity.busy)
    }

    @Test
    fun resetClearsWorkAndReportsIt() {
        val activity = AgentActivity()
        activity.onEvent(turn("round"))
        assertTrue(activity.reset())
        assertFalse(activity.busy)
        assertFalse(activity.reset())
    }
}
