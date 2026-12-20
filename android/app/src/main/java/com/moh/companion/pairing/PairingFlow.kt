package com.moh.companion.pairing

import android.content.Context
import android.os.Build
import android.util.Log
import com.moh.companion.data.PairingRepository
import com.moh.companion.data.local.PairingStore
import com.moh.companion.data.local.TokenVault
import com.moh.companion.net.MohEndpoint
import com.moh.companion.net.MohException
import com.moh.companion.net.PinnedClients
import com.moh.companion.net.dto.PairCompleteRequest
import com.moh.companion.net.dto.PairCompleteResponse
import com.moh.companion.notify.ConnectionService
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.longOrNull
import java.net.URI
import java.net.URISyntaxException
import java.net.URLDecoder

/** Данные из QR `moh://pair?v=1&h=&p=&c=&fp=` или из ручного ввода. */
data class PairingPayload(val host: String, val port: Int, val code: String, val fingerprint: String)

private val HOST_PATTERN = Regex("[A-Za-z0-9.\\-:\\[\\]]+")
private val CODE_PATTERN = Regex("[0-9]{6}")
private val FULL_FP_PATTERN = Regex("[0-9a-f]{64}")

/**
 * Разбор `moh://pair?v=1&h=<ip>&p=<port>&c=<код>&fp=<sha256>`.
 * Возвращает null, если схема, версия, адрес, порт, код или отпечаток не проходят проверку.
 */
fun parsePairingUri(raw: String): PairingPayload? {
    val uri = try {
        URI(raw.trim())
    } catch (e: URISyntaxException) {
        return null
    }
    if (!uri.scheme.equals("moh", ignoreCase = true)) return null
    if (!uri.host.equals("pair", ignoreCase = true)) return null
    val params = parseQuery(uri.rawQuery ?: return null) ?: return null

    if (params["v"] != "1") return null
    val host = params["h"]?.trim().orEmpty()
    if (host.isEmpty() || !HOST_PATTERN.matches(host)) return null
    val port = params["p"]?.toIntOrNull() ?: return null
    if (port !in 1..65535) return null
    val code = params["c"] ?: return null
    if (!CODE_PATTERN.matches(code)) return null
    val fp = params["fp"]?.lowercase() ?: return null
    if (!FULL_FP_PATTERN.matches(fp)) return null
    return PairingPayload(host, port, code, fp)
}

/** Параметры query. Повтор ключа или пустой ключ делают QR некорректным. */
private fun parseQuery(rawQuery: String): Map<String, String>? {
    val out = HashMap<String, String>()
    for (part in rawQuery.split('&')) {
        if (part.isEmpty()) continue
        val eq = part.indexOf('=')
        if (eq <= 0) return null
        val key = URLDecoder.decode(part.substring(0, eq), "UTF-8")
        val value = URLDecoder.decode(part.substring(eq + 1), "UTF-8")
        if (out.containsKey(key)) return null
        out[key] = value
    }
    return out
}

sealed class PairingResult {
    object Success : PairingResult()
    data class Failed(val message: String) : PairingResult()
}

/**
 * Сопряжение: закрепление по отпечатку, POST /api/pair/complete с deviceId и Build.MODEL,
 * токен в TokenVault, адрес и имя ПК в PairingStore, затем старт ConnectionService.
 *
 * Короткий отпечаток (16 hex из ручного ввода) проверяется как префикс. После успеха сохраняется
 * полный отпечаток, который увидел TLS-клиент, и дальнейшие подключения закрепляются полностью.
 */
class PairingController(
    private val context: Context,
    private val store: PairingStore,
    private val vault: TokenVault,
    private val pairing: PairingRepository,
) {
    suspend fun pair(payload: PairingPayload): PairingResult =
        pair(payload.host, payload.port, payload.code, payload.fingerprint)

    suspend fun pair(host: String, port: Int, code: String, fingerprint: String): PairingResult =
        withContext(Dispatchers.IO) {
            // Без доступа к локальной сети (Android 17+) запрос к ПК не уйдёт: система
            // молча отбрасывает пакет. Не тратьм код и не показываем «Нет связи с ПК».
            if (!hasLocalNetworkPermission(context)) {
                Log.w("MohPairing", "pairing: нет доступа к локальной сети (разрешение не выдано)")
                return@withContext PairingResult.Failed(
                    "Нет доступа к локальной сети. Система блокирует приложению доступ к LAN: разрешите доступ и повторите попытку."
                )
            }
            val fp = fingerprint.trim().lowercase()
            Log.i("MohPairing", "pairing: $host:$port (отпечаток ${fp.take(8)}…)")
            val endpoint = try {
                MohEndpoint(host.trim(), port, fp)
            } catch (e: IllegalArgumentException) {
                Log.w("MohPairing", "pairing: неверный адрес, порт или отпечаток")
                return@withContext PairingResult.Failed("Проверьте адрес, порт и отпечаток.")
            }
            val deviceId = store.ensureDeviceId()
            val response: PairCompleteResponse = try {
                pairing.complete(endpoint, PairCompleteRequest(code.trim(), deviceId, Build.MODEL))
            } catch (e: MohException) {
                Log.w("MohPairing", "pairing не удался: ${e.javaClass.simpleName}: ${e.message}")
                return@withContext PairingResult.Failed(errorMessage(e))
            }
            val observed = PinnedClients.get(fp).observedFingerprint
            val fullFp = if (fp.length == FULL_FP_LENGTH) fp else observed ?: fp
            val pinned = MohEndpoint(endpoint.host, endpoint.port, fullFp)
            val pcName = try {
                pairing.health(pinned).name.ifBlank { host.trim() }
            } catch (e: MohException) {
                host.trim()
            }
            vault.save(response.token)
            store.savePairing(pinned, pcName, System.currentTimeMillis())
            ConnectionService.start(context)
            Log.i("MohPairing", "pairing завершён: токен сохранён, сервис соединения запускается")
            PairingResult.Success
        }

    companion object {
        private const val FULL_FP_LENGTH = 64

        /** Текст ошибки для экрана. Формулировки совпадают с ui-mobile (pairError). */
        fun errorMessage(e: MohException): String = when (e) {
            is MohException.Unauthorized -> {
                val left = (e.body?.get("attempts_left") as? JsonPrimitive)?.longOrNull
                when {
                    left == null -> "Неверный код."
                    left > 0 -> "Неверный код. Осталось попыток: $left."
                    else -> "Неверный код. Попытки закончились, создайте новый код на ПК."
                }
            }
            is MohException.Server -> when (e.status) {
                410 -> "Код истёк. Создайте новый код на ПК."
                429 -> "Слишком много неверных попыток. Подождите или создайте новый код на ПК."
                else -> "Не удалось выполнить сопряжение (HTTP ${e.status})."
            }
            is MohException.Offline -> "Нет связи с ПК. Проверьте, что Moh запущен и телефон в той же сети."
            is MohException.Untrusted -> "Сертификат ПК не совпал с отпечатком. Проверьте код на экране ПК."
            is MohException.Protocol -> "Неожиданный ответ ПК."
            is MohException.NotPaired -> "Устройство не сопряжено."
        }
    }
}
