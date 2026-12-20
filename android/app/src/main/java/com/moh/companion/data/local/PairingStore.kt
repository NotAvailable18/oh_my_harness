package com.moh.companion.data.local

import android.content.Context
import androidx.datastore.core.DataStore
import androidx.datastore.preferences.core.Preferences
import androidx.datastore.preferences.core.booleanPreferencesKey
import androidx.datastore.preferences.core.edit
import androidx.datastore.preferences.core.intPreferencesKey
import androidx.datastore.preferences.core.longPreferencesKey
import androidx.datastore.preferences.core.stringPreferencesKey
import androidx.datastore.preferences.preferencesDataStore
import com.moh.companion.net.MohEndpoint
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.map
import java.util.UUID

private val Context.pairingDataStore: DataStore<Preferences> by preferencesDataStore(name = "pairing")

enum class PairingStatus { UNPAIRED, PAIRED, REVOKED }

/** Состояние сопряжения. Токен здесь не хранится (см. TokenVault). */
data class PairingSnapshot(
    val host: String? = null,
    val port: Int? = null,
    val fingerprint: String? = null,
    val pcName: String? = null,
    val lastConnectedAt: Long? = null,
    val revoked: Boolean = false,
    val deviceId: String? = null,
) {
    fun endpoint(): MohEndpoint? {
        val h = host ?: return null
        val p = port ?: return null
        val f = fingerprint ?: return null
        return try {
            MohEndpoint(h, p, f)
        } catch (e: IllegalArgumentException) {
            null
        }
    }

    val status: PairingStatus
        get() = when {
            endpoint() == null -> PairingStatus.UNPAIRED
            revoked -> PairingStatus.REVOKED
            else -> PairingStatus.PAIRED
        }
}

/** DataStore сопряжения: адрес, отпечаток, имя ПК, время подключения, флаг отзыва, deviceId (создаётся один раз). */
class PairingStore(context: Context) {
    private val store = context.applicationContext.pairingDataStore

    val snapshotFlow: Flow<PairingSnapshot> = store.data.map { it.toSnapshot() }

    suspend fun snapshot(): PairingSnapshot = store.data.first().toSnapshot()

    /** UUID устройства: создаётся один раз и сохраняется. */
    suspend fun ensureDeviceId(): String {
        snapshot().deviceId?.let { return it }
        store.edit { p ->
            if (p[KEY_DEVICE_ID] == null) p[KEY_DEVICE_ID] = UUID.randomUUID().toString()
        }
        return snapshot().deviceId ?: error("deviceId was not stored")
    }

    suspend fun savePairing(endpoint: MohEndpoint, pcName: String, connectedAt: Long) {
        store.edit { p ->
            p[KEY_HOST] = endpoint.host
            p[KEY_PORT] = endpoint.port
            p[KEY_FINGERPRINT] = endpoint.fingerprint
            p[KEY_PC_NAME] = pcName
            p[KEY_LAST_CONNECTED] = connectedAt
            p[KEY_REVOKED] = false
        }
    }

    suspend fun markRevoked() {
        store.edit { it[KEY_REVOKED] = true }
    }

    suspend fun touchConnected(at: Long) {
        store.edit { it[KEY_LAST_CONNECTED] = at }
    }

    /**
     * Новый адрес ПК, найденный по mDNS. Пишется, только если сохранён тот же отпечаток и сопряжение не отозвано:
     * проверка и запись в одной транзакции DataStore. Возвращает false, если сопряжение изменилось за время поиска.
     */
    suspend fun updateAddress(expectedFingerprint: String, host: String, port: Int): Boolean {
        var updated = false
        store.edit { p ->
            val paired = p[KEY_HOST] != null && p[KEY_PORT] != null && p[KEY_REVOKED] != true
            if (paired && p[KEY_FINGERPRINT].equals(expectedFingerprint, ignoreCase = true)) {
                p[KEY_HOST] = host
                p[KEY_PORT] = port
                updated = true
            }
        }
        return updated
    }

    /** «Отключить и забыть»: адрес и отзыв стираются, deviceId остаётся. */
    suspend fun clearPairing() {
        store.edit { p ->
            p.remove(KEY_HOST)
            p.remove(KEY_PORT)
            p.remove(KEY_FINGERPRINT)
            p.remove(KEY_PC_NAME)
            p.remove(KEY_LAST_CONNECTED)
            p.remove(KEY_REVOKED)
        }
    }

    private fun Preferences.toSnapshot() = PairingSnapshot(
        host = this[KEY_HOST],
        port = this[KEY_PORT],
        fingerprint = this[KEY_FINGERPRINT],
        pcName = this[KEY_PC_NAME],
        lastConnectedAt = this[KEY_LAST_CONNECTED],
        revoked = this[KEY_REVOKED] ?: false,
        deviceId = this[KEY_DEVICE_ID],
    )

    companion object {
        private val KEY_HOST = stringPreferencesKey("host")
        private val KEY_PORT = intPreferencesKey("port")
        private val KEY_FINGERPRINT = stringPreferencesKey("fingerprint")
        private val KEY_PC_NAME = stringPreferencesKey("pc_name")
        private val KEY_LAST_CONNECTED = longPreferencesKey("last_connected_at")
        private val KEY_REVOKED = booleanPreferencesKey("revoked")
        private val KEY_DEVICE_ID = stringPreferencesKey("device_id")
    }
}
