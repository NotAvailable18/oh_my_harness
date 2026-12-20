package com.moh.companion.ui.projects

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import com.moh.companion.AppContainer
import com.moh.companion.net.dto.ArchivedWorkspace
import com.moh.companion.net.dto.Workspace
import com.moh.companion.ui.tasks.humanError
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch

enum class ProjectTab(val label: String) {
    ACTIVE("Активные"),
    ARCHIVE("Архив"),
}

data class ProjectsUiState(
    val loading: Boolean = true,
    val error: String? = null,
    val workspaces: List<Workspace> = emptyList(),
    val archives: List<ArchivedWorkspace> = emptyList(),
    val tab: ProjectTab = ProjectTab.ACTIVE,
    val busyIds: Set<String> = emptySet(),
    val adding: Boolean = false,
    val addSaving: Boolean = false,
    val addError: String? = null,
    val confirmRemove: Workspace? = null,
    val message: String? = null,
)

/** Проекты: список, добавление по пути, архив, восстановление, удаление из списка. */
class ProjectsViewModel(private val container: AppContainer) : ViewModel() {
    private val _state = MutableStateFlow(ProjectsUiState())
    val state: StateFlow<ProjectsUiState> = _state.asStateFlow()

    init {
        refresh()
    }

    fun refresh() {
        viewModelScope.launch {
            try {
                val active = container.guarded { container.workspaces.list() }
                val archives = container.guarded { container.workspaces.archives() }
                _state.update {
                    it.copy(
                        loading = false,
                        error = null,
                        workspaces = active,
                        archives = sortArchives(archives),
                    )
                }
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                _state.update { it.copy(loading = false, error = e.humanError()) }
            }
        }
    }

    fun selectTab(tab: ProjectTab) {
        _state.update { it.copy(tab = tab) }
    }

    fun consumeMessage() {
        _state.update { it.copy(message = null) }
    }

    fun openAdd() {
        _state.update { it.copy(adding = true, addError = null) }
    }

    fun closeAdd() {
        _state.update { it.copy(adding = false, addError = null, addSaving = false) }
    }

    fun add(path: String, name: String) {
        val pathError = validateProjectPath(path)
        if (pathError != null) {
            _state.update { it.copy(addError = pathError) }
            return
        }
        _state.update { it.copy(addSaving = true, addError = null) }
        viewModelScope.launch {
            try {
                container.guarded {
                    container.workspaces.add(path = path.trim(), name = cleanProjectName(name))
                }
                _state.update { it.copy(adding = false, addSaving = false, message = "Проект добавлен") }
                refresh()
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                _state.update { it.copy(addSaving = false, addError = e.humanError()) }
            }
        }
    }

    fun archive(ws: Workspace) = runAction(ws.id) {
        container.workspaces.archive(ws.id)
        "Проект перенесён в архив"
    }

    fun restore(archive: ArchivedWorkspace) = runAction(archive.id) {
        container.workspaces.restore(archive.id)
        "Проект возвращён из архива"
    }

    fun askRemove(ws: Workspace) {
        _state.update { it.copy(confirmRemove = ws) }
    }

    fun cancelRemove() {
        _state.update { it.copy(confirmRemove = null) }
    }

    fun confirmRemove() {
        val ws = _state.value.confirmRemove ?: return
        _state.update { it.copy(confirmRemove = null) }
        runAction(ws.id) {
            container.workspaces.remove(ws.id)
            "Проект удалён из списка"
        }
    }

    /** Действие с сервером под guarded. Занятость по id, итог — сообщение, затем перечитываем списки. */
    private fun runAction(busyId: String, block: suspend () -> String) {
        viewModelScope.launch {
            _state.update { it.copy(busyIds = it.busyIds + busyId) }
            val text: String = try {
                container.guarded { block() }
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                e.humanError()
            } finally {
                _state.update { it.copy(busyIds = it.busyIds - busyId) }
            }
            _state.update { it.copy(message = text) }
            refresh()
        }
    }
}
