package com.moh.companion.notify

import com.moh.companion.net.MohEnvelope
import com.moh.companion.net.MohJson
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import java.time.Instant
import java.time.ZoneId

class EventSummaryTest {

    private fun env(name: String, payload: String, seq: Long = 1, ts: Long = 0) =
        MohEnvelope(seq = seq, ts = ts, name = name, payload = MohJson.instance.parseToJsonElement(payload))

    @Test
    fun notifySummaryJoinsTitleAndBody() {
        assertEquals("Ответ готов: Готово", EventSummary.of(env(NotifyMapper.NOTIFY, """{"title":"Ответ готов","body":"Готово"}""")))
    }

    @Test
    fun eventSummaryShowsTypeAndFirstDetail() {
        assertEquals("done · error: boom", EventSummary.of(env(NotifyMapper.EVENT, """{"type":"done","error":"boom","sid":"s1"}""")))
        assertEquals("delta · text: привет", EventSummary.of(env(NotifyMapper.EVENT, """{"type":"delta","text":"привет"}""")))
    }

    @Test
    fun typeOnlyEventHasNoDetail() {
        assertEquals("turn_end", EventSummary.of(env(NotifyMapper.EVENT, """{"type":"turn_end","sid":"s1"}""")))
    }

    @Test
    fun laggedShowsMissedCount() {
        assertEquals("пропущено кадров: 3", EventSummary.of(env(MohEnvelope.LAGGED, """{"missed":3,"reason":"gap"}""")))
    }

    @Test
    fun payloadWithoutTypeIsShownAsJson() {
        assertEquals("""{"id":5}""", EventSummary.of(env("task_updated", """{"id":5}""")))
    }

    @Test
    fun whitespaceCollapsesAndEmptyBecomesDash() {
        assertEquals("a b", EventSummary.of(env(NotifyMapper.NOTIFY, """{"title":"a\n\n  b"}""")))
        assertEquals("—", EventSummary.of(env(NotifyMapper.NOTIFY, "{}")))
    }

    @Test
    fun longSummaryIsClippedWithEllipsis() {
        val long = "а".repeat(300)
        val summary = EventSummary.of(env(NotifyMapper.NOTIFY, """{"title":"t","body":"$long"}"""))
        assertEquals(140, summary.length)
        assertTrue(summary.endsWith("…"))
    }

    @Test
    fun feedIsNewestFirstWithFormattedTime() {
        val utc = ZoneId.of("UTC")
        val ts = Instant.parse("2026-01-02T03:04:05Z").toEpochMilli()
        val rows = EventFeed.rows(
            listOf(env("a", "{}", seq = 1, ts = 0), env("b", "{}", seq = 2, ts = ts)),
            utc,
        )
        assertEquals(listOf("b", "a"), rows.map { it.name })
        assertEquals("02.01 03:04:05", rows[0].time)
        assertEquals("—", rows[1].time)
    }
}
