package com.moh.companion.notify

import com.moh.companion.net.MohEnvelope
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.contentOrNull

/** Категории уведомлений. [event] — поле `event` в moh://notify и ключ настроек. */
enum class NotifyCategory(
    val event: String,
    val channel: NotifyChannel,
    val defaultEnabled: Boolean,
    val title: String,
) {
    TURN_DONE("turn_done", NotifyChannel.ANSWERS, true, "Ответ готов"),
    TURN_ERROR("turn_error", NotifyChannel.ERRORS, true, "Ошибка хода агента"),
    QUESTION("question", NotifyChannel.QUESTIONS, true, "Агент ждёт ответа"),
    SECRETARY_QUESTION("secretary_question", NotifyChannel.QUESTIONS, true, "Ассистент ждёт ответа"),
    SECRETARY_DONE("secretary_done", NotifyChannel.ASSISTANT, false, "Ассистент ответил"),
    SECRETARY_ERROR("secretary_error", NotifyChannel.ERRORS, true, "Ошибка ассистента"),
    TASK_DONE("task_done", NotifyChannel.TASKS, true, "Задача выполнена"),
    TASK_PROGRESS("task_progress", NotifyChannel.TASKS, false, "Прогресс задачи"),
    TASK_ERROR("task_error", NotifyChannel.ERRORS, true, "Ошибка задачи"),
    ;

    /** Тихие часы подавляют всё, кроме вопросов агента (ask_user). */
    val bypassesQuietHours: Boolean get() = this == QUESTION

    companion object {
        fun byEvent(event: String): NotifyCategory? = entries.firstOrNull { it.event == event }
    }
}

/**
 * Чистая функция «кадр → категория уведомления или null». Это единственное место, где решается,
 * относить ли кадр к уведомлению. Фильтры (мастер, категории, тихие часы) применяет NotifyPolicy.
 *
 * - moh://notify: берём `event`. Если поле есть и непустое, но неизвестно, кадр не уведомление.
 *   Если поля нет, используем fallback по `kind` (answer, error, question, task).
 * - moh://event с type=done и непустым `error` даёт TURN_ERROR. Без ошибки — null.
 * - Остальные кадры (delta, queue_updated, plan_updated и т. д.) — null, только в ленте.
 */
object NotifyMapper {
    const val NOTIFY = "moh://notify"
    const val EVENT = "moh://event"

    fun categoryOf(envelope: MohEnvelope): NotifyCategory? = when (envelope.name) {
        NOTIFY -> fromNotify(envelope.payload as? JsonObject)
        EVENT -> fromEvent(envelope.payload as? JsonObject)
        else -> null
    }

    private fun fromNotify(payload: JsonObject?): NotifyCategory? {
        if (payload == null) return null
        val event = payload.string("event")
        if (!event.isNullOrEmpty()) return NotifyCategory.byEvent(event)
        return when (payload.string("kind")) {
            "answer" -> NotifyCategory.TURN_DONE
            "error" -> NotifyCategory.TURN_ERROR
            "question" -> NotifyCategory.QUESTION
            "task" -> NotifyCategory.TASK_PROGRESS
            else -> null
        }
    }

    private fun fromEvent(payload: JsonObject?): NotifyCategory? {
        if (payload == null) return null
        if (payload.string("type") != "done") return null
        return if (payload.string("error").isNullOrEmpty()) null else NotifyCategory.TURN_ERROR
    }
}

internal fun JsonObject.string(key: String): String? = (this[key] as? JsonPrimitive)?.contentOrNull
