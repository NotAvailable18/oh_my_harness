package com.moh.companion.notify

import com.moh.companion.net.MohEnvelope
import com.moh.companion.ui.nav.DeepLink
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonObject

/**
 * Что показать: категория, тексты, куда вести по нажатию и ключ дедупликации.
 * [immediate] = true — кадр moh://notify, публикуем сразу. false — производное из moh://event (done с ошибкой):
 * ждём moh://notify с той же ошибкой и публикуем сами, только если его не было.
 */
data class NotifyDraft(
    val category: NotifyCategory,
    val title: String,
    val body: String,
    val target: DeepLink?,
    val dedupKey: String,
    val immediate: Boolean,
)

/** Чистая сборка черновика из кадра. Категорию даёт NotifyMapper; здесь тексты, цель и ключ. */
object NotifyDrafts {
    private val TURN_CATEGORIES = setOf(NotifyCategory.TURN_DONE, NotifyCategory.TURN_ERROR)

    /**
     * @param lastSid sid последнего moh://event. moh://notify хода не несёт sid, но приходит сразу после done,
     * поэтому берём sid из него.
     */
    fun from(envelope: MohEnvelope, lastSid: String?): NotifyDraft? {
        val category = NotifyMapper.categoryOf(envelope) ?: return null
        val payload = envelope.payload as? JsonObject ?: return null
        val fromNotify = envelope.name == NotifyMapper.NOTIFY

        val sid = payload.string("sid")?.takeIf { it.isNotBlank() }
            ?: if (fromNotify && category in TURN_CATEGORIES) lastSid else null
        val taskId = payload.string("task_id")?.toLongOrNull()
        // поле ws в moh://notify — имя проекта (не id)
        val workspace = payload.string("ws")?.takeIf { it.isNotBlank() }
        val questionId = (payload["ask"] as? JsonArray)?.firstOrNull()
            ?.let { it as? JsonObject }
            ?.string("id")
            ?.takeIf { it.isNotBlank() }

        val title: String
        val body: String
        if (fromNotify) {
            title = payload.string("title")?.takeIf { it.isNotBlank() } ?: category.title
            body = payload.string("body").orEmpty()
        } else {
            title = category.title
            body = payload.string("error").orEmpty()
        }
        return NotifyDraft(
            category = category,
            title = title,
            body = body,
            target = targetOf(category, sid, workspace, taskId, questionId),
            dedupKey = listOf(category.event, sid.orEmpty(), taskId?.toString().orEmpty(), questionId.orEmpty())
                .joinToString("|"),
            immediate = fromNotify,
        )
    }

    /** Куда вести по нажатию: вопрос → сессия с карточкой, задача → задача, ошибка → сессия или задача. */
    fun targetOf(
        category: NotifyCategory,
        sid: String?,
        workspace: String?,
        taskId: Long?,
        questionId: String?,
    ): DeepLink? = when (category) {
        NotifyCategory.TURN_DONE, NotifyCategory.TURN_ERROR -> sid?.let { DeepLink.Session(it, workspace) }
        NotifyCategory.QUESTION ->
            if (sid == null && questionId == null) null else DeepLink.Question(sid, questionId)
        NotifyCategory.SECRETARY_QUESTION,
        NotifyCategory.SECRETARY_DONE,
        NotifyCategory.SECRETARY_ERROR,
        -> DeepLink.Assistant
        NotifyCategory.TASK_DONE, NotifyCategory.TASK_PROGRESS -> taskId?.let { DeepLink.Task(it) }
        NotifyCategory.TASK_ERROR ->
            taskId?.let { DeepLink.Task(it) } ?: sid?.let { DeepLink.Session(it, workspace) }
    }
}
