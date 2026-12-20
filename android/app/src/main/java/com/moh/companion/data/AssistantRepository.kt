package com.moh.companion.data

import com.moh.companion.net.MohHttp
import com.moh.companion.net.dto.Attachment
import com.moh.companion.net.dto.SecretaryMessage
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.put

/**
 * Секретарь (ассистент) для мобильного клиента: scope = "mobile", свой журнал и своя озвучка.
 * Ответ `secretary_send` приходит только по окончании хода; текст идёт событиями `secretary://event`.
 */
class AssistantRepository(private val http: MohHttp) {

    /** Запуск хода. [tts] = явный запрос звука; мастер-переключатель ПК учитывает сервер. */
    suspend fun send(
        text: String,
        attachments: List<Attachment>? = null,
        tts: Boolean? = null,
        scope: String = SCOPE_MOBILE,
    ): JsonElement = http.call("secretary_send", buildJsonObject {
        put("text", text)
        if (attachments != null) put("attachments", toJsonElement(attachments))
        put("scope", scope)
        if (tts != null) put("tts", tts)
    })

    /** Журнал секретаря по области, по возрастанию id. Сервер отдаёт последние [limit] записей. */
    suspend fun messages(limit: Long? = null, scope: String = SCOPE_MOBILE): List<SecretaryMessage> =
        http.call("secretary_messages_list", buildJsonObject {
            if (limit != null) put("limit", limit)
            put("scope", scope)
        })

    /** Очистка журнала области. Возвращает число удалённых записей. */
    suspend fun clearHistory(scope: String = SCOPE_MOBILE): Long = http.call("secretary_clear_history", buildJsonObject {
        put("scope", scope)
    })

    companion object {
        const val SCOPE_MOBILE = "mobile"
    }
}
