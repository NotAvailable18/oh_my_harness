package com.moh.companion.notify

import android.app.Notification
import android.app.PendingIntent
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.os.Build
import android.os.IBinder
import androidx.core.app.NotificationCompat
import androidx.core.app.NotificationManagerCompat
import androidx.core.content.ContextCompat
import com.moh.companion.AppContainer
import com.moh.companion.MainActivity
import com.moh.companion.MohApp
import com.moh.companion.R
import com.moh.companion.data.local.PairingStatus
import com.moh.companion.net.ConnectionState
import com.moh.companion.net.MohEnvelope
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.serialization.json.JsonObject
import java.io.IOException
import java.time.LocalTime

/**
 * Foreground-сервис: держит MohSocket, пока устройство сопряжено, и публикует уведомления.
 * Конвейер: кадр → EventLog (отсев повторов) → AgentActivity и NotifyDrafts → NotifyPolicy → NotifyPoster.
 * Тип `specialUse` (Android 14+) с PROPERTY_SPECIAL_USE_FGS_SUBTYPE: у dataSync на Android 15+ есть лимит времени.
 */
class ConnectionService : Service() {
    private val jobs = mutableListOf<Job>()
    private val mutex = Mutex()
    private val recent = RecentKeys(windowMs = DEDUP_WINDOW_MS)
    private val agent = AgentActivity()
    private lateinit var poster: NotifyPoster

    // поля ниже меняются только под mutex
    private var connection: ConnectionState = ConnectionState.Idle
    private var lastSid: String? = null
    private var shownStatus: String? = null

    @Volatile
    private var foreground = false

    override fun onCreate() {
        super.onCreate()
        poster = NotifyPoster(applicationContext)
    }

