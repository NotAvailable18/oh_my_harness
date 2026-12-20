package com.moh.companion.ui.chat

import com.moh.companion.net.dto.SessionMeta
import org.junit.Assert.assertEquals
import org.junit.Test
import java.time.Instant
import java.time.ZoneId

class ChatFormatTest {

    private val utc = ZoneId.of("UTC")

    @Test
    fun tokensUseCompactUnits() {
        assertEquals("0", ChatFormat.tokens(0))
        assertEquals("532", ChatFormat.tokens(532))
        assertEquals("4.2k", ChatFormat.tokens(4_200))
        assertEquals("12k", ChatFormat.tokens(12_000))
        assertEquals("1.25M", ChatFormat.tokens(1_250_000))
    }

    @Test
    fun durationsAndRates() {
        assertEquals("", ChatFormat.duration(0))
        assertEquals("850мс", ChatFormat.duration(850))
        assertEquals("2.4с", ChatFormat.duration(2_400))
        assertEquals("—", ChatFormat.rate(0.0))
        assertEquals("42.5 ток/с", ChatFormat.rate(42.46))
    }

    @Test
    fun shortCutsWithEllipsis() {
        assertEquals("abc", ChatFormat.short("abc", 5))
        assertEquals("abcde…", ChatFormat.short("abcdefgh", 5))
    }

    @Test
    fun sessionDateShowsTimeForToday() {
        val now = Instant.parse("2026-12-19T12:00:00Z")
        assertEquals("10:05", ChatFormat.sessionDate("2026-12-19T10:05:00Z", now, utc))
        assertEquals("18.12", ChatFormat.sessionDate("2026-12-18T23:59:00Z", now, utc))
        assertEquals("", ChatFormat.sessionDate("не дата", now, utc))
    }

    @Test
    fun sessionSubtitleSkipsMissingParts() {
        val now = Instant.parse("2026-12-19T12:00:00Z")
        val meta = SessionMeta(
            id = "s",
            messages = 12,
            estTokens = 3_400,
            updatedAt = "2026-12-19T10:05:00Z",
            model = "deepseek-chat",
        )
        assertEquals("12 сообщ. · ~3.4k ток · 10:05 · deepseek-chat", ChatFormat.sessionSubtitle(meta, now, utc))

        val bare = meta.copy(updatedAt = "", model = null)
        assertEquals("12 сообщ. · ~3.4k ток", ChatFormat.sessionSubtitle(bare, now, utc))
    }
}
