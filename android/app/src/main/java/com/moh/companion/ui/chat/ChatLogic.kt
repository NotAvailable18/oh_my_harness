package com.moh.companion.ui.chat

import com.moh.companion.net.MohException
import com.moh.companion.net.MohJson
import com.moh.companion.net.dto.Attachment
import com.moh.companion.net.dto.Block
import com.moh.companion.net.dto.ContextReport
import com.moh.companion.net.dto.MohEvent
import com.moh.companion.net.dto.SessionMetrics
import com.moh.companion.net.dto.TurnStats
import kotlinx.serialization.builtins.ListSerializer
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.booleanOrNull
import kotlinx.serialization.json.contentOrNull
import kotlinx.serialization.json.doubleOrNull
import kotlinx.serialization.json.longOrNull
import kotlin.math.min
import kotlin.math.roundToInt

/** Состояние контекстного бюджета для плитки и полосы. [percent] — 0..100. */
data class ContextStat(val used: Long, val budget: Long, val percent: Int)

/** Чистая логика чата: редьюсер живого хода, разбор истории, метрики, тексты ошибок. */
object ChatLogic {

    /** Оценка скорости нужна только после короткого разгона, как в ui-mobile (1.5 с). */
    private const val RATE_MIN_ELAPSED_MS = 1500L
    private const val COMPACT_PREFIX = "сжимаю контекст"

    /** Применяет событие хода к живому состоянию. [MohEvent.Done] обрабатывает ViewModel, здесь он не меняет состояние. */
    fun reduceLive(live: LiveTurn, event: MohEvent, nowMs: Long): LiveTurn = when (event) {
        is MohEvent.Round -> live.copy(round = event.round, roundMax = event.max)
        is MohEvent.Reasoning -> live.copy(reasoning = live.reasoning + event.text)
        is MohEvent.ReasoningEnd -> live.copy(reasoningMs = event.ms)
        is MohEvent.Delta -> {
            val answer = live.answer + event.text
            val rate = liveRate(answer.length, nowMs - live.startedAt) ?: live.rate
            live.copy(answer = answer, rate = rate)
        }
        is MohEvent.ToolStart -> live.copy(
            tools = live.tools + LiveTool(key = live.nextToolKey, name = event.name, arguments = event.arguments),
            nextToolKey = live.nextToolKey + 1,
        )
        is MohEvent.ToolEnd -> live.copy(tools = finishTool(live.tools, event))
        is MohEvent.Question -> live.copy(
            questions = live.questions + LiveQuestion(
                callId = event.id,
                items = event.items.map { LiveQuestionItem(item = it) },
            ),
        )
        is MohEvent.QuestionAnswered -> live.copy(questions = markAnswered(live.questions, event.qid, event.answer))
        is MohEvent.Notice -> live.copy(notices = live.notices + event.text)
        is MohEvent.CompactStart -> live.copy(
            notices = live.notices + "$COMPACT_PREFIX: ${event.messages} сообщений…",
        )
        is MohEvent.CompactEnd -> live.copy(
            notices = live.notices.filterNot { it.startsWith(COMPACT_PREFIX) } +
                "✓ контекст сжат: ${event.messages} → конспект ~${event.summaryTokens} ток.",
        )
        is MohEvent.TurnEnd -> live.copy(turnStats = summaryFromStats(event.stats))
        is MohEvent.RoundEnd,
        is MohEvent.SkillsChanged,
        is MohEvent.Done,
        is MohEvent.Unknown,
        -> live
    }

    /** Скорость по символам ответа (4 символа ≈ 1 токен). null, пока прошло мало времени. */
    fun liveRate(answerChars: Int, elapsedMs: Long): Double? {
        if (elapsedMs <= RATE_MIN_ELAPSED_MS) return null
        return (answerChars / 4.0) / (elapsedMs / 1000.0)
    }

    private fun finishTool(tools: List<LiveTool>, event: MohEvent.ToolEnd): List<LiveTool> {
        val index = tools.indexOfLast { it.name == event.name && !it.done }
        if (index < 0) return tools
        val updated = tools.toMutableList()
        updated[index] = updated[index].copy(done = true, ok = event.ok, ms = event.ms, output = event.output)
        return updated
    }

