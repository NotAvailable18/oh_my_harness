package com.moh.companion.data

import com.moh.companion.net.MohHttp
import com.moh.companion.net.dto.Attachment
import com.moh.companion.net.dto.CompactResult
import com.moh.companion.net.dto.ContextReport
import com.moh.companion.net.dto.PendingAsk
import com.moh.companion.net.dto.SessionMetrics
import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.put

/** Шаг плана сессии (`plan_get` → `plan.steps`, см. db::plan_get). */
@Serializable
data class PlanStep(
    val position: Long = 0,
    val title: String = "",
    val status: String = "",
    val note: String? = null,
    @SerialName("started_at") val startedAt: String? = null,
    @SerialName("finished_at") val finishedAt: String? = null,
)

/** План сессии: заголовок и шаги. */
@Serializable
data class SessionPlan(
    val id: Long = 0,
    val title: String = "",
    val steps: List<PlanStep> = emptyList(),
)

/** Ответ `plan_get`: `{plan: null}`, если у сессии плана нет. */
@Serializable
data class PlanResponse(val plan: SessionPlan? = null)

/** Ход агента и связанные команды. `runTurn` держит ответ до конца хода, прогресс идёт по WS. */
class ChatRepository(private val http: MohHttp) {

    suspend fun runTurn(
        workspaceId: String,
        sessionId: String,
        text: String,
        attachments: List<Attachment> = emptyList(),
        maxRounds: Long? = null,
    ): JsonElement = http.call("run_turn", buildJsonObject {
        put("workspace_id", workspaceId)
        put("session_id", sessionId)
        put("text", text)
        put("attachments", toJsonElement(attachments))
        if (maxRounds != null) put("max_rounds", JsonPrimitive(maxRounds))
    })

    suspend fun stop(): Boolean = http.call("stop_turn")

    /** Ответ на один вариант ask_user: [questionId] — id варианта из события question. */
    suspend fun answer(questionId: String, answer: String): Boolean = http.call("answer_question", buildJsonObject {
        put("id", questionId)
        put("answer", answer)
    })

    suspend fun contextReport(workspaceId: String, sessionId: String): ContextReport =
        http.call("context_report", sessionBody(workspaceId, sessionId))

    suspend fun sessionStats(workspaceId: String, sessionId: String): SessionMetrics =
        http.call("session_stats", sessionBody(workspaceId, sessionId))

    suspend fun compact(workspaceId: String, sessionId: String): CompactResult =
        http.call("compact_now", sessionBody(workspaceId, sessionId))

    suspend fun plan(sessionId: String): PlanResponse =
        http.call("plan_get", buildJsonObject { put("session_id", sessionId) })

    /** Открытые ask_user сессии: нужны после переподключения и при входе в чат. */
    suspend fun pendingAsks(sessionId: String): List<PendingAsk> =
        http.call("pending_asks", buildJsonObject { put("session_id", sessionId) })

    private fun sessionBody(workspaceId: String, sessionId: String) = buildJsonObject {
        put("workspace_id", workspaceId)
        put("session_id", sessionId)
    }
}
