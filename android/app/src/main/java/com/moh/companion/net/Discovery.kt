package com.moh.companion.net

import android.content.Context
import android.net.ConnectivityManager
import android.net.NetworkCapabilities
import android.net.nsd.NsdManager
import android.net.nsd.NsdServiceInfo
import android.os.Build
import androidx.annotation.RequiresApi
import androidx.core.content.ContextCompat
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.launch
import kotlinx.coroutines.suspendCancellableCoroutine
import kotlinx.coroutines.withTimeoutOrNull
import java.util.concurrent.Executor

/** ПК, найденный по mDNS и подтверждённый совпадением отпечатка. [host] — IPv4, [fingerprint] — полный отпечаток. */
data class DiscoveredPc(val host: String, val port: Int, val fingerprint: String, val name: String?)

/**
 * Поиск ПК в локальной сети через NsdManager (`_moh._tcp.`). Каждый вызов [discover] — отдельная сессия:
 * слушатели создаются заново и снимаются при успехе, таймауте и отмене. Между вызовами состояния нет.
 */
class Discovery(private val context: Context) {

    /** Есть ли сеть, по которой виден ПК: Wi-Fi, Ethernet или любая сеть с интернетом. Без сети поиск не запускаем. */
    fun hasNetwork(): Boolean {
        val cm = context.getSystemService(Context.CONNECTIVITY_SERVICE) as? ConnectivityManager ?: return false
        return try {
            val network = cm.activeNetwork ?: return false
            val caps = cm.getNetworkCapabilities(network) ?: return false
            caps.hasCapability(NetworkCapabilities.NET_CAPABILITY_INTERNET) ||
                caps.hasTransport(NetworkCapabilities.TRANSPORT_WIFI) ||
                caps.hasTransport(NetworkCapabilities.TRANSPORT_ETHERNET)
        } catch (e: SecurityException) {
            // ACCESS_NETWORK_STATE объявлен в манифесте; если право всё же отозвано, поиск не блокируем
            true
        }
    }

    /**
     * Ищет ПК с TXT `fp`, равным [pinnedFingerprint], и возвращает первый пригодный результат.
     * По истечении [timeoutMs] — null. Некорректный отпечаток или сбой NsdManager тоже дают null.
     */
    suspend fun discover(pinnedFingerprint: String, timeoutMs: Long = DEFAULT_TIMEOUT_MS): DiscoveredPc? {
        val pin = DiscoveryMatch.normalizeFingerprint(pinnedFingerprint) ?: return null
        val nsd = context.getSystemService(Context.NSD_SERVICE) as? NsdManager ?: return null
        val session = DiscoverySession(nsd, pin, ContextCompat.getMainExecutor(context))
        return try {
            withTimeoutOrNull(timeoutMs) { session.await() }
        } finally {
            // поиск останавливается и при успехе, и по таймауту, и при отмене корутины
            session.close()
        }
    }

    companion object {
        const val DEFAULT_TIMEOUT_MS = 5_000L
    }
}

/**
 * Одна сессия поиска. Колбэки NsdManager приходят в произвольном потоке: общее состояние защищено [lock],
 * результат и очередь потокобезопасны сами по себе.
 */
