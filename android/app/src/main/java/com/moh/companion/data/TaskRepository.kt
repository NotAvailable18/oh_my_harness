package com.moh.companion.data

import com.moh.companion.net.MohHttp
import com.moh.companion.net.dto.Task
import com.moh.companion.net.dto.TaskNew
import com.moh.companion.net.dto.TaskType
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.put

/**
 * Глобальный Todo. Ответы start/stop/complete содержат разный набор ключей,
 * поэтому возвращаются как JsonObject. [update] принимает уже собранный patch,
 * потому что null в patch означает «очистить поле», а не «не менять».
 */
class TaskRepository(private val http: MohHttp) {

    suspend fun list(workspacePath: String? = null): List<Task> = http.call("todo_list", buildJsonObject {
        if (workspacePath != null) put("workspace_path", workspacePath)
    })

    suspend fun get(id: Long): Task? = http.call("todo_get", idBody(id))

    suspend fun add(input: TaskNew): Task = http.call("todo_add", buildJsonObject {
        put("input", toJsonElement(input))
    })

    suspend fun update(id: Long, patch: JsonObject): Task? = http.call("todo_update", buildJsonObject {
        put("id", id)
        put("patch", patch)
    })

    suspend fun delete(id: Long): Boolean = http.call("todo_delete", idBody(id))

    suspend fun start(id: Long): JsonObject = http.call("todo_start", idBody(id))

    suspend fun stop(id: Long): JsonObject = http.call("todo_stop", idBody(id))

    suspend fun complete(id: Long): JsonObject = http.call("todo_complete", idBody(id))

    suspend fun queueList(): List<Task> = http.call("todo_queue_list")

    suspend fun reorderQueue(ids: List<Long>): JsonElement = http.call("todo_reorder_queue", buildJsonObject {
        put("ids", JsonArray(ids.map { JsonPrimitive(it) }))
    })

    suspend fun startNext(): JsonObject = http.call("todo_start_next")

    suspend fun removeFromQueue(id: Long): Boolean = http.call("todo_remove_from_queue", idBody(id))

    suspend fun pin(id: Long, pinned: Boolean): Task? = http.call("todo_pin", buildJsonObject {
        put("id", id)
        put("pinned", pinned)
    })

    suspend fun taskTypes(): List<TaskType> = http.call("task_types_list")

    suspend fun upsertTaskType(name: String): TaskType = http.call("task_types_upsert", buildJsonObject {
        put("name", name)
    })

    suspend fun deleteTaskType(id: Long): Boolean = http.call("task_types_delete", idBody(id))

    private fun idBody(id: Long) = buildJsonObject { put("id", id) }
}
