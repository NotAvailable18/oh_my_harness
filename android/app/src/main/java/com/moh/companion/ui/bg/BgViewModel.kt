package com.moh.companion.ui.bg

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import com.moh.companion.AppContainer
import com.moh.companion.net.dto.BgJob
import com.moh.companion.ui.tasks.humanError
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch

/** Состояние раздела «Фоновые задачи». */
data class BgUiState(
    val loading: Boolean = true,
    val error: String? = null,
    val jobs: List<BgJob> = emptyList(),
    /** Открытый для просмотра лог (id задачи или null). */
    val openId: String? = null,
    val log: String? = null,
    val logLoading: Boolean = false,
    val busyIds: Set<String> = emptySet(),
    val message: String? = null,
)

/**
 * Фоновые задачи: опрос списка раз в 4 секунды; открытый лог обновляется тем же
 * тиком. Ошибки сети не выбивают состояние — следующий тик попробует снова.
 */
class BgViewModel(private val container: AppContainer) : ViewModel() {
    private val _state = MutableStateFlow(BgUiState())
    val state: StateFlow<BgUiState> = _state.asStateFlow()

    init {
        viewModelScope.launch {
            while (true) {
                load()
                delay(POLL_MS)
            }
        }
    }

    private suspend fun load() {
        try {
            val jobs = container.guarded { container.bg.list() }
            _state.update { it.copy(loading = false, error = null, jobs = jobs) }
            val openId = _state.value.openId
            if (openId != null && jobs.any { it.id == openId }) loadLog(openId, silent = true)
        } catch (e: CancellationException) {
            throw e
        } catch (e: Exception) {
            _state.update { it.copy(loading = false, error = e.humanError()) }
        }
    }

    /** Ручное обновление (кнопка в шапке). */
    fun refresh() {
        viewModelScope.launch { load() }
    }

    /** Тап по карточке: открыть/закрыть лог. */
    fun toggleOpen(id: String) {
        if (_state.value.openId == id) {
            _state.update { it.copy(openId = null, log = null) }
            return
        }
        _state.update { it.copy(openId = id, log = null) }
        viewModelScope.launch { loadLog(id, silent = false) }
    }

    fun closeLog() {
        _state.update { it.copy(openId = null, log = null) }
    }

    private suspend fun loadLog(id: String, silent: Boolean) {
        if (!silent) _state.update { it.copy(logLoading = true) }
        try {
            val text = container.guarded { container.bg.output(id) }
            if (_state.value.openId == id) _state.update { it.copy(log = text, logLoading = false, error = null) }
        } catch (e: CancellationException) {
            throw e
        } catch (e: Exception) {
            _state.update { it.copy(logLoading = false, error = e.humanError()) }
        }
    }

    fun stop(id: String) {
        viewModelScope.launch {
            _state.update { it.copy(busyIds = it.busyIds + id) }
            val message: String? = try {
                val stopped = container.guarded { container.bg.stop(id) }
                if (stopped) "Задача остановлена" else "Задача уже не исполняется"
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                e.humanError()
            } finally {
                _state.update { it.copy(busyIds = it.busyIds - id) }
            }
            message?.let { _state.update { s -> s.copy(message = it) } }
            load()
        }
    }

    fun consumeMessage() {
        _state.update { it.copy(message = null) }
    }

    private companion object {
        const val POLL_MS = 4_000L
    }
}