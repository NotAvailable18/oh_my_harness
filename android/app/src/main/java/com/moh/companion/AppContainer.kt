package com.moh.companion

import android.app.Application
import com.moh.companion.data.AssistantRepository
import com.moh.companion.data.BgRepository
import com.moh.companion.data.ChatRepository
import com.moh.companion.data.NoteRepository
import com.moh.companion.data.PairingRepository
import com.moh.companion.data.ProfileRepository
import com.moh.companion.data.SessionRepository
import com.moh.companion.data.SettingsRepository
import com.moh.companion.data.SubagentRepository
import com.moh.companion.data.TaskRepository
import com.moh.companion.data.VoiceRepository
import com.moh.companion.data.WorkspaceRepository
import com.moh.companion.data.local.EventLog
import com.moh.companion.data.local.NotifyPrefsStore
import com.moh.companion.data.local.PairingSnapshot
import com.moh.companion.data.local.PairingStatus
import com.moh.companion.data.local.PairingStore
import com.moh.companion.data.local.ThemePrefs
import com.moh.companion.data.local.TokenVault
import com.moh.companion.net.Discovery
import com.moh.companion.net.MohEndpoint
import com.moh.companion.net.MohException
import com.moh.companion.net.MohHttp
import com.moh.companion.net.MohSocket
import com.moh.companion.notify.ConnectionService
import com.moh.companion.pairing.PairingController
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import java.util.concurrent.atomic.AtomicInteger

/** Ручной контейнер зависимостей (без Hilt). Синглтоны живут в процессе и создаются в MohApp. */
class AppContainer(private val app: Application) {
    /** Область жизни процесса для сокета, сбора событий и уведомлений. */
    val appScope: CoroutineScope = CoroutineScope(SupervisorJob() + Dispatchers.Default)

    val pairingStore = PairingStore(app)
    val tokenVault = TokenVault(app)
    val notifyPrefs = NotifyPrefsStore(app)
    val themePrefs = ThemePrefs(app)
    val eventLog = EventLog()

    private val endpointProvider: suspend () -> MohEndpoint? = { pairingStore.snapshot().endpoint() }
    private val tokenProvider: suspend () -> String? = { tokenVault.load() }

    val http = MohHttp(endpointProvider, tokenProvider)

    val discovery = Discovery(app)

    val socket = MohSocket(
        endpointProvider = endpointProvider,
        tokenProvider = tokenProvider,
        scope = appScope,
        onRevoked = {
            tokenVault.clear()
            pairingStore.markRevoked()
        },
        relocate = { failed -> relocatePc(failed) },
    )

    val pairing = PairingRepository(http)
    val workspaces = WorkspaceRepository(http)
    val sessions = SessionRepository(http)
    val chat = ChatRepository(http)
    val tasks = TaskRepository(http)
    val notes = NoteRepository(http)
    val assistant = AssistantRepository(http)
    val voice = VoiceRepository(http)
    val settings = SettingsRepository(http)
    val profiles = ProfileRepository(http)
    val bg = BgRepository(http)
    val subagents = SubagentRepository(http)

    val pairingController = PairingController(app, pairingStore, tokenVault, pairing)

    private val visibleActivities = AtomicInteger(0)

    /** Вызывается из MohApp при старте и остановке Activity. */
    fun onActivityVisibilityChanged(delta: Int) {
        visibleActivities.addAndGet(delta)
    }

    fun isAppVisible(): Boolean = visibleActivities.get() > 0

    /** Отзыв на сервере (401): стереть токен, отметить устройство отозванным, остановить сервис. */
    suspend fun markRevoked() {
        tokenVault.clear()
        pairingStore.markRevoked()
        socket.stop()
        ConnectionService.stop(app)
    }

    /** Локально забыть сопряжение после «Отключить и забыть». Вызов /api/pair/forget делает вызывающий код. */
    suspend fun forgetLocal() {
        socket.stop()
        tokenVault.clear()
        pairingStore.clearPairing()
        ConnectionService.stop(app)
    }

    /** Выполняет вызов и отмечает отзыв, если сервер ответил 401. */
    suspend fun <T> guarded(block: suspend () -> T): T = try {
        block()
    } catch (e: MohException.Unauthorized) {
        markRevoked()
        throw e
    }

    suspend fun pairingSnapshot(): PairingSnapshot = pairingStore.snapshot()

    /**
     * Сохранённый адрес ПК перестал отвечать: ищем ПК по mDNS с тем же закреплённым отпечатком.
     * Новый адрес сохраняется, только если сопряжение не изменилось; отпечаток остаётся прежним.
     */
    private suspend fun relocatePc(failed: MohEndpoint): MohEndpoint? {
        if (pairingStore.snapshot().status != PairingStatus.PAIRED) return null
        if (!discovery.hasNetwork()) return null
        val found = discovery.discover(failed.fingerprint) ?: return null
        if (found.host == failed.host && found.port == failed.port) return null
        if (!pairingStore.updateAddress(failed.fingerprint, found.host, found.port)) return null
        return MohEndpoint(found.host, found.port, failed.fingerprint)
    }
}
