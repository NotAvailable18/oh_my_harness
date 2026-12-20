package com.moh.companion.notify

import com.moh.companion.net.MohEnvelope
import com.moh.companion.net.MohJson
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class NotifyMapperTest {

    private fun notify(payload: String) = MohEnvelope(
        seq = 1,
        ts = 0,
        name = NotifyMapper.NOTIFY,
        payload = MohJson.instance.parseToJsonElement(payload),
    )

    private fun event(payload: String) = MohEnvelope(
        seq = 2,
        ts = 0,
        name = NotifyMapper.EVENT,
        payload = MohJson.instance.parseToJsonElement(payload),
    )

    @Test
    fun mapsEveryNotifyEventByName() {
        for (category in NotifyCategory.entries) {
            val env = notify("""{"event":"${category.event}","kind":"answer","title":"t","body":"b"}""")
            assertEquals(category, NotifyMapper.categoryOf(env))
        }
    }

    @Test
    fun nineCategoriesMatchThePlan() {
        assertEquals(
            listOf(
                "turn_done", "turn_error", "question", "secretary_question", "secretary_done",
                "secretary_error", "task_done", "task_progress", "task_error",
            ),
            NotifyCategory.entries.map { it.event },
        )
    }

    @Test
    fun fallsBackToKindWhenEventIsMissing() {
        val expected = mapOf(
            "answer" to NotifyCategory.TURN_DONE,
            "error" to NotifyCategory.TURN_ERROR,
            "question" to NotifyCategory.QUESTION,
            "task" to NotifyCategory.TASK_PROGRESS,
        )
        for ((kind, category) in expected) {
            assertEquals(category, NotifyMapper.categoryOf(notify("""{"kind":"$kind","title":"t"}""")))
        }
        assertNull(NotifyMapper.categoryOf(notify("""{"kind":"tool","title":"t"}""")))
    }

    @Test
    fun unknownEventIsNotNotifiedEvenWithKnownKind() {
        assertNull(NotifyMapper.categoryOf(notify("""{"event":"queue_updated","kind":"answer"}""")))
    }

    @Test
    fun doneWithErrorMapsToTurnError() {
        assertEquals(
            NotifyCategory.TURN_ERROR,
            NotifyMapper.categoryOf(event("""{"type":"done","error":"boom","sid":"s1"}""")),
        )
    }

    @Test
    fun doneWithoutErrorIsNotNotified() {
        assertNull(NotifyMapper.categoryOf(event("""{"type":"done","error":null,"sid":"s1"}""")))
        assertNull(NotifyMapper.categoryOf(event("""{"type":"done","error":"","sid":"s1"}""")))
        assertNull(NotifyMapper.categoryOf(event("""{"type":"done","sid":"s1"}""")))
    }

    @Test
    fun streamingAndSilentEventsAreNotNotified() {
        val types = listOf("delta", "reasoning", "tool_start", "tool_end", "round", "round_end", "turn_end", "question")
        for (type in types) {
            assertNull("type=$type", NotifyMapper.categoryOf(event("""{"type":"$type","sid":"s1"}""")))
        }
    }

    @Test
    fun busNamesWithoutNotificationsAreIgnored() {
        val names = listOf("queue_updated", "task_started", "plan_updated", "tts_audio", "skills_changed", "moh://lagged")
        for (name in names) {
            val env = MohEnvelope(name = name, payload = MohJson.instance.parseToJsonElement("{}"))
            assertNull("name=$name", NotifyMapper.categoryOf(env))
        }
    }

    @Test
    fun nonObjectPayloadIsIgnored() {
        val env = MohEnvelope(name = NotifyMapper.NOTIFY, payload = MohJson.instance.parseToJsonElement("\"text\""))
        assertNull(NotifyMapper.categoryOf(env))
    }
}
