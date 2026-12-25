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
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonNull
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.booleanOrNull
import kotlinx.serialization.json.contentOrNull
import kotlinx.serialization.json.doubleOrNull
import kotlinx.serialization.json.longOrNull
import kotlin.math.min

/** Состояние контекстного бюджета для плитки и полосы. [percent] — 0..100. */
data class ContextStat(val used: Long, val budget: Long, val percent: Int)

/**
 * Данные пикера раздумий композера. [enabled] — reasoning_enabled модели,
 * [selected] — reasoning_selected модели (null — «авто»), [fallback] — общий
 * reasoning_mode настроек, [levels] — таблица уровней модели (level → api_value,
 * без «off»: он показан молнией).
 */
data class ReasoningPicker(
    val enabled: Boolean,
    val selected: String?,
    val fallback: String?,
    val levels: List<Pair<String, String>>,
    /** Провайдер и модель, для которых пишется выбор (null — модель не определена). */
    val providerId: String?,
    val modelId: String?,
) {
    /** Молния = без раздумий: явный «off» у модели либо общий режим «off». */
    val boltOn: Boolean get() = enabled && (selected == "off" || (selected == null && fallback == "off"))

    /** Мозг = раздумья включены (любой уровень или авто). */
    val brainOn: Boolean get() = enabled && !boltOn

    /** Подсказка уровня: почему выбран текущий режим. */
    val note: String get() = when {
        providerId == null || modelId == null -> "выбери модель в шапке чата"
        !enabled -> "у этой модели размышления выключены целиком"
        selected != null -> "уровень выбран для этой модели"
        fallback != null -> "по общей настройке: $fallback"
        else -> "ничего не слать — решает модель"
    }
}

/** Чистая логика чата: редьюсер живого хода, разбор истории, метрики, тексты ошибок. */
object ChatLogic {

    /** Оценка скорости нужна только после короткого разгона, как в ui-mobile (1.5 с). */
    private const val RATE_MIN_ELAPSED_MS = 1500L
    private const val COMPACT_PREFIX = "сжимаю контекст"

