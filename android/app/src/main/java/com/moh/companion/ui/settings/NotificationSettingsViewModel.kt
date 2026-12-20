package com.moh.companion.ui.settings

import android.Manifest
import android.app.Application
import android.content.pm.PackageManager
import android.os.Build
import androidx.core.app.NotificationManagerCompat
import androidx.core.content.ContextCompat
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.viewModelScope
import com.moh.companion.MohApp
import com.moh.companion.data.local.NotifyPrefs
import com.moh.companion.data.local.PairingStatus
import com.moh.companion.notify.ConnectionService
import com.moh.companion.notify.NotifyCategory
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.catch
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch

/** Какой край тихих часов сейчас выбирается во всплывающем окне. */
enum class QuietEdge { FROM, TO }

/**
 * Состояние экрана «Уведомления». [loading] — пока DataStore не отдал настройки.
 * [permissionMissing] — на Android 13+ нет POST_NOTIFICATIONS; [systemBlocked] — уведомления выключены в системе.
 */
data class NotificationSettingsUiState(
    val loading: Boolean = true,
    val prefs: NotifyPrefs = NotifyPrefs(),
    val permissionMissing: Boolean = false,
    val systemBlocked: Boolean = false,
    val quietPicker: QuietEdge? = null,
    val error: String? = null,
)

class NotificationSettingsViewModel(application: Application) : AndroidViewModel(application) {
    private val app: Application = application
    private val container = (application as MohApp).container
    private val _state = MutableStateFlow(NotificationSettingsUiState())
    val state: StateFlow<NotificationSettingsUiState> = _state.asStateFlow()

    init {
        viewModelScope.launch {
            container.notifyPrefs.flow
                .catch { _state.update { it.copy(loading = false, error = "Не удалось прочитать настройки уведомлений.") } }
                .collect { prefs -> _state.update { it.copy(loading = false, prefs = prefs) } }
        }
        refreshSystem()
    }

    /** Разрешение и системный переключатель. Вызывается при возврате на экран и после запроса разрешения. */
    fun refreshSystem() {
        val permissionGranted = Build.VERSION.SDK_INT < Build.VERSION_CODES.TIRAMISU ||
            ContextCompat.checkSelfPermission(app, Manifest.permission.POST_NOTIFICATIONS) == PackageManager.PERMISSION_GRANTED
        val systemEnabled = NotificationManagerCompat.from(app).areNotificationsEnabled()
        _state.update { it.copy(permissionMissing = !permissionGranted, systemBlocked = !systemEnabled) }
    }

    /** Включение запускает сервис соединения, если устройство сопряжено. Выключение не рвёт соединение с чатом. */
    fun setMaster(enabled: Boolean) = write {
        container.notifyPrefs.setMaster(enabled)
        if (enabled && container.pairingStore.snapshot().status == PairingStatus.PAIRED) {
            ConnectionService.start(app)
        }
    }

    fun setCategory(category: NotifyCategory, enabled: Boolean) = write {
        container.notifyPrefs.setCategory(category, enabled)
    }

    fun setQuietEnabled(enabled: Boolean) {
        val prefs = _state.value.prefs
        write { container.notifyPrefs.setQuiet(enabled, prefs.quietFromMinutes, prefs.quietToMinutes) }
    }

    fun openQuietPicker(edge: QuietEdge) {
        _state.update { it.copy(quietPicker = edge) }
    }

    fun closeQuietPicker() {
        _state.update { it.copy(quietPicker = null) }
    }

    /** Сохраняет выбранное время для [edge] (минуты от полуночи) и закрывает окно выбора. */
    fun setQuietTime(edge: QuietEdge, minutes: Int) {
        val prefs = _state.value.prefs
        val from = if (edge == QuietEdge.FROM) minutes else prefs.quietFromMinutes
        val to = if (edge == QuietEdge.TO) minutes else prefs.quietToMinutes
        closeQuietPicker()
        write { container.notifyPrefs.setQuiet(prefs.quietEnabled, from, to) }
    }

    fun setSuppressWhenOpen(enabled: Boolean) = write {
        container.notifyPrefs.setSuppressWhenOpen(enabled)
    }

    fun dismissError() {
        _state.update { it.copy(error = null) }
    }

    private fun write(block: suspend () -> Unit) {
        viewModelScope.launch {
            try {
                block()
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                _state.update { it.copy(error = "Не удалось сохранить настройку. Попробуйте ещё раз.") }
            }
        }
    }
}
