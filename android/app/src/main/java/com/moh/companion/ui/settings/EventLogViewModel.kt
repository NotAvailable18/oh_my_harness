package com.moh.companion.ui.settings

import android.app.Application
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.viewModelScope
import com.moh.companion.MohApp
import com.moh.companion.notify.EventFeed
import com.moh.companion.notify.EventRow
import kotlinx.coroutines.FlowPreview
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.sample
import kotlinx.coroutines.launch
import java.time.ZoneId

/** Состояние ленты: строки от новых к старым. Пустой список — пустое состояние экрана. */
data class EventLogUiState(val rows: List<EventRow> = emptyList())

@OptIn(FlowPreview::class)
class EventLogViewModel(application: Application) : AndroidViewModel(application) {
    private val container = (application as MohApp).container
    private val zone: ZoneId = ZoneId.systemDefault()
    private val _state = MutableStateFlow(EventLogUiState(EventFeed.rows(container.eventLog.entries.value, zone)))
    val state: StateFlow<EventLogUiState> = _state.asStateFlow()

    init {
        // поток дельт частый: обновляем ленту не чаще раза в полсекунды
        viewModelScope.launch {
            container.eventLog.entries.sample(REFRESH_MS).collect { entries ->
                _state.value = EventLogUiState(EventFeed.rows(entries, zone))
            }
        }
    }

    fun clear() {
        container.eventLog.clear()
        _state.value = EventLogUiState()
    }

    private companion object {
        const val REFRESH_MS = 500L
    }
}