    /**
     * Применяет событие хода к живому состоянию. Элементы встают в порядке прихода
     * событий: тул — на месте своего tool_start, результат сжатия — на месте
     * compact_start, ответы разных раундов — отдельные блоки. [MohEvent.Done]
     * обрабатывает ViewModel, здесь он не меняет состояние.
     */
    fun reduceLive(live: LiveTurn, event: MohEvent, nowMs: Long): LiveTurn = when (event) {
        is MohEvent.Round -> live.copy(round = event.round, roundMax = event.max)
        is MohEvent.Reasoning -> live.copy(elements = appendReasoning(live.elements, event.text))
        is MohEvent.ReasoningEnd -> live.copy(elements = withReasoningMs(live.elements, event.ms))
        is MohEvent.Delta -> {
            val answer = live.answer + event.text
            val rate = liveRate(answer.length, nowMs - live.startedAt) ?: live.rate
            live.copy(elements = appendAnswer(live.elements, event.text), rate = rate)
        }
        is MohEvent.ToolStart -> live.copy(
            elements = live.elements + LiveElement.Tool(
                key = "tool-${live.nextToolKey}",
                tool = LiveTool(key = live.nextToolKey, name = event.name, arguments = event.arguments),
            ),
            nextToolKey = live.nextToolKey + 1,
        )
        is MohEvent.ToolEnd -> live.copy(elements = finishTool(live.elements, event))
        is MohEvent.Question -> live.copy(
            elements = live.elements + LiveElement.Question(
                key = "question-${event.id}",
                callId = event.id,
                items = event.items.map { LiveQuestionItem(item = it) },
            ),
        )
        is MohEvent.QuestionAnswered -> live.copy(elements = markAnswered(live.elements, event.qid, event.answer))
        is MohEvent.Notice -> live.copy(elements = live.elements + LiveElement.Notice("notice-${live.elements.size}", event.text))
        is MohEvent.CompactStart -> live.copy(
            elements = live.elements + LiveElement.Notice(
                key = "notice-${live.elements.size}",
                text = "$COMPACT_PREFIX: ${event.messages} сообщений…",
                pendingCompact = true,
            ),
        )
        is MohEvent.CompactEnd -> live.copy(
            elements = replacePendingCompact(
                live.elements,
                "✓ контекст сжат: ${event.messages} → конспект ~${event.summaryTokens} ток.",
            ),
        )
        is MohEvent.TurnEnd -> live.copy(
            elements = live.elements + LiveElement.Turn("turn-summary", summaryFromStats(event.stats)),
        )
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

    /** Раздумья дописываются в хвостовой блок; если его нет — новый блок на текущем месте. */
    private fun appendReasoning(elements: List<LiveElement>, text: String): List<LiveElement> {
        val last = elements.lastOrNull()
        return if (last is LiveElement.Reasoning) {
            elements.dropLast(1) + last.copy(text = last.text + text)
        } else {
            val index = elements.count { it is LiveElement.Reasoning }
            elements + LiveElement.Reasoning("reasoning-$index", text)
        }
    }

    /** Длительность раздумий проставляется последнему блоку раздумий. */
    private fun withReasoningMs(elements: List<LiveElement>, ms: Long): List<LiveElement> {
        val index = elements.indexOfLast { it is LiveElement.Reasoning }
        if (index < 0) return elements
        val el = elements[index] as LiveElement.Reasoning
        val updated = elements.toMutableList()
        updated[index] = el.copy(ms = ms)
        return updated
    }

    /** Дельта дописывается в хвостовой блок ответа; иначе начинается новый блок. */
    private fun appendAnswer(elements: List<LiveElement>, text: String): List<LiveElement> {
        val last = elements.lastOrNull()
        return if (last is LiveElement.Answer) {
            elements.dropLast(1) + last.copy(text = last.text + text)
        } else {
            val index = elements.count { it is LiveElement.Answer }
            elements + LiveElement.Answer("answer-$index", text)
        }
    }

    /** Итог инструмента закрывает последний незакрытый вызов с тем же именем — на его месте. */
    private fun finishTool(elements: List<LiveElement>, event: MohEvent.ToolEnd): List<LiveElement> {
        val index = elements.indexOfLast {
            it is LiveElement.Tool && it.tool.name == event.name && !it.tool.done
        }
        if (index < 0) return elements
        val el = elements[index] as LiveElement.Tool
        val updated = elements.toMutableList()
        updated[index] = el.copy(tool = el.tool.copy(done = true, ok = event.ok, ms = event.ms, output = event.output))
        return updated
    }

    /** Закрывает вариант с id [itemId]: ответ мог прийти с другого клиента. */
    private fun markAnswered(elements: List<LiveElement>, itemId: String, answer: String): List<LiveElement> =
        elements.map { el ->
            if (el is LiveElement.Question && el.items.any { it.item.id == itemId }) {
                el.copy(
                    items = el.items.map { entry ->
                        if (entry.item.id == itemId && entry.answer == null) entry.copy(answer = answer) else entry
                    },
                )
            } else {
                el
            }
        }

    /** compact_end заменяет «сжимаю контекст…» на месте; без незакрытого — просто добавляет итог. */
    private fun replacePendingCompact(elements: List<LiveElement>, text: String): List<LiveElement> {
        val index = elements.indexOfLast { it is LiveElement.Notice && it.pendingCompact }
        if (index < 0) return elements + LiveElement.Notice("notice-${elements.size}", text)
        val el = elements[index] as LiveElement.Notice
        val updated = elements.toMutableList()
        updated[index] = el.copy(text = text, pendingCompact = false)
        return updated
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
                "answer" -> out.add(ChatItem.Answer(key, block.text.orEmpty(), attachmentsFrom(meta, json)))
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
     * Строки ленты: история + живой ход. Живые элементы идут в порядке прихода
     * событий — ответ не «висит», пока инструменты рисуются над ним, и сжатие
     * остаётся на своём месте, а не уезжает вниз.
     */
    fun buildRows(timeline: List<ChatItem>, live: LiveTurn, running: Boolean): List<ChatItem> {
        val rows = ArrayList<ChatItem>(timeline.size + 8)
        rows.addAll(timeline)
        if (live.hasContent) {
            for (el in live.elements) {
                rows.add(
                    when (el) {
                        is LiveElement.Reasoning -> ChatItem.Reasoning(el.key, el.text, el.ms, live = true)
                        is LiveElement.Answer -> ChatItem.Answer(el.key, el.text)
                        is LiveElement.Tool -> ChatItem.Tool(
                            key = "live-tool-${el.tool.key}",
                            name = el.tool.name,
                            arguments = el.tool.arguments,
                            done = el.tool.done,
                            ok = el.tool.ok,
                            ms = el.tool.ms,
                            output = el.tool.output,
                        )
                        is LiveElement.Notice -> ChatItem.Notice(el.key, el.text, compact = false)
                        is LiveElement.Question -> ChatItem.Question(el.key, el.callId, el.items)
                        is LiveElement.Turn -> ChatItem.Turn(el.key, el.summary)
                    },
                )
            }
        } else if (running) {
            rows.add(ChatItem.Thinking("live-thinking"))
        }
        return rows
    }

    // ── Пикер раздумий (reasoning_selected у модели в настройках) ────────────

    /**
     * Активные провайдер и модель для пикера: переданные имеют приоритет, затем
     * active_provider/selected_model настроек, затем первые в списках.
     */
    fun reasoningTargets(settings: JsonObject?, providerId: String?, modelId: String?): Pair<String?, String?> {
        val providers = settings?.providerList() ?: return providerId to modelId
        val provider = providers.firstOrNull { providerId != null && it.str("id") == providerId }
            ?: providers.firstOrNull { settings.str("active_provider") != null && it.str("id") == settings.str("active_provider") }
            ?: providers.firstOrNull()
        val pid = provider?.str("id")
        val models = provider?.modelList() ?: emptyList()
        val mid = modelId
            ?: provider?.str("selected_model")
            ?: models.firstOrNull()?.str("id")
        return pid to mid
    }

    /** Снимок пикера раздумий для [providerId]/[modelId] (или активных, если null). */
    fun reasoningPicker(settings: JsonObject?, providerId: String?, modelId: String?): ReasoningPicker {
        val (pid, mid) = reasoningTargets(settings, providerId, modelId)
        val provider = settings.providerList().firstOrNull { it.str("id") == pid }
        val model = provider.modelList().firstOrNull { it.str("id") == mid }
        val levels = (model?.get("reasoning_levels") as? JsonArray)
            ?.filterIsInstance<JsonObject>()
            ?.map { obj ->
                val level = obj.str("level").orEmpty()
                level to (obj.str("api_value") ?: level)
            }
            ?.filter { it.first.isNotEmpty() && it.first != "off" }
            ?: emptyList()
        return ReasoningPicker(
            enabled = model == null || model.bool("reasoning_enabled", default = true),
            selected = model?.str("reasoning_selected"),
            fallback = settings.str("reasoning_mode"),
            levels = levels,
            providerId = pid,
            modelId = mid,
        )
    }

    /** Выбор уровня раздумий модели: null — «авто» (ключ убирается). Как onReasoningLevel на десктопе. */
    fun withReasoningSelected(settings: JsonObject, providerId: String?, modelId: String?, level: String?): JsonObject =
        withModel(settings, providerId, modelId) { model ->
            if (level == null) model.without("reasoning_selected") else model.with("reasoning_selected", JsonPrimitive(level))
        }

    /** Вкл/выкл раздумий модели целиком: как onReasoningEnabled на десктопе (выкл — уровень «off»). */
    fun withReasoningEnabled(settings: JsonObject, providerId: String?, modelId: String?, on: Boolean): JsonObject =
        withModel(settings, providerId, modelId) { model ->
            model.with("reasoning_enabled", JsonPrimitive(on))
                .with("reasoning_selected", if (on) JsonNull else JsonPrimitive("off"))
        }

    /** Неизменяемая правка модели [providerId]/[modelId] внутри settings.providers. */
    private fun withModel(
        settings: JsonObject,
        providerId: String?,
        modelId: String?,
        edit: (JsonObject) -> JsonObject,
    ): JsonObject {
        val (pid, mid) = reasoningTargets(settings, providerId, modelId)
        val providers = settings.providerList()
        if (pid == null || mid == null) return settings
        val newProviders = providers.map { provider ->
            if (provider.str("id") != pid) return@map provider
            val models = provider.modelList()
            val newModels = models.map { model ->
                if (model.str("id") != mid) model else edit(model)
            }
            provider.with("models", JsonArray(newModels))
        }
        return settings.with("providers", JsonArray(newProviders))
    }

    /** Копия объекта с добавленным/заменённым полем (JsonObject неизменяем). */
    private fun JsonObject.with(key: String, value: JsonElement): JsonObject =
        JsonObject(toMutableMap().also { it[key] = value })

    /** Копия объекта без поля. */
    private fun JsonObject.without(key: String): JsonObject =
        JsonObject(toMutableMap().also { it.remove(key) })

    private fun JsonObject?.providerList(): List<JsonObject> =
        (this?.get("providers") as? JsonArray)?.filterIsInstance<JsonObject>() ?: emptyList()

    private fun JsonObject?.modelList(): List<JsonObject> =
        (this?.get("models") as? JsonArray)?.filterIsInstance<JsonObject>() ?: emptyList()

    /**
     * Состояние контекста: занято, бюджет (0 = «не ограничен»), доля в процентах.
     * Занятое — из метрик сессии, иначе сумма системного контекста, инструментов и сообщений из отчёта.
     */
    fun contextStat(m: SessionMetrics?, report: ContextReport?): ContextStat {
        val used = m?.contextTokens?.takeIf { it > 0 }
            ?: if (report != null) report.system + report.tools + report.messages else 0L
        val budget = if (report != null && report.budget > 0) report.budget else (m?.contextBudget ?: 0L)
        val percent = if (budget > 0) ((used * 100) / budget).toInt().coerceIn(0, 100) else 0
        return ContextStat(used = used, budget = budget, percent = percent)
    }

    /** Доля кэша в процентах: cached/prompt, 0..100. */
    fun cachePercent(promptTokens: Long, cachedTokens: Long): Int {
        if (promptTokens <= 0) return 0
        return ((cachedTokens * 100) / promptTokens).toInt().coerceIn(0, 100)
    }

    /** Скорость ответа: серверная (провайдер), иначе оценка по токенам и времени ответа. */
    fun turnRate(stats: TurnStats): Double =
        stats.providerTokPerSec ?: turnRateEstimate(stats)

    /** Оценка (completion − reasoning) × 1000 / answer_ms. */
    private fun turnRateEstimate(stats: TurnStats): Double {
        val tokens = stats.completionTokens - stats.reasoningTokens
        if (tokens <= 0 || stats.answerMs <= 0) return 0.0
        return tokens * 1000.0 / stats.answerMs
    }

    /** Длительность: мс → «120 мс» / «1.2 с» / «2 мин 5 с». */
    fun fmtMs(ms: Long): String = when {
        ms < 1000 -> "$ms мс"
        ms < 60_000 -> String.format(java.util.Locale.US, "%.1f с", ms / 1000.0)
        else -> {
            val totalSec = ms / 1000
            val minutes = totalSec / 60
            val seconds = totalSec % 60
            if (minutes < 60) "$minutes мин $seconds с" else "${minutes / 60} ч ${minutes % 60} мин"
        }
    }

    /** Итог хода одной строкой: время · ток/с · вход · выходные · кэш · раунды · тулы. */
    fun turnSummaryLine(summary: TurnSummary): String {
        val parts = ArrayList<String>(7)
        if (summary.totalMs > 0) parts.add(ChatLogic.fmtMs(summary.totalMs))
        if (summary.tokPerSec > 0) parts.add(String.format(java.util.Locale.US, "%.2f ток/с", summary.tokPerSec))
        if (summary.promptTokens > 0) parts.add("▣ ${summary.promptTokens} ток")
        if (summary.completionTokens > 0) parts.add("▣ ${summary.completionTokens} ток")
        if (summary.cachedTokens > 0) parts.add("↻ ${summary.cachedTokens} кэш")
        if (summary.rounds > 0) parts.add("↻ ${summary.rounds}")
        if (summary.toolCalls > 0) parts.add("🔧 ${summary.toolCalls}")
        return parts.joinToString(" · ")
    }

    /**
     * Текст ответа на карточку вопроса: выбранное + непустой «свой вариант».
     * Пусто (ничего не выбрано и свой вариант пуст) — null: отправлять нечего.
     */
    fun composeAnswer(picks: List<String>, custom: String): String? {
        val trimmed = custom.trim()
        val parts = picks + if (trimmed.isNotEmpty()) listOf(trimmed) else emptyList()
        return parts.joinToString(", ").takeIf { it.isNotEmpty() }
    }

    /** Текст ошибки для тоста: человекочитаемо, по типу исключения моста. */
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
