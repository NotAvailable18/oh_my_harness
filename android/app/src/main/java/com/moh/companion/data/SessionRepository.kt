package com.moh.companion.data

import com.moh.companion.net.MohHttp
import com.moh.companion.net.dto.Block
import com.moh.companion.net.dto.SessionMeta
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.put

/** Сессии (чаты) внутри проекта. */
class SessionRepository(private val http: MohHttp) {

    suspend fun list(workspaceId: String): List<SessionMeta> =
        http.call("list_sessions", buildJsonObject { put("workspace_id", workspaceId) })

    suspend fun create(
        workspaceId: String,
        title: String? = null,
        profile: String? = null,
        provider: String? = null,
        model: String? = null,
    ): SessionMeta = http.call("create_session", buildJsonObject {
        put("workspace_id", workspaceId)
        if (title != null) put("title", title)
        if (profile != null) put("profile", profile)
        if (provider != null) put("provider", provider)
        if (model != null) put("model", model)
    })

    /** Таймлайн сессии для GUI. */
    suspend fun load(workspaceId: String, sessionId: String): List<Block> =
        http.call("load_session", sessionBody(workspaceId, sessionId))

    suspend fun delete(workspaceId: String, sessionId: String): Boolean =
        http.call("delete_session", sessionBody(workspaceId, sessionId))

    suspend fun archive(workspaceId: String, sessionId: String): Boolean =
        http.call("archive_session", sessionBody(workspaceId, sessionId))

    suspend fun archived(workspaceId: String): List<SessionMeta> =
        http.call("list_archived_sessions", buildJsonObject { put("workspace_id", workspaceId) })

    suspend fun restore(workspaceId: String, sessionId: String): Boolean =
        http.call("restore_session", sessionBody(workspaceId, sessionId))

    suspend fun setProfile(workspaceId: String, sessionId: String, profile: String): Boolean =
        http.call("set_session_profile", buildJsonObject {
            put("workspace_id", workspaceId)
            put("session_id", sessionId)
            put("profile", profile)
        })

    suspend fun setModel(workspaceId: String, sessionId: String, providerId: String, modelId: String): Boolean =
        http.call("set_session_model", buildJsonObject {
            put("workspace_id", workspaceId)
            put("session_id", sessionId)
            put("provider_id", providerId)
            put("model_id", modelId)
        })

    /** Галка «командная работа»: разрешить сессии спавнить субагентов. */
    suspend fun setSessionSubagents(workspaceId: String, sessionId: String, enabled: Boolean): Boolean =
        http.call("set_session_subagents", buildJsonObject {
            put("workspace_id", workspaceId)
            put("session_id", sessionId)
            put("enabled", enabled)
        })

    private fun sessionBody(workspaceId: String, sessionId: String) = buildJsonObject {
        put("workspace_id", workspaceId)
        put("session_id", sessionId)
    }
}
