package com.moh.companion.data

import com.moh.companion.net.MohHttp
import com.moh.companion.net.dto.ArchivedWorkspace
import com.moh.companion.net.dto.Workspace
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.put

/** Проекты (воркспейсы) и их архив. */
class WorkspaceRepository(private val http: MohHttp) {

    suspend fun appRoot(): String = http.call("app_root")

    suspend fun list(): List<Workspace> = http.call("list_workspaces")

    suspend fun add(path: String, name: String? = null, icon: String? = null): Workspace =
        http.call("add_workspace", buildJsonObject {
            put("path", path)
            if (name != null) put("name", name)
            if (icon != null) put("icon", icon)
        })

    suspend fun remove(id: String): Boolean = http.call("remove_workspace", buildJsonObject { put("id", id) })

    suspend fun archive(id: String): ArchivedWorkspace = http.call("archive_workspace", buildJsonObject { put("id", id) })

    suspend fun archives(): List<ArchivedWorkspace> = http.call("list_archives")

    suspend fun restore(id: String): Workspace = http.call("restore_workspace", buildJsonObject { put("id", id) })
}
