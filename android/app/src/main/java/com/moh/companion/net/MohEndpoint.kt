package com.moh.companion.net

import okhttp3.HttpUrl

/**
 * Адрес ПК и закреплённый отпечаток. Только https/wss: cleartext не поддерживается.
 * [fingerprint] — 64 hex (полный SHA-256) или 16 hex (короткий префикс из ручного ввода).
 */
data class MohEndpoint(val host: String, val port: Int, val fingerprint: String) {
    init {
        require(host.isNotBlank()) { "host is blank" }
        require(port in 1..65535) { "port out of range" }
        require(PinnedTls.isValidPin(fingerprint)) { "fingerprint must be 16 or 64 hex characters" }
    }

    private fun base(): HttpUrl.Builder = HttpUrl.Builder().scheme("https").host(host).port(port)

    fun apiUrl(path: String): HttpUrl = base().addPathSegment("api").addPathSegments(path).build()

    /** WebSocket-адрес. Токен попадает в query и не должен логироваться. */
    fun wsUrl(token: String): HttpUrl =
        base().addPathSegment("ws").addQueryParameter("access_token", token).build()

    override fun toString(): String = "MohEndpoint($host:$port)"
}