    /** Закрывает вариант с id [itemId]: ответ мог прийти с другого клиента. */
    private fun markAnswered(questions: List<LiveQuestion>, itemId: String, answer: String): List<LiveQuestion> =
        questions.map { question ->
            if (question.items.none { it.item.id == itemId }) {
                question
            } else {
                question.copy(
                    items = question.items.map { entry ->
                        if (entry.item.id == itemId && entry.answer == null) entry.copy(answer = answer) else entry
                    },
                )
            }
        }

    /** Итоги хода из живого `turn_end` (TurnStats). */
    fun summaryFromStats(stats: TurnStats): TurnSummary = TurnSummary(
        totalMs = stats.totalMs,
        ttftMs = stats.ttftMs,
        rounds = stats.rounds,
        toolCalls = stats.toolCalls,
        promptTokens = stats.promptTokens,
        completionTokens = stats.completionTokens,
        cachedTokens = stats.cachedTokens,
        tokPerSec = stats.providerTokPerSec ?: 0.0,
    )

    /** Итоги хода из строки `turn` истории (ключи timeline_blocks в session.rs). */
    fun summaryFromMeta(meta: JsonObject?): TurnSummary = TurnSummary(
        totalMs = meta.long("total_ms"),
        ttftMs = meta.long("ttft_ms"),
        rounds = meta.long("rounds"),
        toolCalls = meta.long("steps"),
        promptTokens = meta.long("prompt_tokens"),
        completionTokens = meta.long("completion_tokens"),
        cachedTokens = meta.long("cached_tokens"),
        tokPerSec = meta.double("tok_per_sec"),
    )

    /**
     * Таймлайн из блоков `load_session`. Ключи стабильны по позиции блока.
     * Неизвестные виды блоков пропускаются.
     */
    fun timelineFromBlocks(blocks: List<Block>, json: Json = MohJson.instance): List<ChatItem> {
        val out = ArrayList<ChatItem>(blocks.size)
        blocks.forEachIndexed { index, block ->
            val key = "h$index"
            val meta = block.meta
            when (block.kind) {
                "user" -> out.add(ChatItem.User(key, block.text.orEmpty(), attachmentsFrom(meta, json)))
                "answer" -> out.add(ChatItem.Answer(key, block.text.orEmpty()))
                "reasoning" -> out.add(ChatItem.Reasoning(key, block.text.orEmpty(), ms = null, live = false))
                "tool" -> out.add(
                    ChatItem.Tool(
                        key = key,
                        name = meta.str("name") ?: "tool",
                        arguments = meta.str("arguments").orEmpty(),
                        done = meta.bool("done", default = true),
                        ok = meta.bool("ok", default = true),
                        ms = meta.long("ms"),
                        output = meta.str("output").orEmpty(),
                    ),
                )
                "notice" -> out.add(ChatItem.Notice(key, block.text.orEmpty(), compact = false))
                "compact" -> out.add(ChatItem.Notice(key, "⤓ " + block.text.orEmpty(), compact = true))
                "turn" -> out.add(ChatItem.Turn(key, summaryFromMeta(meta)))
                else -> Unit
            }
        }
        return out
    }

    /**
     * Лента для показа: история плюс живой ход. «Думает…» показывается, пока ход идёт и живых данных ещё нет.
     */
    fun buildRows(timeline: List<ChatItem>, live: LiveTurn, running: Boolean): List<ChatItem> {
        val rows = ArrayList<ChatItem>(timeline.size + 8)
        rows.addAll(timeline)
        if (live.reasoning.isNotEmpty()) {
            rows.add(ChatItem.Reasoning("live-reasoning", live.reasoning, live.reasoningMs, live = true))
        }
        for (tool in live.tools) {
            rows.add(ChatItem.Tool("live-tool-${tool.key}", tool.name, tool.arguments, tool.done, tool.ok, tool.ms, tool.output))
        }
        if (live.answer.isNotEmpty()) rows.add(ChatItem.Answer("live-answer", live.answer))
        live.notices.forEachIndexed { i, text -> rows.add(ChatItem.Notice("live-notice-$i", text, compact = false)) }
        for (question in live.questions) {
            rows.add(ChatItem.Question("live-q-${question.callId}", question.callId, question.items))
        }
        live.turnStats?.let { rows.add(ChatItem.Turn("live-turn", it)) }
        if (running && !live.hasContent) rows.add(ChatItem.Thinking("live-thinking"))
        return rows
    }

