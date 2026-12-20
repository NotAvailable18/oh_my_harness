package com.moh.companion.data

import com.moh.companion.net.MohHttp
import com.moh.companion.net.dto.Note
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.put

/** Заметки (глобальные, без проекта). */
class NoteRepository(private val http: MohHttp) {

    suspend fun list(query: String? = null): List<Note> = http.call("notes_list", buildJsonObject {
        if (query != null) put("query", query)
    })

    suspend fun get(id: String): Note? = http.call("notes_get", buildJsonObject { put("id", id) })

    suspend fun create(title: String, content: String = "", tags: List<String>? = null): Note =
        http.call("notes_create", buildJsonObject {
            put("title", title)
            put("content", content)
            if (tags != null) put("tags", JsonArray(tags.map { JsonPrimitive(it) }))
        })

    suspend fun update(id: String, title: String? = null, content: String? = null, tags: List<String>? = null): Note? =
        http.call("notes_update", buildJsonObject {
            put("id", id)
            if (title != null) put("title", title)
            if (content != null) put("content", content)
            if (tags != null) put("tags", JsonArray(tags.map { JsonPrimitive(it) }))
        })

    suspend fun delete(id: String): Boolean = http.call("notes_delete", buildJsonObject { put("id", id) })
}
