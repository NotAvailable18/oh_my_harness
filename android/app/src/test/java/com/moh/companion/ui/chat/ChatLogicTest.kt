package com.moh.companion.ui.chat

import com.moh.companion.net.MohException
import com.moh.companion.net.dto.Block
import com.moh.companion.net.dto.ContextReport
import com.moh.companion.net.dto.MohEvent
import com.moh.companion.net.dto.QuestionItem
import com.moh.companion.net.dto.SessionMetrics
import com.moh.companion.net.dto.TurnStats
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.put
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class ChatLogicTest {

    private val sid = "s1"

    private fun reduce(live: LiveTurn, event: MohEvent, now: Long = 0L): LiveTurn =
        ChatLogic.reduceLive(live, event, now)

    @Test
    fun deltaAccumulatesAndRateWaitsForWarmup() {
        var live = LiveTurn(startedAt = 0L)
        live = reduce(live, MohEvent.Delta(text = "abcd", sid = sid), now = 500L)
        assertEquals("abcd", live.answer)
        assertEquals(0.0, live.rate, 0.0)

        live = reduce(live, MohEvent.Delta(text = "efgh", sid = sid), now = 4000L)
        assertEquals("abcdefgh", live.answer)
        // 8 символов = 2 токена за 4 секунды
        assertEquals(0.5, live.rate, 1e-9)
    }

    @Test
    fun liveRateIsNullBeforeWarmup() {
        assertNull(ChatLogic.liveRate(answerChars = 100, elapsedMs = 1500))
        assertEquals(2.5, ChatLogic.liveRate(answerChars = 40, elapsedMs = 4000)!!, 1e-9)
    }

    @Test
    fun toolEndFinishesLastRunningCallWithSameName() {
        var live = reduce(LiveTurn(), MohEvent.ToolStart(name = "exec", arguments = "{}", sid = sid))
        live = reduce(live, MohEvent.ToolStart(name = "exec", arguments = "{\"a\":1}", sid = sid))
        live = reduce(live, MohEvent.ToolEnd(name = "exec", ok = false, ms = 320, output = "ERROR: x", sid = sid))

        assertEquals(2, live.tools.size)
        assertFalse(live.tools[0].done)
        val finished = live.tools[1]
        assertTrue(finished.done)
        assertFalse(finished.ok)
        assertEquals(320L, finished.ms)
        assertEquals("ERROR: x", finished.output)
    }

    @Test
    fun questionAnsweredFromAnotherClientClosesOnlyThatItem() {
        val items = listOf(
            QuestionItem(id = "q1", question = "Цвет?", options = listOf("красный", "синий")),
            QuestionItem(id = "q2", question = "Размер?", options = listOf("S", "M")),
        )
        var live = reduce(LiveTurn(), MohEvent.Question(id = "call-1", items = items, sid = sid))
        assertFalse(live.questions.single().closed)

        live = reduce(live, MohEvent.QuestionAnswered(qid = "q1", answer = "синий", sid = sid))
        val question = live.questions.single()
        assertEquals("синий", question.items[0].answer)
        assertNull(question.items[1].answer)
        assertFalse(question.closed)

        live = reduce(live, MohEvent.QuestionAnswered(qid = "q2", answer = "M", sid = sid))
        assertTrue(live.questions.single().closed)
    }

    @Test
    fun compactStartNoticeIsReplacedByResult() {
        var live = reduce(LiveTurn(), MohEvent.CompactStart(messages = 12, sid = sid))
        assertEquals(listOf("сжимаю контекст: 12 сообщений…"), live.notices)

        live = reduce(
            live,
            MohEvent.CompactEnd(messages = 12, freedTokens = 900, summaryTokens = 120, ms = 800, sid = sid),
        )
        assertEquals(listOf("✓ контекст сжат: 12 → конспект ~120 ток."), live.notices)
    }

    @Test
    fun turnEndStoresSummaryAndDoneIsIgnoredByReducer() {
        val stats = TurnStats(totalMs = 2500, completionTokens = 80, rounds = 2, toolCalls = 3, providerTokPerSec = 31.0)
        val live = reduce(LiveTurn(), MohEvent.TurnEnd(stats = stats, sid = sid))
        assertEquals(2500L, live.turnStats!!.totalMs)
        assertEquals(31.0, live.turnStats!!.tokPerSec, 1e-9)

        val unchanged = reduce(live, MohEvent.Done(error = null, sid = sid))
        assertEquals(live, unchanged)
    }

    @Test
    fun timelineMapsHistoryBlocksWithStableKeys() {
        val blocks = listOf(
            Block(
                kind = "user",
                text = "вопрос",
                meta = buildJsonObject {
                    put(
                        "attachments",
                        JsonArray(
                            listOf(
                                buildJsonObject {
                                    put("kind", "image")
                                    put("name", "a.png")
                                    put("mime", "image/png")
                                    put("size", 3L)
                                    put("data", "AAE=")
                                },
                            ),
                        ),
                    )
                },
            ),
            Block(kind = "reasoning", text = "думаю"),
            Block(kind = "answer", text = "**ответ**"),
            Block(
                kind = "tool",
                meta = buildJsonObject {
                    put("name", "read_file")
                    put("arguments", "{}")
                    put("done", true)
                    put("ok", false)
                    put("output", "ERROR: нет файла")
                },
            ),
            Block(kind = "compact", text = "контекст сжат: 4 сообщений", meta = null),
            Block(
                kind = "turn",
                meta = buildJsonObject {
                    put("total_ms", 1500L)
                    put("completion_tokens", 40L)
                    put("rounds", 2L)
                    put("steps", 3L)
                    put("tok_per_sec", 12.5)
                },
            ),
            Block(kind = "unknown_kind", text = "пропускается"),
        )

        val items = ChatLogic.timelineFromBlocks(blocks)

        assertEquals(6, items.size)
        val user = items[0] as ChatItem.User
        assertEquals("h0", user.key)
        assertEquals("вопрос", user.text)
        assertEquals("a.png", user.attachments.single().name)
        assertEquals("image", user.attachments.single().kind)

        assertEquals("думаю", (items[1] as ChatItem.Reasoning).text)
        assertEquals("**ответ**", (items[2] as ChatItem.Answer).text)

        val tool = items[3] as ChatItem.Tool
        assertEquals("read_file", tool.name)
        assertTrue(tool.done)
        assertFalse(tool.ok)

        val compact = items[4] as ChatItem.Notice
        assertTrue(compact.compact)
        assertTrue(compact.text.startsWith("⤓ "))

        val turn = (items[5] as ChatItem.Turn).summary
        assertEquals(1500L, turn.totalMs)
        assertEquals(3L, turn.toolCalls)
        assertEquals(12.5, turn.tokPerSec, 1e-9)
    }

    @Test
    fun toolWithoutDoneFlagDefaultsToFinished() {
        val items = ChatLogic.timelineFromBlocks(
            listOf(Block(kind = "tool", meta = buildJsonObject { put("name", "x") })),
        )
        val tool = items.single() as ChatItem.Tool
        assertTrue(tool.done)
        assertTrue(tool.ok)
    }

    @Test
    fun buildRowsShowsThinkingOnlyWhileRunningWithoutContent() {
        val timeline = listOf(ChatItem.Answer("h0", "старый ответ"))

        val waiting = ChatLogic.buildRows(timeline, LiveTurn(), running = true)
        assertTrue(waiting.last() is ChatItem.Thinking)

        val streaming = LiveTurn(answer = "новое")
        val rows = ChatLogic.buildRows(timeline, streaming, running = true)
        assertFalse(rows.any { it is ChatItem.Thinking })
        assertEquals("live-answer", rows.last().key)

        val idle = ChatLogic.buildRows(timeline, LiveTurn(), running = false)
        assertEquals(timeline, idle)
    }

    @Test
    fun composeAnswerJoinsPicksAndCustomText() {
        assertEquals("красный, синий, свой", ChatLogic.composeAnswer(listOf("красный", "синий"), " свой "))
        assertEquals("S", ChatLogic.composeAnswer(listOf("S"), ""))
        assertNull(ChatLogic.composeAnswer(emptyList(), "   "))
    }

    @Test
    fun contextStatPrefersMetricsThenReport() {
        val metrics = SessionMetrics(contextBudget = 10_000, contextTokens = 2_500)
        val stat = ChatLogic.contextStat(metrics, report = null)
        assertEquals(25, stat.percent)
        assertEquals(10_000L, stat.budget)

        val reportOnly = ContextReport(system = 100, tools = 200, messages = 700, budget = 4_000)
        val fromReport = ChatLogic.contextStat(SessionMetrics(), reportOnly)
        assertEquals(1_000L, fromReport.used)
        assertEquals(25, fromReport.percent)

        val overflow = ChatLogic.contextStat(SessionMetrics(contextBudget = 100, contextTokens = 500), null)
        assertEquals(100, overflow.percent)
    }

    @Test
    fun cachePercentIsCappedByPromptTokens() {
        assertEquals(50, ChatLogic.cachePercent(promptTokens = 200, cachedTokens = 100))
        assertEquals(100, ChatLogic.cachePercent(promptTokens = 100, cachedTokens = 300))
        assertEquals(0, ChatLogic.cachePercent(promptTokens = 0, cachedTokens = 10))
    }

    @Test
    fun turnRateUsesProviderThenAnswerTiming() {
        assertEquals(42.0, ChatLogic.turnRate(TurnStats(providerTokPerSec = 42.0)), 1e-9)
        // (completion - reasoning) * 1000 / answer_ms
        val estimated = TurnStats(completionTokens = 300, reasoningTokens = 100, answerMs = 4000)
        assertEquals(50.0, ChatLogic.turnRate(estimated), 1e-9)
        assertEquals(0.0, ChatLogic.turnRate(TurnStats()), 0.0)
    }

    @Test
    fun describeErrorMapsBridgeFailuresToRussian() {
        assertTrue(ChatLogic.describeError(MohException.Offline()).startsWith("Нет связи"))
        assertTrue(ChatLogic.describeError(MohException.Unauthorized()).startsWith("Доступ к ПК отозван"))
        assertEquals("занят", ChatLogic.describeError(MohException.Server(409, "занят")))
        assertEquals("Ошибка ПК (HTTP 502).", ChatLogic.describeError(MohException.Server(502, "")))
        assertEquals("Неизвестная ошибка.", ChatLogic.describeError(IllegalStateException("")))
    }
}
