package com.moh.companion.notify

import android.content.Intent
import com.moh.companion.ui.nav.DeepLink

/**
 * Переход из уведомления. Чистая часть: DeepLink ⇄ пары ключ-значение (покрыта тестами).
 * extras интента задаются через [NotifyIntents].
 */
object NotifyLinks {
    const val EXTRA_LINK = "com.moh.companion.extra.LINK"
    const val EXTRA_SID = "com.moh.companion.extra.SID"
    const val EXTRA_WS = "com.moh.companion.extra.WS"
    const val EXTRA_TASK_ID = "com.moh.companion.extra.TASK_ID"
    const val EXTRA_QUESTION_ID = "com.moh.companion.extra.QUESTION_ID"

    val ALL_KEYS: List<String> = listOf(EXTRA_LINK, EXTRA_SID, EXTRA_WS, EXTRA_TASK_ID, EXTRA_QUESTION_ID)

    private const val KIND_SESSION = "session"
    private const val KIND_TASK = "task"
    private const val KIND_QUESTION = "question"
    private const val KIND_ASSISTANT = "assistant"

    fun encode(link: DeepLink?): Map<String, String> = when (link) {
        null -> emptyMap()
        is DeepLink.Session -> buildMap<String, String> {
            put(EXTRA_LINK, KIND_SESSION)
            put(EXTRA_SID, link.sessionId)
            link.workspaceId?.let { put(EXTRA_WS, it) }
        }
        is DeepLink.Task -> mapOf(EXTRA_LINK to KIND_TASK, EXTRA_TASK_ID to link.taskId.toString())
        is DeepLink.Question -> buildMap<String, String> {
            put(EXTRA_LINK, KIND_QUESTION)
            link.sessionId?.let { put(EXTRA_SID, it) }
            link.questionId?.let { put(EXTRA_QUESTION_ID, it) }
        }
        DeepLink.Assistant -> mapOf(EXTRA_LINK to KIND_ASSISTANT)
    }

    fun decode(extras: Map<String, String>): DeepLink? = when (extras[EXTRA_LINK]) {
        KIND_SESSION -> extras[EXTRA_SID]?.let { DeepLink.Session(it, extras[EXTRA_WS]) }
        KIND_TASK -> extras[EXTRA_TASK_ID]?.toLongOrNull()?.let { DeepLink.Task(it) }
        KIND_QUESTION -> DeepLink.Question(extras[EXTRA_SID], extras[EXTRA_QUESTION_ID])
        KIND_ASSISTANT -> DeepLink.Assistant
        else -> null
    }
}

/** Android-часть: запись перехода в интент уведомления и разбор в MainActivity. */
object NotifyIntents {
    const val ACTION_OPEN = "com.moh.companion.action.OPEN_NOTIFICATION"

    fun putLink(intent: Intent, link: DeepLink?) {
        NotifyLinks.encode(link).forEach { (key, value) -> intent.putExtra(key, value) }
    }

    /**
     * Читает переход и стирает его из интента, чтобы пересоздание Activity не открыло экран повторно.
     * Вызывать только при первом создании Activity и в onNewIntent.
     */
    fun consume(intent: Intent?): DeepLink? {
        if (intent == null) return null
        val extras = NotifyLinks.ALL_KEYS.mapNotNull { key -> intent.getStringExtra(key)?.let { key to it } }.toMap()
        if (extras.isEmpty()) return null
        NotifyLinks.ALL_KEYS.forEach { intent.removeExtra(it) }
        return NotifyLinks.decode(extras)
    }
}
