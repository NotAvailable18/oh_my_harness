package com.moh.companion.net.dto

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable

/** `GET /api/health` → `{ok, app:"moh", name, version, pairing}`. Поля, которых нет у старого сервера, опциональны. */
@Serializable
data class HealthResponse(
    val ok: Boolean = false,
    val app: String = "",
    val name: String = "",
    val version: String? = null,
    val pairing: Boolean = false,
)

/** `POST /api/pair/complete`, тело. */
@Serializable
data class PairCompleteRequest(
    val code: String,
    @SerialName("device_id") val deviceId: String,
    @SerialName("device_name") val deviceName: String,
)

/** `POST /api/pair/complete`, ответ 200. */
@Serializable
data class PairCompleteResponse(
    @SerialName("device_id") val deviceId: String = "",
    val token: String,
)

/** Открытый ask_user сессии (`POST /api/pending_asks {session_id}`). */
@Serializable
data class PendingAsk(
    val id: String = "",
    val items: List<QuestionItem> = emptyList(),
)

/** Тело ошибки моста: `{error}`, для сопряжения — ещё `attempts_left`. */
@Serializable
data class ErrorBody(
    val error: String? = null,
    @SerialName("attempts_left") val attemptsLeft: Long? = null,
)
