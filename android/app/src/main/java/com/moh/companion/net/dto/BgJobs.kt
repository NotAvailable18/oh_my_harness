package com.moh.companion.net.dto

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable

/**
 * Фоновая задача процесса (агент вызвал bg_exec): долгий процесс с логом на диске.
 * Статусы: `running`, `done`, `failed`, `stopped` — строкой, чтобы не падать на новых.
 */
@Serializable
data class BgJob(
    val id: String,
    /** Команда целиком (как её отдала модель). */
    val command: String = "",
    val status: String = "",
    val pid: Long? = null,
    @SerialName("started_at") val startedAt: String? = null,
    @SerialName("finished_at") val finishedAt: String? = null,
    @SerialName("exit_code") val exitCode: Int? = null,
    @SerialName("log_path") val logPath: String? = null,
)

/** Карточка суб-агента проекта (реестр `subagents/registry.json`). */
@Serializable
data class Subagent(
    val id: String,
    val name: String = "",
    val task: String = "",
    /** `running`, `done`, `failed`, `stopped`. */
    val status: String = "",
    @SerialName("chat_file") val chatFile: String? = null,
    @SerialName("created_at") val createdAt: String = "",
    @SerialName("finished_at") val finishedAt: String? = null,
    val result: String? = null,
    val error: String? = null,
    val rounds: Int = 0,
    @SerialName("prompt_tokens") val promptTokens: Long = 0,
    @SerialName("completion_tokens") val completionTokens: Long = 0,
    val messages: Int = 0,
    /** Сессия, породившая делегата; по ней полоска чата находит своих субагентов. */
    @SerialName("parent_session") val parentSession: String? = null,
)

/** Строка чата суб-агента: реплика, вызов инструмента или заголовок среза. */
@Serializable
data class SubagentLine(
    /** `user`, `assistant`, `tool`, `toolcall`, `head`. */
    val kind: String = "",
    val text: String = "",
    val name: String? = null,
    val ok: Boolean? = null,
)

/** Ответ `subagents_chat`: чат делегата структурированными строками. */
@Serializable
data class SubagentChat(
    val id: String = "",
    val lines: List<SubagentLine> = emptyList(),
)