    override fun onBind(intent: Intent?): IBinder? = null

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        val container = (application as MohApp).container
        if (intent?.action == ACTION_DISCONNECT) {
            container.socket.stop()
            stopForegroundCompat()
            stopSelf()
            return START_NOT_STICKY
        }
        startForegroundCompat(buildNotification(ConnectionStatus.text(ConnectionState.Connecting, false, null)))
        if (jobs.isEmpty()) observe(container)
        container.socket.start()
        return START_STICKY
    }

    override fun onDestroy() {
        foreground = false
        jobs.forEach { it.cancel() }
        jobs.clear()
        super.onDestroy()
    }

    private fun observe(container: AppContainer) {
        jobs += container.appScope.launch {
            if (container.pairingStore.snapshot().status != PairingStatus.PAIRED) stopServiceSafely()
        }
        jobs += container.appScope.launch {
            container.socket.state.collect { state -> onState(container, state) }
        }
        jobs += container.appScope.launch {
            container.socket.events.collect { env -> onEvent(container, env) }
        }
    }

    private suspend fun onState(container: AppContainer, state: ConnectionState) {
        mutex.withLock {
            try {
                connection = state
                if (state == ConnectionState.Online) container.pairingStore.touchConnected(System.currentTimeMillis())
                if (state !is ConnectionState.Online && state !is ConnectionState.Connecting) agent.reset()
                // токен уже стёрт (MohSocket → onRevoked); экран «отозвано» покажет MohRoot
                if (state == ConnectionState.Revoked) stopServiceSafely() else refreshStatus(container)
            } catch (e: IOException) {
                // хранилище временно недоступно: статус обновится со следующим событием
            }
        }
    }

    private suspend fun onEvent(container: AppContainer, envelope: MohEnvelope) {
        val draft = mutex.withLock {
            try {
                // повтор уже принятого кадра: ни лента, ни уведомление
                if (!container.eventLog.append(envelope)) return
                val payload = envelope.payload as? JsonObject
                if (envelope.name == NotifyMapper.EVENT) {
                    payload?.string("sid")?.takeIf { it.isNotBlank() }?.let { lastSid = it }
                }
                if (agent.onEvent(envelope)) refreshStatus(container)
                NotifyDrafts.from(envelope, lastSid)
            } catch (e: IOException) {
                null
            }
        } ?: return
        if (draft.immediate) {
            deliver(container, draft)
        } else {
            // done с ошибкой: ждём moh://notify с той же ошибкой; если его нет, публикуем сами
            container.appScope.launch {
                delay(FALLBACK_DELAY_MS)
                deliver(container, draft)
            }
        }
    }

    /** Фильтры (мастер, категория, открытое приложение, тихие часы), затем дедупликация и публикация. */
    private suspend fun deliver(container: AppContainer, draft: NotifyDraft) {
        val prefs = try {
            container.notifyPrefs.flow.first()
        } catch (e: IOException) {
            return
        }
        val now = LocalTime.now()
        if (!NotifyPolicy.shouldPost(draft.category, prefs, now.hour * 60 + now.minute, container.isAppVisible())) return
        if (!recent.firstSeen(draft.dedupKey)) return
        poster.post(draft)
    }

    /** Вызывать под mutex. Обновляет текст служебного уведомления, только если он изменился. */
    private suspend fun refreshStatus(container: AppContainer) {
        val pcName = container.pairingStore.snapshot().pcName
        val text = ConnectionStatus.text(connection, agent.busy, pcName)
        if (text == shownStatus) return
        shownStatus = text
        updateNotification(text)
    }

    private fun startForegroundCompat(notification: Notification) {
        foreground = true
        if (Build.VERSION.SDK_INT >= 34) {
            startForeground(NOTIFICATION_ID, notification, ServiceInfo.FOREGROUND_SERVICE_TYPE_SPECIAL_USE)
        } else {
            startForeground(NOTIFICATION_ID, notification)
        }
    }

    private fun stopForegroundCompat() {
        foreground = false
        stopForeground(STOP_FOREGROUND_REMOVE)
    }

    private fun stopServiceSafely() {
        stopForegroundCompat()
        stopSelf()
    }

    private fun updateNotification(text: String) {
        // после остановки foreground уведомление не должно появиться снова
        if (!foreground) return
        try {
            NotificationManagerCompat.from(this).notify(NOTIFICATION_ID, buildNotification(text))
        } catch (e: SecurityException) {
            // без разрешения уведомление скрыто, но сервис продолжает работать
        }
    }

    private fun buildNotification(text: String): Notification {
        val open = PendingIntent.getActivity(
            this,
            REQUEST_OPEN,
            Intent(this, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_SINGLE_TOP),
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
        )
        val disconnect = PendingIntent.getService(
            this,
            REQUEST_DISCONNECT,
            Intent(this, ConnectionService::class.java).setAction(ACTION_DISCONNECT),
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
        )
        return NotificationCompat.Builder(this, NotifyChannel.SERVICE.id)
            .setSmallIcon(android.R.drawable.stat_notify_sync)
            .setContentTitle(getString(R.string.app_name))
            .setContentText(text)
            .setContentIntent(open)
            .setOngoing(true)
            .setOnlyAlertOnce(true)
            .setSilent(true)
            .setPriority(NotificationCompat.PRIORITY_MIN)
            .addAction(0, DISCONNECT_LABEL, disconnect)
            .build()
    }

    companion object {
        const val ACTION_DISCONNECT = "com.moh.companion.action.DISCONNECT"
        private const val NOTIFICATION_ID = 1
        private const val REQUEST_OPEN = 1
        private const val REQUEST_DISCONNECT = 2
        private const val DEDUP_WINDOW_MS = 10_000L
        /** Ожидание moh://notify после done с ошибкой. */
        private const val FALLBACK_DELAY_MS = 2_000L
        private const val DISCONNECT_LABEL = "Отключить"

        /** Запуск из фона на Android 12+ может быть запрещён: тогда сервис поднимется при открытии приложения. */
        fun start(context: Context) {
            try {
                ContextCompat.startForegroundService(context, Intent(context, ConnectionService::class.java))
            } catch (e: IllegalStateException) {
                // ForegroundServiceStartNotAllowedException: запуск из фона запрещён системой
            } catch (e: SecurityException) {
                // нет права на запуск сервиса в этом контексте
            }
        }

        fun stop(context: Context) {
            try {
                context.startService(Intent(context, ConnectionService::class.java).setAction(ACTION_DISCONNECT))
            } catch (e: IllegalStateException) {
                // сервис не запущен и запуск из фона запрещён: останавливать нечего
            }
        }
    }
}