    /** Контекст: занято / бюджет. Приоритет у метрик сессии, иначе у отчёта по контексту. */
    fun contextStat(metrics: SessionMetrics?, report: ContextReport?): ContextStat {
        val metricBudget = metrics?.contextBudget ?: 0L
        val budget = if (metricBudget > 0) metricBudget else (report?.budget ?: 0L)
        val reportTotal = (report?.system ?: 0L) + (report?.tools ?: 0L) + (report?.messages ?: 0L)
        val metricUsed = metrics?.contextTokens ?: 0L
        val used = if (metricUsed > 0) metricUsed else reportTotal
        val percent = if (budget > 0) {
            ((used.toDouble() / budget) * 100).roundToInt().coerceIn(0, 100)
        } else {
            0
        }
        return ContextStat(used = used, budget = budget, percent = percent)
    }

    /** Доля попаданий в кэш, 0..100. */
    fun cachePercent(promptTokens: Long, cachedTokens: Long): Int {
        if (promptTokens <= 0L) return 0
        return ((min(cachedTokens, promptTokens).toDouble() / promptTokens) * 100).roundToInt()
    }

    /** Токены ответа в секунду: серверный тайминг, иначе оценка по времени печати. */
    fun turnRate(stats: TurnStats): Double {
        val provider = stats.providerTokPerSec ?: 0.0
        if (provider > 0.0) return provider
        val answerTokens = stats.completionTokens - stats.reasoningTokens
        return if (stats.answerMs > 0L) answerTokens * 1000.0 / stats.answerMs else 0.0
    }

    /**
     * Ответ на вопрос из выбранных вариантов и своего текста, через «, » (как в ui-mobile).
     * null, если ничего не выбрано.
     */
    fun composeAnswer(picked: List<String>, custom: String): String? {
        val parts = picked.map { it.trim() }.filter { it.isNotEmpty() }.toMutableList()
        val own = custom.trim()
        if (own.isNotEmpty()) parts.add(own)
        return parts.takeIf { it.isNotEmpty() }?.joinToString(", ")
    }

    /** Текст ошибки для пользователя по типу исключения моста. */
    fun describeError(e: Throwable): String = when (e) {
        is MohException.Offline -> "Нет связи с ПК. Проверьте, что Moh запущен и телефон в той же сети."
        is MohException.Untrusted -> "Сертификат ПК не совпал с закреплённым. Сопрягите устройство заново."
        is MohException.Unauthorized -> "Доступ к ПК отозван. Сопрягите устройство заново."
        is MohException.NotPaired -> "Устройство не сопряжено с ПК."
        is MohException.Server -> e.serverError.ifBlank { "Ошибка ПК (HTTP ${e.status})." }
        is MohException.Protocol -> "Неожиданный ответ ПК."
        else -> e.message?.takeIf { it.isNotBlank() } ?: "Неизвестная ошибка."
    }

    private fun attachmentsFrom(meta: JsonObject?, json: Json): List<Attachment> {
        val array = meta?.get("attachments") as? JsonArray ?: return emptyList()
        return try {
            json.decodeFromJsonElement(ListSerializer(Attachment.serializer()), array)
        } catch (e: IllegalArgumentException) {
            emptyList()
        }
    }

    private fun JsonObject?.str(key: String): String? = (this?.get(key) as? JsonPrimitive)?.contentOrNull

    private fun JsonObject?.long(key: String): Long = (this?.get(key) as? JsonPrimitive)?.longOrNull ?: 0L

    private fun JsonObject?.double(key: String): Double = (this?.get(key) as? JsonPrimitive)?.doubleOrNull ?: 0.0

    private fun JsonObject?.bool(key: String, default: Boolean): Boolean =
        (this?.get(key) as? JsonPrimitive)?.booleanOrNull ?: default
}
