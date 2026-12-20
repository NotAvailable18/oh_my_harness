package com.moh.companion.ui.chat

import com.moh.companion.data.SessionPlan
import com.moh.companion.net.dto.Attachment
import com.moh.companion.net.dto.ContextReport
import com.moh.companion.net.dto.GuiSettings
import com.moh.companion.net.dto.Profile
import com.moh.companion.net.dto.QuestionItem
import com.moh.companion.net.dto.SessionMeta
import com.moh.companion.net.dto.SessionMetrics
import com.moh.companion.net.dto.Workspace

/** Плитки нижней панели метрик. */
enum class MetricTile { CONTEXT, TOKENS, RATE, SESSION }

/** Модальный лист или диалог чата. Одновременно открыт не более одного. */
sealed interface ChatSheet {
    data object Model : ChatSheet
    data object Profile : ChatSheet
    data class Metric(val tile: MetricTile) : ChatSheet
    data object Context : ChatSheet
    data object Plan : ChatSheet
    data class SessionActions(val workspaceId: String, val meta: SessionMeta) : ChatSheet
    data class ConfirmDelete(val workspaceId: String, val sessionId: String, val title: String) : ChatSheet
    data class Archived(val workspaceId: String) : ChatSheet
}

/** Проект и его сессии для drawer. [sessions] == null пока грузится; [error] — если не получили список. */
data class WorkspaceGroup(
    val workspace: Workspace,
    val sessions: List<SessionMeta>? = null,
    val error: String? = null,
)

/** Модель, выбранная до создания сессии: применится при первом сообщении. */
data class DraftModel(val providerId: String, val modelId: String)

/** Итоги хода: из live-события turn_end или строки turn_stats в истории. */
data class TurnSummary(
    val totalMs: Long = 0,
    val ttftMs: Long = 0,
    val rounds: Long = 0,
    val toolCalls: Long = 0,
    val promptTokens: Long = 0,
    val completionTokens: Long = 0,
    val cachedTokens: Long = 0,
    val tokPerSec: Double = 0.0,
)

/** Вариант вопроса ask_user. [answer] != null означает, что ответ уже дан (этим или другим клиентом). */
data class LiveQuestionItem(val item: QuestionItem, val answer: String? = null)

/** Вопрос ask_user текущего хода. [callId] — id вызова инструмента, а не id вариантов. */
data class LiveQuestion(val callId: String, val items: List<LiveQuestionItem>) {
    val closed: Boolean get() = items.isNotEmpty() && items.all { it.answer != null }
}

/** Вызов инструмента в живом ходе. [key] — порядковый номер для стабильного ключа списка. */
data class LiveTool(
    val key: Int,
    val name: String,
    val arguments: String,
    val done: Boolean = false,
    val ok: Boolean = true,
    val ms: Long = 0,
    val output: String = "",
)

/** Состояние живого хода: копится из moh://event с sid текущей сессии. */
data class LiveTurn(
    val startedAt: Long = 0,
    val reasoning: String = "",
    val reasoningMs: Long? = null,
    val answer: String = "",
    val tools: List<LiveTool> = emptyList(),
    val nextToolKey: Int = 0,
    val questions: List<LiveQuestion> = emptyList(),
    val notices: List<String> = emptyList(),
    val round: Long? = null,
    val roundMax: Long? = null,
    val turnStats: TurnSummary? = null,
    /** Оценка tok/с во время стрима (символы / 4 / секунды). 0, пока мало данных. */
    val rate: Double = 0.0,
) {
    val hasContent: Boolean
        get() = reasoning.isNotEmpty() || answer.isNotEmpty() || tools.isNotEmpty() ||
            questions.isNotEmpty() || notices.isNotEmpty() || turnStats != null
}

/** Элемент ленты: история из load_session и живой ход в одном списке. */
sealed interface ChatItem {
    val key: String

    data class User(override val key: String, val text: String, val attachments: List<Attachment>) : ChatItem

    data class Answer(override val key: String, val text: String) : ChatItem

    data class Reasoning(override val key: String, val text: String, val ms: Long?, val live: Boolean) : ChatItem

    data class Tool(
        override val key: String,
        val name: String,
        val arguments: String,
        val done: Boolean,
        val ok: Boolean,
        val ms: Long,
        val output: String,
    ) : ChatItem

    data class Notice(override val key: String, val text: String, val compact: Boolean) : ChatItem

    data class Turn(override val key: String, val summary: TurnSummary) : ChatItem

    data class Question(override val key: String, val callId: String, val items: List<LiveQuestionItem>) : ChatItem

    data class Thinking(override val key: String) : ChatItem
}

/** Загрузка плана (`plan_get`). */
data class PlanLoad(
    val loading: Boolean = false,
    val loaded: Boolean = false,
    val plan: SessionPlan? = null,
    val error: String? = null,
)

/** Всё состояние экрана чата. Immutable: меняется только копированием в ViewModel. */
data class ChatUiState(
    val groups: List<WorkspaceGroup> = emptyList(),
    val groupsLoading: Boolean = false,
    val groupsError: String? = null,
    /** Активный проект. */
    val workspace: Workspace? = null,
    /** Открытая сессия; null — либо черновик ([draft]), либо ничего не открыто. */
    val sid: String? = null,
    /** «Новый чат»: сессия создастся при первом сообщении. */
    val draft: Boolean = false,
    val meta: SessionMeta? = null,
    val draftProfile: String? = null,
    val draftModel: DraftModel? = null,
    val timeline: List<ChatItem> = emptyList(),
    val timelineLoading: Boolean = false,
    val live: LiveTurn = LiveTurn(),
    val running: Boolean = false,
    val input: String = "",
    val attachments: List<Attachment> = emptyList(),
    val metrics: SessionMetrics? = null,
    val report: ContextReport? = null,
    val compacting: Boolean = false,
    val error: String? = null,
    val sheet: ChatSheet? = null,
    val settings: GuiSettings? = null,
    val settingsLoading: Boolean = false,
    val settingsError: String? = null,
    val profiles: List<Profile> = emptyList(),
    val profilesLoading: Boolean = false,
    val profilesError: String? = null,
    val archived: List<SessionMeta> = emptyList(),
    val archivedLoading: Boolean = false,
    val plan: PlanLoad = PlanLoad(),
)
