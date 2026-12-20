package com.moh.companion.ui.subagents

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import com.moh.companion.AppContainer
import com.moh.companion.net.dto.Subagent
import com.moh.companion.net.dto.SubagentChat
import com.moh.companion.net.dto.Workspace
import com.moh.companion.ui.tasks.humanError
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch

/** Состояние раздела «Суб-агенты»: проект, карточки, открытый чат делегата. */
data class SubAgentsUiState(
    val loading: Boolean = true,
    val error: String? = null,
    val workspaces: List<Workspace> = emptyList(),
    val workspaceId: String? = null,
    val agents: List<Subagent> = emptyList(),
    val openId: String? = null,
    val chat: SubagentChat? = null,
    val chatLoading: Boolean = false,
    val busyIds: Set<String> = emptySet(),
    val message: String? = null,
)

/**
 * Суб-агенты проекта: выбор проекта, карточки со статусами, чат делегата.
 * Опрос — раз в 4 секунды; открытый чат обновляется тем же тиком.
 */
class SubAgentsViewModel(private val container: AppContainer) : ViewModel() {
    private val _state = MutableStateFlow(SubAgentsUiState())
    val state: StateFlow<SubAgentsUiState> = _state.asStateFlow()

    init {
        viewModelScope.launch {
            loadWorkspaces()
            while (true) {
                loadAgents()
                delay(POLL_MS)
            }
        }
    }

    private suspend fun loadWorkspaces() {
        try {
            val list = container.guarded { container.workspaces.list() }
            _state.update { s ->
                s.copy(
                    workspaces = list,
                    workspaceId = s.workspaceId ?: list.firstOrNull()?.id,
                )
            }
        } catch (e: CancellationException) {
            throw e
        } catch (e: Exception) {
            _state.update { it.copy(loading = false, error = e.humanError()) }
        }
    }

    private suspend fun loadAgents() {
        val wsId = _state.value.workspaceId ?: return
        try {
            val agents = container.guarded { container.subagents.list(wsId) }
            _state.update { it.copy(loading = false, error = null, agents = agents) }
            val openId = _state.value.openId
            if (openId != null && agents.any { it.id == openId }) loadChat(wsId, openId, silent = true)
        } catch (e: CancellationException) {
            throw e
        } catch (e: Exception) {
            _state.update { it.copy(loading = false, error = e.humanError()) }
        }
    }

    /** Ручное обновление (кнопка в шапке). */
    fun refresh() {
        viewModelScope.launch { loadAgents() }
    }

    fun selectWorkspace(id: String) {
        if (_state.value.workspaceId == id) return
        _state.update { it.copy(workspaceId = id, agents = emptyList(), loading = true, openId = null, chat = null) }
        viewModelScope.launch { loadAgents() }
    }

    /** Тап по карточке: открыть/закрыть чат делегата. */
    fun toggleChat(id: String) {
        val wsId = _state.value.workspaceId ?: return
        if (_state.value.openId == id) {
            _state.update { it.copy(openId = null, chat = null) }
            return
        }
        _state.update { it.copy(openId = id, chat = null) }
        viewModelScope.launch { loadChat(wsId, id, silent = false) }
    }

    private suspend fun loadChat(wsId: String, id: String, silent: Boolean) {
        if (!silent) _state.update { it.copy(chatLoading = true) }
        try {
            val chat = container.guarded { container.subagents.chat(wsId, id) }
            if (_state.value.openId == id) _state.update { it.copy(chat = chat, chatLoading = false, error = null) }
        } catch (e: CancellationException) {
            throw e
        } catch (e: Exception) {
            _state.update { it.copy(chatLoading = false, error = e.humanError()) }
        }
    }

    fun stop(id: String) {
        val wsId = _state.value.workspaceId ?: return
        viewModelScope.launch {
            _state.update { it.copy(busyIds = it.busyIds + id) }
            val message: String? = try {
                val stopped = container.guarded { container.subagents.stop(wsId, id) }
                if (stopped) "Суб-агент остановлен" else "Суб-агент уже не исполняется"
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                e.humanError()
            } finally {
                _state.update { it.copy(busyIds = it.busyIds - id) }
            }
            message?.let { _state.update { s -> s.copy(message = it) } }
            loadAgents()
        }
    }

    fun consumeMessage() {
        _state.update { it.copy(message = null) }
    }

    private companion object {
        const val POLL_MS = 4_000L
    }
}