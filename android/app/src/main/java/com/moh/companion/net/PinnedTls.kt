package com.moh.companion.net

import okhttp3.ConnectionSpec
import okhttp3.OkHttpClient
import java.security.MessageDigest
import java.security.SecureRandom
import java.security.cert.CertificateException
import java.security.cert.X509Certificate
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicReference
import javax.net.ssl.SSLContext
import javax.net.ssl.SSLSocketFactory
import javax.net.ssl.TrustManager
import javax.net.ssl.X509TrustManager

/**
 * Закрепление сертификата ПК. Единственный якорь доверия — отпечаток листового сертификата
 * (SHA-256 от DER, lowercase hex). Имя хоста и срок не проверяются: сертификат самоподписан.
 */
object PinnedTls {
    const val FULL_LENGTH = 64
    const val SHORT_LENGTH = 16

    private val HEX = "0123456789abcdef".toCharArray()

    fun sha256Hex(der: ByteArray): String {
        val digest = MessageDigest.getInstance("SHA-256").digest(der)
        val out = StringBuilder(digest.size * 2)
        for (b in digest) {
            val v = b.toInt() and 0xFF
            out.append(HEX[v ushr 4]).append(HEX[v and 0x0F])
        }
        return out.toString()
    }

    fun fingerprintOf(cert: X509Certificate): String = sha256Hex(cert.encoded)

    /**
     * Сравнение без учёта регистра. Полный отпечаток (64) сравнивается целиком,
     * короткий (16, из ручного ввода) — как префикс полного. Иные длины отвергаются.
     */
    fun matches(observed: String, pinned: String): Boolean {
        val o = observed.lowercase()
        val p = pinned.lowercase()
        if (o.length != FULL_LENGTH) return false
        return when (p.length) {
            FULL_LENGTH -> MessageDigest.isEqual(o.toByteArray(Charsets.US_ASCII), p.toByteArray(Charsets.US_ASCII))
            SHORT_LENGTH -> o.startsWith(p)
            else -> false
        }
    }

    fun isValidPin(pin: String): Boolean =
        (pin.length == FULL_LENGTH || pin.length == SHORT_LENGTH) &&
            pin.all { it in '0'..'9' || it in 'a'..'f' || it in 'A'..'F' }

    fun socketFactoryFor(trust: X509TrustManager): SSLSocketFactory {
        val ctx = SSLContext.getInstance("TLS")
        ctx.init(null, arrayOf<TrustManager>(trust), SecureRandom())
        return ctx.socketFactory
    }
}

/** Доверяет только листовому сертификату с закреплённым отпечатком. */
class PinnedTrustManager(private val pin: String) : X509TrustManager {
    private val lastMatched = AtomicReference<String?>(null)

    /** Полный отпечаток последнего совпавшего сертификата. Нужен, чтобы сохранить полный отпечаток после ручного ввода короткого. */
    val observedFingerprint: String? get() = lastMatched.get()

    override fun checkClientTrusted(chain: Array<out X509Certificate>, authType: String) {
        throw CertificateException("client certificates are not used")
    }

    override fun checkServerTrusted(chain: Array<out X509Certificate>, authType: String) {
        val leaf = chain.firstOrNull() ?: throw CertificateException("empty certificate chain")
        val fp = PinnedTls.fingerprintOf(leaf)
        if (!PinnedTls.matches(fp, pin)) {
            throw CertificateException("certificate fingerprint does not match the pinned value")
        }
        lastMatched.set(fp)
    }

    override fun getAcceptedIssuers(): Array<X509Certificate> = emptyArray()
}

/** OkHttp-клиент под один отпечаток. Запрещает cleartext, имя хоста не проверяет. */
class PinnedClient internal constructor(val pin: String) {
    private val trust = PinnedTrustManager(pin)

    val client: OkHttpClient = OkHttpClient.Builder()
        .sslSocketFactory(PinnedTls.socketFactoryFor(trust), trust)
        .hostnameVerifier { _, _ -> true }
        .connectionSpecs(listOf(ConnectionSpec.MODERN_TLS))
        .connectTimeout(10, TimeUnit.SECONDS)
        // run_turn держит ответ до конца хода: читать можно долго, живость проверяет ping WebSocket
        .readTimeout(15, TimeUnit.MINUTES)
        .writeTimeout(30, TimeUnit.SECONDS)
        .pingInterval(20, TimeUnit.SECONDS)
        .build()

    val observedFingerprint: String? get() = trust.observedFingerprint
}

/** Кэш клиентов по отпечатку: клиенты тяжёлые, пул соединений должен переиспользоваться. */
object PinnedClients {
    private val cache = ConcurrentHashMap<String, PinnedClient>()

    fun get(pin: String): PinnedClient {
        val key = pin.lowercase()
        return cache.getOrPut(key) { PinnedClient(key) }
    }

    fun clear() {
        cache.clear()
    }
}
