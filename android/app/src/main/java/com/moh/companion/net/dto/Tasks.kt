package com.moh.companion.net.dto

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable

/** Статусы задач: `todo`, `doing`, `done`. Строкой, чтобы не падать на новых значениях. */
object TaskStatus {
    const val TODO = "todo"
    const val DOING = "doing"
    const val DONE = "done"
}

/** Задача глобального Todo (`harness::db::Task`). */
@Serializable
data class Task(
    val id: Long,
    val title: String = "",
    val description: String? = null,
    val prompt: String? = null,
    @SerialName("workspace_path") val workspacePath: String? = null,
    @SerialName("task_type_id") val taskTypeId: Long? = null,
    @SerialName("model_id") val modelId: String? = null,
    val status: String = TaskStatus.TODO,
    val priority: String? = null,
    @SerialName("session_id") val sessionId: String? = null,
    @SerialName("queued_at") val queuedAt: String? = null,
    @SerialName("queue_position") val queuePosition: Long? = null,
    val pinned: Boolean = false,
    @SerialName("pinned_at") val pinnedAt: String? = null,
    @SerialName("current_stage") val currentStage: String? = null,
    @SerialName("plan_progress") val planProgress: String? = null,
    @SerialName("created_at") val createdAt: String = "",
    @SerialName("updated_at") val updatedAt: String = "",
    @SerialName("started_at") val startedAt: String? = null,
    @SerialName("finished_at") val finishedAt: String? = null,
    @SerialName("task_type_name") val taskTypeName: String? = null,
)

/** Тело `todo_add`: поле `input`. Поля с null не отправляются. */
@Serializable
data class TaskNew(
    val title: String,
    val description: String? = null,
    val prompt: String? = null,
    @SerialName("workspace_path") val workspacePath: String? = null,
    @SerialName("task_type") val taskType: String? = null,
    @SerialName("model_id") val modelId: String? = null,
    val priority: String? = null,
)

/** Тип задачи (справочник). */
@Serializable
data class TaskType(
    val id: Long,
    val name: String = "",
    @SerialName("created_at") val createdAt: String = "",
)
