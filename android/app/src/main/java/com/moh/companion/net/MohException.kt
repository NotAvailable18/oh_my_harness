package com.moh.companion.net

import kotlinx.serialization.json.JsonObject

/** Ошибки клиента моста. Маппинг HTTP-статусов и сетевых сбоев — в [MohHttp]. */
sealed class MohException(message: String, cause: Throwable? = null) : Exception(message, cause) {
    /** HTTP 401: токен неизвестен или отозван. [body] — разобранное тело (например, attempts_left при сопряжении). */
    class Unauthorized(val body: JsonObject? = null) : MohException("unauthorized")

    /** Сетевой сбой: нет соединения, таймаут, DNS. */
    class Offline(cause: Throwable? = null) : MohException("offline", cause)

    /** TLS: сертификат ПК не совпал с закреплённым отпечатком. */
    class Untrusted(cause: Throwable? = null) : MohException("certificate does not match the pinned fingerprint", cause)

    /** Прочий HTTP-статус. [serverError] — поле `error` из тела либо код статуса. */
    class Server(val status: Int, val serverError: String, val body: JsonObject? = null) :
        MohException("HTTP $status: $serverError")

    /** Ответ не соответствует ожидаемой схеме. */
    class Protocol(message: String, cause: Throwable? = null) : MohException(message, cause)

    /** Устройство не сопряжено: нет эндпоинта. */
    object NotPaired : MohException("device is not paired")
}
