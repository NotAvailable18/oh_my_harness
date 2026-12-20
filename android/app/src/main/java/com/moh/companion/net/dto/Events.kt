package com.moh.companion.net.dto

import com.moh.companion.net.MohJson
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.contentOrNull

/**
 * События хода из payload `moh://event` (и `secretary://event`). Поле `type` — дискриминатор.
 * Неизвестный тип не ломает разбор: попадает в [Unknown].
 */
sealed class MohEvent {
    abstract val sid: String?

    @Serializable
    data class Round(
        val round: Long = 0,
        val max: Long? = null,
        val last: Boolean = false,
        override val sid: String? = null,
    ) : MohEvent()

    @Serializable
    data class Reasoning(val text: String = "", override val sid: String? = null) : MohEvent()

    @Serializable
    data class ReasoningEnd(val chars: Long = 0, val ms: Long = 0, override val sid: String? = null) : MohEvent()

    @Serializable
    data class Delta(val text: String = "", override val sid: String? = null) : MohEvent()

    @Serializable
    data class ToolStart(
        val name: String = "",
        val arguments: String = "",
        override val sid: String? = null,
    ) : MohEvent()

    @Serializable
    data class ToolEnd(
        val name: String = "",
        val ok: Boolean = false,
        val ms: Long = 0,
        val output: String = "",
        override val sid: String? = null,
    ) : MohEvent()

    @Serializable
    data class Notice(val text: String = "", override val sid: String? = null) : MohEvent()

    @Serializable
    data class Question(
        val id: String = "",
        val items: List<QuestionItem> = emptyList(),
        override val sid: String? = null,
    ) : MohEvent()

    /** Вопрос закрыт на другом клиенте: карточка гаснет. */
    @Serializable
    data class QuestionAnswered(
        val qid: String = "",
        val answer: String = "",
        override val sid: String? = null,
    ) : MohEvent()

    @Serializable
    data class CompactStart(val messages: Long = 0, override val sid: String? = null) : MohEvent()

    @Serializable
    data class CompactEnd(
        val messages: Long = 0,
        @kotlinx.serialization.SerialName("freed_tokens") val freedTokens: Long = 0,
        @kotlinx.serialization.SerialName("summary_tokens") val summaryTokens: Long = 0,
        val ms: Long = 0,
        override val sid: String? = null,
    ) : MohEvent()

    @Serializable
    data class RoundEnd(
        val round: Long = 0,
        val stats: TurnStats = TurnStats(),
        override val sid: String? = null,
    ) : MohEvent()

    @Serializable
    data class TurnEnd(val stats: TurnStats = TurnStats(), override val sid: String? = null) : MohEvent()

    @Serializable
    data class SkillsChanged(override val sid: String? = null) : MohEvent()

    /** Конец хода. [error] непуст при сбое — по этому признаку NotifyMapper выдаёт turn_error. */
    @Serializable
    data class Done(val error: String? = null, override val sid: String? = null) : MohEvent()

    /** Неизвестный тип: сохраняем сырой объект для ленты событий. */
    data class Unknown(val type: String, val payload: JsonObject) : MohEvent() {
        override val sid: String?
            get() = (payload["sid"] as? JsonPrimitive)?.contentOrNull
    }

    companion object {
        /** Разбирает payload события. Битый объект или неизвестный тип даёт [Unknown]. */
        fun parse(element: JsonElement, json: Json = MohJson.instance): MohEvent {
            val obj = element as? JsonObject ?: return Unknown("", JsonObject(emptyMap()))
            val type = (obj["type"] as? JsonPrimitive)?.contentOrNull.orEmpty()
            return try {
                when (type) {
                    "round" -> json.decodeFromJsonElement(Round.serializer(), obj)
                    "reasoning" -> json.decodeFromJsonElement(Reasoning.serializer(), obj)
                    "reasoning_end" -> json.decodeFromJsonElement(ReasoningEnd.serializer(), obj)
                    "delta" -> json.decodeFromJsonElement(Delta.serializer(), obj)
                    "tool_start" -> json.decodeFromJsonElement(ToolStart.serializer(), obj)
                    "tool_end" -> json.decodeFromJsonElement(ToolEnd.serializer(), obj)
                    "notice" -> json.decodeFromJsonElement(Notice.serializer(), obj)
                    "question" -> json.decodeFromJsonElement(Question.serializer(), obj)
                    "question_answered" -> json.decodeFromJsonElement(QuestionAnswered.serializer(), obj)
                    "compact_start" -> json.decodeFromJsonElement(CompactStart.serializer(), obj)
                    "compact_end" -> json.decodeFromJsonElement(CompactEnd.serializer(), obj)
                    "round_end" -> json.decodeFromJsonElement(RoundEnd.serializer(), obj)
                    "turn_end" -> json.decodeFromJsonElement(TurnEnd.serializer(), obj)
                    "skills_changed" -> json.decodeFromJsonElement(SkillsChanged.serializer(), obj)
                    "done" -> json.decodeFromJsonElement(Done.serializer(), obj)
                    else -> Unknown(type, obj)
                }
            } catch (e: IllegalArgumentException) {
                Unknown(type, obj)
            }
        }
    }
}
