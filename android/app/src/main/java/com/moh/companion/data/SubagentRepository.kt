package com.moh.companion.data

import com.moh.companion.net.MohHttp
import com.moh.companion.net.dto.Subagent
import com.moh.companion.net.dto.SubagentChat
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.put

/** Суб-агенты проекта: карточки, чат делегата, остановка. */
class SubagentRepository(private val http: MohHttp) {

    suspend fun list(workspaceId: String): List<Subagent> = http.call("subagents_list", buildJsonObject {
        put("workspace_id", workspaceId)
    })

    /** Чат делегата: хвост последних [tail] строк чата. */
    suspend fun chat(workspaceId: String, id: String, tail: Int = 60): SubagentChat =
        http.call("subagents_chat", buildJsonObject {
            put("workspace_id", workspaceId)
            put("id", id)
            put("tail", tail)
        })

    /** true — суб-агент был в работе и остановлен. */
    suspend fun stop(workspaceId: String, id: String): Boolean = http.call("subagents_stop", buildJsonObject {
        put("workspace_id", workspaceId)
        put("id", id)
    })
}