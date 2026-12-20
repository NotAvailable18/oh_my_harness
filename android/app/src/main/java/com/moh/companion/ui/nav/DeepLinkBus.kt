package com.moh.companion.ui.nav

import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow

/**
 * Переход из уведомления. Источник (ConnectionService / NotifyPoster) вызывает post(),
 * экран-получатель читает pending, открывает нужное место и вызывает consume().
 */
sealed interface DeepLink {
    /** Открыть сессию чата (ответ агента, ошибка хода, вопрос агента). */
    data class Session(val sessionId: String, val workspaceId: String?) : DeepLink

    /** Открыть задачу в разделе «Задачи». */
    data class Task(val taskId: Long) : DeepLink

    /** Открыть вопрос агента: сессия плюс id вопроса, если известен. */
    data class Question(val sessionId: String?, val questionId: String?) : DeepLink

    /** Открыть ассистента (ответ или вопрос секретаря). */
    data object Assistant : DeepLink
}

object DeepLinkBus {
    private val _pending = MutableStateFlow<DeepLink?>(null)

    /** Текущий запрос перехода. Ровно один, новый затирает старый. */
    val pending: StateFlow<DeepLink?> = _pending.asStateFlow()

    fun post(link: DeepLink) {
        _pending.value = link
    }

    fun consume() {
        _pending.value = null
    }
}
