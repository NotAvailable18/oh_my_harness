package com.moh.companion.net

import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.channels.BufferOverflow
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharedFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asSharedFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.launch
import kotlinx.coroutines.suspendCancellableCoroutine
import okhttp3.Request
import okhttp3.Response
import okhttp3.WebSocket
import okhttp3.WebSocketListener
import java.util.concurrent.atomic.AtomicBoolean

sealed interface ConnectionState {
    data object Idle : ConnectionState
    data object Connecting : ConnectionState
    data object Online : ConnectionState
    data class Offline(val retryInMs: Long) : ConnectionState
    /** Сервер отозвал устройство (код 4401 или 401 при апгрейде). Переподключения не будет. */
    data object Revoked : ConnectionState
}

/**
 * Постоянный WebSocket к ПК: `wss://host:port/ws?access_token=…` плюс заголовок Authorization.
 * Переподключение с backoff, пинги — на уровне OkHttp (20 с). После серии неудач вызывается [relocate] (поиск ПК по mDNS).
 */
class MohSocket(
    private val endpointProvider: suspend () -> MohEndpoint?,
    private val tokenProvider: suspend () -> String?,
    private val scope: CoroutineScope,
    private val onRevoked: suspend () -> Unit,
    private val clock: () -> Long = { System.currentTimeMillis() },
    /**
     * Вызывается, когда подряд не удалось подключиться [RELOCATE_AFTER_FAILURES] раз (затем на каждые столько же).
     * Возвращает уже сохранённый новый адрес или null, если адрес прежний или ПК не найден.
     */
    private val relocate: (suspend (MohEndpoint) -> MohEndpoint?)? = null,
) {
    private val json = MohJson.instance
    private val lock = Any()

    private val _state = MutableStateFlow<ConnectionState>(ConnectionState.Idle)
    val state: StateFlow<ConnectionState> = _state.asStateFlow()

    /** Поток кадров. Переполнение сбрасывает самые старые кадры: клиент перезапросит состояние по moh://lagged. */
    private val _events = MutableSharedFlow<MohEnvelope>(
        extraBufferCapacity = 256,
        onBufferOverflow = BufferOverflow.DROP_OLDEST,
    )
    val events: SharedFlow<MohEnvelope> = _events.asSharedFlow()

    @Volatile
    var lastSeq: Long = 0
        private set

    private var job: Job? = null

    @Volatile
    private var live: WebSocket? = null

    fun start() {
        synchronized(lock) {
            if (job?.isActive == true) return
            job = scope.launch { runLoop() }
        }
    }

    fun stop() {
        synchronized(lock) {
            job?.cancel()
            job = null
        }
        live?.cancel()
        live = null
        _state.value = ConnectionState.Idle
    }

    private enum class Outcome { REVOKED, ONLINE_THEN_CLOSED, NEVER_ONLINE }

    private suspend fun runLoop() {
        var attempt = 0
        // подряд неудачных попыток, не дошедших до онлайна; сбрасывается при любом подключении
        var failures = 0
        while (true) {
            val endpoint = endpointProvider()
            val token = tokenProvider()
            if (endpoint == null || token.isNullOrEmpty()) {
                _state.value = ConnectionState.Idle
                return
            }
            _state.value = ConnectionState.Connecting
            when (connectOnce(endpoint, token)) {
                Outcome.REVOKED -> {
                    _state.value = ConnectionState.Revoked
                    onRevoked()
                    return
                }
                Outcome.ONLINE_THEN_CLOSED -> {
                    attempt = 0
                    failures = 0
                }
                Outcome.NEVER_ONLINE -> failures++
            }
            val wait = Backoff.delayMs(attempt)
            attempt++
            _state.value = ConnectionState.Offline(wait)
            val reloc = relocate
            if (reloc != null && isRelocationDue(failures)) {
                val moved = relocateSafely(reloc, endpoint)
                if (moved != null) {
                    // адрес уже сохранён: переподключаемся сразу, без ожидания backoff
                    attempt = 0
                    failures = 0
                    continue
                }
            }
            delay(wait)
        }
    }

    /** Сбой поиска не должен останавливать переподключение; отмена корутины пробрасывается. */
    private suspend fun relocateSafely(
        search: suspend (MohEndpoint) -> MohEndpoint?,
        endpoint: MohEndpoint,
    ): MohEndpoint? = try {
        search(endpoint)
    } catch (e: CancellationException) {
        throw e
    } catch (e: Exception) {
        null
    }

    private suspend fun connectOnce(endpoint: MohEndpoint, token: String): Outcome =
        suspendCancellableCoroutine { cont ->
            val online = AtomicBoolean(false)
            fun finish(outcome: Outcome) {
                if (cont.isActive) cont.resume(outcome) { }
            }
            val request = Request.Builder()
                .url(endpoint.wsUrl(token))
                .header("Authorization", "Bearer $token")
                .build()
            val ws = PinnedClients.get(endpoint.fingerprint).client.newWebSocket(request, object : WebSocketListener() {
                override fun onOpen(webSocket: WebSocket, response: Response) {
                    online.set(true)
                    _state.value = ConnectionState.Online
                    // после (пере)подключения состояние могло устареть: просим перезапросить
                    _events.tryEmit(MohEnvelope.lagged(0, "reconnect", clock()))
                }

                override fun onMessage(webSocket: WebSocket, text: String) {
                    handleFrame(text)
                }

                override fun onClosing(webSocket: WebSocket, code: Int, reason: String) {
                    webSocket.close(code, null)
                    finish(outcomeFor(code, online.get()))
                }

                override fun onClosed(webSocket: WebSocket, code: Int, reason: String) {
                    finish(outcomeFor(code, online.get()))
                }

                override fun onFailure(webSocket: WebSocket, t: Throwable, response: Response?) {
                    val outcome = when {
                        response?.code == 401 -> Outcome.REVOKED
                        online.get() -> Outcome.ONLINE_THEN_CLOSED
                        else -> Outcome.NEVER_ONLINE
                    }
                    finish(outcome)
                }
            })
            live = ws
            cont.invokeOnCancellation { ws.cancel() }
        }

    private fun outcomeFor(code: Int, wasOnline: Boolean): Outcome = when {
        code == CLOSE_REVOKED -> Outcome.REVOKED
        wasOnline -> Outcome.ONLINE_THEN_CLOSED
        else -> Outcome.NEVER_ONLINE
    }

    private fun handleFrame(text: String) {
        val env = try {
            json.decodeFromString(MohEnvelope.serializer(), text)
        } catch (e: IllegalArgumentException) {
            // SerializationException наследует IllegalArgumentException: битый кадр пропускаем
            return
        }
        if (env.seq > 0) {
            val prev = lastSeq
            if (prev > 0 && env.seq > prev + 1) {
                _events.tryEmit(MohEnvelope.lagged(env.seq - prev - 1, "gap", clock()))
            }
            lastSeq = env.seq
        }
        _events.tryEmit(env)
    }

    companion object {
        /** Код закрытия сервера при отзыве устройства. */
        const val CLOSE_REVOKED = 4401

        /** Число неудач подряд, после которого ищем ПК по mDNS. Поиск повторяется на каждые столько же неудач. */
        const val RELOCATE_AFTER_FAILURES = 3

        /** Поиск нужен после каждых [RELOCATE_AFTER_FAILURES] неудач подряд, но не до первой. */
        internal fun isRelocationDue(failures: Int): Boolean =
            failures > 0 && failures % RELOCATE_AFTER_FAILURES == 0
    }
}
