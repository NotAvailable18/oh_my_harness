package com.moh.companion.net

import kotlinx.coroutines.suspendCancellableCoroutine
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import kotlinx.serialization.SerializationException
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.contentOrNull
import kotlinx.serialization.serializer
import okhttp3.Call
import okhttp3.Callback
import okhttp3.MediaType.Companion.toMediaType
import okhttp3.Request
import okhttp3.RequestBody.Companion.toRequestBody
import okhttp3.Response
import java.io.IOException
import java.security.cert.CertificateException

/**
 * HTTP-клиент моста: `POST {base}/api/{cmd}` с JSON-телом и `Authorization: Bearer`.
 * Эндпоинт и токен читаются на каждый запрос, поэтому смена сопряжения действует сразу.
 */
class MohHttp(
    private val endpointProvider: suspend () -> MohEndpoint?,
    private val tokenProvider: suspend () -> String?,
) {
    @PublishedApi
    internal val json: Json = MohJson.instance

    /** Команда `POST /api/<cmd>`. Сетевые вызовы выполняются на Dispatchers.IO. */
    suspend inline fun <reified T> call(cmd: String, body: JsonObject = JsonObject(emptyMap())): T {
        val text = requestText(cmd, body, post = true)
        try {
            return json.decodeFromString(serializer<T>(), text)
        } catch (e: SerializationException) {
            throw MohException.Protocol("unexpected response for $cmd", e)
        }
    }

    /** `GET /api/<path>` без тела, например health. */
    suspend inline fun <reified T> get(path: String): T {
        val text = requestText(path, JsonObject(emptyMap()), post = false)
        try {
            return json.decodeFromString(serializer<T>(), text)
        } catch (e: SerializationException) {
            throw MohException.Protocol("unexpected response for $path", e)
        }
    }

    @PublishedApi
    internal suspend fun requestText(path: String, body: JsonObject, post: Boolean): String {
        val endpoint = endpointProvider() ?: throw MohException.NotPaired
        return execute(endpoint, path, body, post, tokenProvider())
    }

    @PublishedApi
    internal suspend fun execute(
        endpoint: MohEndpoint,
        path: String,
        body: JsonObject,
        post: Boolean,
        token: String?,
    ): String = withContext(Dispatchers.IO) {
        val builder = Request.Builder()
            .url(endpoint.apiUrl(path))
            .header("Accept", "application/json")
        if (post) builder.post(body.toString().toRequestBody(JSON_TYPE)) else builder.get()
        if (!token.isNullOrEmpty()) builder.header("Authorization", "Bearer $token")

        val client = PinnedClients.get(endpoint.fingerprint).client
        android.util.Log.i("MohHttp", "request ${if (post) "POST" else "GET"} ${endpoint.apiUrl(path)}")
        val response = try {
            client.newCall(builder.build()).await()
        } catch (e: IOException) {
            throw classify(e)
        }
        response.use { resp ->
            val text = try {
                resp.body.string()
            } catch (e: IOException) {
                throw classify(e)
            }
            when {
                resp.code == 401 -> throw MohException.Unauthorized(parseObject(text))
                !resp.isSuccessful -> throw MohException.Server(resp.code, errorText(resp.code, text), parseObject(text))
                else -> text
            }
        }
    }

    private fun classify(e: IOException): MohException {
        val pinMismatch = generateSequence<Throwable>(e) { it.cause }.any { it is CertificateException }
        android.util.Log.w("MohHttp", "request failed (${if (pinMismatch) "pin" else "net"}): ${e.javaClass.name}: ${e.message}", e)
        return if (pinMismatch) MohException.Untrusted(e) else MohException.Offline(e)
    }

    private fun parseObject(text: String): JsonObject? =
        runCatching { json.parseToJsonElement(text) as? JsonObject }.getOrNull()

    private fun errorText(code: Int, text: String): String {
        val msg = (parseObject(text)?.get("error") as? JsonPrimitive)?.contentOrNull
        return if (msg.isNullOrBlank()) "HTTP $code" else msg
    }

    private suspend fun Call.await(): Response = suspendCancellableCoroutine { cont ->
        cont.invokeOnCancellation { cancel() }
        enqueue(object : Callback {
            override fun onFailure(call: Call, e: IOException) {
                if (cont.isActive) cont.resumeWith(Result.failure(e))
            }

            override fun onResponse(call: Call, response: Response) {
                if (cont.isActive) cont.resume(response) { response.close() } else response.close()
            }
        })
    }

    companion object {
        private val JSON_TYPE = "application/json; charset=utf-8".toMediaType()

        /** Клиент без токена: сопряжение, health и другие открытые маршруты. */
        fun forEndpoint(endpoint: MohEndpoint): MohHttp = MohHttp({ endpoint }, { null })
    }
}