private class DiscoverySession(
    private val nsd: NsdManager,
    private val pin: String,
    private val executor: Executor,
) {
    /** Итог сессии: первое совпавшее объявление, либо null при сбое запуска или закрытии. */
    private val result = CompletableDeferred<DiscoveredPc?>()
    private val lock = Any()
    private val seen = HashSet<String>()           // под lock: имена сервисов, уже взятые в работу
    private val infoCallbacks = ArrayList<Any>()   // под lock: регистрации ServiceInfoCallback, только API 34+
    private var closed = false                     // под lock

    /** Ниже API 34 resolveService допускает одну операцию за раз, поэтому разрешаем по одной. */
    private val legacyQueue = Channel<NsdServiceInfo>(Channel.UNLIMITED)

    private val listener = object : NsdManager.DiscoveryListener {
        override fun onDiscoveryStarted(serviceType: String) = Unit

        override fun onDiscoveryStopped(serviceType: String) = Unit

        override fun onStartDiscoveryFailed(serviceType: String, errorCode: Int) {
            result.complete(null)
        }

        override fun onStopDiscoveryFailed(serviceType: String, errorCode: Int) = Unit

        override fun onServiceFound(serviceInfo: NsdServiceInfo) = onFound(serviceInfo)

        override fun onServiceLost(serviceInfo: NsdServiceInfo) = Unit
    }

    /** Запускает поиск и ждёт результата. Вызывающий обязан вызвать [close] (в finally). */
    suspend fun await(): DiscoveredPc? = coroutineScope {
        val legacy = if (Build.VERSION.SDK_INT < 34) launch { resolveLegacyQueue() } else null
        try {
            startDiscovery()
            result.await()
        } finally {
            legacy?.cancel()
        }
    }

    private fun startDiscovery() {
        try {
            nsd.discoverServices(DiscoveryMatch.SERVICE_TYPE, NsdManager.PROTOCOL_DNS_SD, listener)
        } catch (e: IllegalArgumentException) {
            result.complete(null)
        }
    }

    private fun onFound(info: NsdServiceInfo) {
        val fresh = synchronized(lock) { !closed && seen.add(info.serviceName.orEmpty()) }
        if (!fresh) return
        if (Build.VERSION.SDK_INT >= 34) watch(info) else legacyQueue.trySend(info)
    }

    private fun offer(info: NsdServiceInfo, addresses: List<String>) {
        val pc = DiscoveryMatch.match(pin, info.attributes, info.port, addresses) ?: return
        result.complete(pc)
    }

    /** API 34+: ServiceInfoCallback отдаёт TXT и адреса без устаревшего resolveService. */
    @RequiresApi(34)
    private fun watch(info: NsdServiceInfo) {
        val callback = object : NsdManager.ServiceInfoCallback {
            override fun onServiceInfoCallbackRegistrationFailed(errorCode: Int) = Unit

            override fun onServiceUpdated(serviceInfo: NsdServiceInfo) {
                offer(serviceInfo, serviceInfo.hostAddresses.mapNotNull { it.hostAddress })
            }

            override fun onServiceLost() = Unit

            override fun onServiceInfoCallbackUnregistered() = Unit
        }
        synchronized(lock) {
            if (closed) return
            nsd.registerServiceInfoCallback(info, executor, callback)
            infoCallbacks.add(callback)
        }
    }

    private suspend fun resolveLegacyQueue() {
        for (info in legacyQueue) {
            val resolved = resolveLegacy(info) ?: continue
            offer(resolved, legacyAddresses(resolved))
        }
    }

    /** resolveService и NsdServiceInfo.host устарели с API 34. Эта ветка выполняется только на API ниже 34. */
    @Suppress("DEPRECATION")
    private suspend fun resolveLegacy(info: NsdServiceInfo): NsdServiceInfo? = suspendCancellableCoroutine { cont ->
        val resolver = object : NsdManager.ResolveListener {
            override fun onResolveFailed(serviceInfo: NsdServiceInfo, errorCode: Int) {
                if (cont.isActive) cont.resume(null) { }
            }

            override fun onServiceResolved(serviceInfo: NsdServiceInfo) {
                if (cont.isActive) cont.resume(serviceInfo) { }
            }
        }
        try {
            nsd.resolveService(info, resolver)
        } catch (e: IllegalArgumentException) {
            if (cont.isActive) cont.resume(null) { }
        }
    }

    @Suppress("DEPRECATION")
    private fun legacyAddresses(info: NsdServiceInfo): List<String> = listOfNotNull(info.host?.hostAddress)

    /** Останавливает поиск и снимает все регистрации. Безопасно вызывать повторно и после неудачного старта. */
    fun close() {
        val callbacks = synchronized(lock) {
            if (closed) return
            closed = true
            infoCallbacks.toList().also { infoCallbacks.clear() }
        }
        result.complete(null)
        legacyQueue.close()
        try {
            nsd.stopServiceDiscovery(listener)
        } catch (e: IllegalArgumentException) {
            // слушатель не зарегистрирован (поиск не стартовал): очистке это не мешает
        }
        if (Build.VERSION.SDK_INT >= 34) unregisterInfoCallbacks(callbacks)
    }

    @RequiresApi(34)
    private fun unregisterInfoCallbacks(callbacks: List<Any>) {
        for (callback in callbacks) {
            try {
                nsd.unregisterServiceInfoCallback(callback as NsdManager.ServiceInfoCallback)
            } catch (e: IllegalArgumentException) {
                // регистрация уже снята системой
            }
        }
    }
}
