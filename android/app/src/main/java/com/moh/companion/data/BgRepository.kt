package com.moh.companion.data

import com.moh.companion.net.MohHttp
import com.moh.companion.net.dto.BgJob
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.put

/**
 * Фоновые задачи процесса (bg_exec агента). Список глобальный — не привязан
 * к проекту или сессии; остановка добивает дерево процессов на ПК.
 */
class BgRepository(private val http: MohHttp) {

    suspend fun list(): List<BgJob> = http.call("bg_list")

    /** Хвост лога: последние [tailLines] строк. */
    suspend fun output(id: String, tailLines: Int = 200): String = http.call("bg_output", buildJsonObject {
        put("id", id)
        put("tail_lines", tailLines)
    })

    /** true — задача была в работе и остановлена. */
    suspend fun stop(id: String): Boolean = http.call("bg_stop", buildJsonObject {
        put("id", id)
    })
}