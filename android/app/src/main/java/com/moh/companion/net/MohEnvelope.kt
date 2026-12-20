package com.moh.companion.net

import kotlinx.serialization.Serializable
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonNull
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.put

/** Кадр WebSocket: `{seq, ts, name, payload}`. `seq` монотонный, нужен для обнаружения пропусков. */
@Serializable
data class MohEnvelope(
    val seq: Long = 0,
    val ts: Long = 0,
    val name: String,
    val payload: JsonElement = JsonNull,
) {
    companion object {
        const val LAGGED = "moh://lagged"

        /** Синтетический кадр: приложение должно перезапросить состояние (задачи, сессию, открытые вопросы). */
        fun lagged(missed: Long, reason: String, ts: Long): MohEnvelope = MohEnvelope(
            seq = 0,
            ts = ts,
            name = LAGGED,
            payload = buildJsonObject {
                put("missed", missed)
                put("reason", reason)
            },
        )
    }
}
