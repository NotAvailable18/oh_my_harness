package com.moh.companion.ui.tasks

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import com.moh.companion.AppContainer
import com.moh.companion.net.MohEnvelope
import com.moh.companion.net.dto.Task
import com.moh.companion.net.dto.TaskType
import com.moh.companion.net.dto.Workspace
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch

/** Панель поверх списка: карточка задачи, либо редактор (taskId == null — создание). */
sealed interface TaskPanel {
    data class Detail(val taskId: Long) : TaskPanel
    data class Edit(val taskId: Long?) : TaskPanel
}

/** Состояние раздела «Задачи». Фильтр по проекту и секции считаются здесь, без лишних запросов. */
data class TasksUiState(
    val loading: Boolean = true,
    val refreshing: Boolean = false,
    val error: String? = null,
    val tasks: List<Task> = emptyList(),
    val types: List<TaskType> = emptyList(),
    val workspaces: List<Workspace> = emptyList(),
    val tab: TaskTab = TaskTab.TODO,
    val projectPath: String? = null,
    val busyIds: Set<Long> = emptySet(),
    val panel: TaskPanel? = null,
    val saving: Boolean = false,
    val editorError: String? = null,
    val message: String? = null,
) {
    val sections: TaskSections get() = buildSections(tasks, projectPath)

    fun taskById(id: Long): Task? = tasks.firstOrNull { it.id == id }
}

/** События, после которых список задач перечитывается. */
private val LIVE_EVENTS = setOf(
    "task_updated",
    "queue_updated",
    "task_started",
    "task_error",
    "plan_updated",
    MohEnvelope.LAGGED,
)

private const val RELOAD_DEBOUNCE_MS = 300L

class TasksViewModel(private val container: AppContainer) : ViewModel() {
    private val _state = MutableStateFlow(TasksUiState())
    val state: StateFlow<TasksUiState> = _state.asStateFlow()

    private var reloadJob: Job? = null

    init {
        viewModelScope.launch {
            container.socket.events.collect { env ->
                if (env.name in LIVE_EVENTS) scheduleReload()
            }
        }
        refresh()
    }

    /** Полное обновление: задачи, проекты и типы. Вызывается пользователем и после действий. */
    fun refresh() {
        reloadJob?.cancel()
        reloadJob = viewModelScope.launch {
            _state.update { it.copy(refreshing = true) }
            loadTasks()
            loadWorkspaces()
            loadTypes()
        }
    }

    /** Отложенная перезагрузка по событиям: серия событий даёт один запрос. */
    private fun scheduleReload() {
        reloadJob?.cancel()
        reloadJob = viewModelScope.launch {
            delay(RELOAD_DEBOUNCE_MS)
            loadTasks()
        }
    }

    private suspend fun loadTasks() {
        try {
            val list = container.guarded { container.tasks.list() }
            _state.update { it.copy(loading = false, refreshing = false, error = null, tasks = list) }
        } catch (e: CancellationException) {
            throw e
        } catch (e: Exception) {
            _state.update { it.copy(loading = false, refreshing = false, error = e.humanError()) }
        }
    }

    private suspend fun loadWorkspaces() {
        try {
            val list = container.guarded { container.workspaces.list() }
            _state.update { it.copy(workspaces = list) }
        } catch (e: CancellationException) {
            throw e
        } catch (e: Exception) {
            postMessage(e.humanError())
        }
    }

    private suspend fun loadTypes() {
        try {
            reloadTypes()
        } catch (e: CancellationException) {
            throw e
        } catch (e: Exception) {
            postMessage(e.humanError())
        }
    }

    private suspend fun reloadTypes() {
        val list = container.guarded { container.tasks.taskTypes() }
        _state.update { it.copy(types = list) }
    }

    fun selectTab(tab: TaskTab) {
        _state.update { it.copy(tab = tab) }
    }

    fun selectProject(path: String?) {
        _state.update { it.copy(projectPath = path) }
    }

    fun consumeMessage() {
        _state.update { it.copy(message = null) }
    }

    private fun postMessage(text: String) {
        _state.update { it.copy(message = text) }
    }

    /** Открывает карточку задачи (в том числе из уведомления). Незагруженную задачу запрашиваем по id. */
    fun openTask(id: Long) {
        _state.update { it.copy(panel = TaskPanel.Detail(id), editorError = null) }
        if (_state.value.taskById(id) != null) return
        viewModelScope.launch {
            try {
                val task = container.guarded { container.tasks.get(id) }
                if (task == null) {
                    closeDetailWithMessage(id, "Задача не найдена")
                } else {
                    _state.update { s -> s.copy(tasks = s.tasks.filter { it.id != id } + task) }
                }
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                closeDetailWithMessage(id, e.humanError())
            }
        }
    }

    private fun closeDetailWithMessage(id: Long, text: String) {
        _state.update { s ->
            s.copy(
                panel = if (s.panel == TaskPanel.Detail(id)) null else s.panel,
                message = text,
            )
        }
    }

    fun startCreate() {
        _state.update { it.copy(panel = TaskPanel.Edit(null), editorError = null) }
    }

    fun startEdit(task: Task) {
        _state.update { it.copy(panel = TaskPanel.Edit(task.id), editorError = null) }
    }

    fun closePanel() {
        _state.update { it.copy(panel = null, editorError = null) }
    }

    /** Создание (editingId == null) или сохранение правок. Редактор закрывается при успехе. */
    fun saveDraft(draft: TaskDraft, editingId: Long?) {
        if (!draft.canSave) {
            _state.update { it.copy(editorError = "Укажите название задачи") }
            return
        }
        _state.update { it.copy(saving = true, editorError = null) }
        viewModelScope.launch {
            try {
                val saved: Task? = container.guarded {
                    if (editingId == null) {
                        container.tasks.add(draft.toNew())
                    } else {
                        container.tasks.update(editingId, draft.toPatch())
                    }
                }
                _state.update { s ->
                    val tasks = if (saved == null) s.tasks else s.tasks.filter { it.id != saved.id } + saved
                    s.copy(
                        saving = false,
                        panel = null,
                        editorError = null,
                        tasks = tasks,
                        message = if (editingId == null) "Задача создана" else "Изменения сохранены",
                    )
                }
                refresh()
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                _state.update { it.copy(saving = false, editorError = e.humanError()) }
            }
        }
    }

    fun start(task: Task) = runAction(task.id) { startMessage(container.tasks.start(task.id)) }

    fun stop(task: Task) = runAction(task.id) {
        container.tasks.stop(task.id)
        "Задача остановлена"
    }

    fun complete(task: Task) = runAction(task.id) { completeMessage(container.tasks.complete(task.id)) }

    fun togglePin(task: Task) = runAction(task.id) {
        container.tasks.pin(task.id, !task.pinned)
        if (task.pinned) "Задача откреплена" else "Задача закреплена"
    }

    fun removeFromQueue(task: Task) = runAction(task.id) {
        container.tasks.removeFromQueue(task.id)
        "Убрано из очереди"
    }

    fun startNext() = runAction(null) { startNextMessage(container.tasks.startNext()) }

    fun delete(task: Task) = runAction(task.id) {
        container.tasks.delete(task.id)
        _state.update { s ->
            val panelOpen = s.panel == TaskPanel.Detail(task.id) || s.panel == TaskPanel.Edit(task.id)
            s.copy(
                panel = if (panelOpen) null else s.panel,
                tasks = s.tasks.filter { it.id != task.id },
            )
        }
        "Задача удалена"
    }

    /** Сдвиг задачи в видимой очереди на [delta] позиций (кнопки вверх и вниз). */
    fun moveVisible(task: Task, delta: Int) {
        val visible = _state.value.sections.queue
        val index = visible.indexOfFirst { it.id == task.id }
        val target = visible.getOrNull(index + delta) ?: return
        moveInQueue(task.id, target.id)
    }

    /** Перенос задачи [taskId] на место задачи [targetId] в общей очереди (позиции на ПК глобальные). */
    fun moveInQueue(taskId: Long, targetId: Long) {
        if (taskId == targetId) return
        val global = globalQueue(_state.value.tasks)
        val from = global.indexOfFirst { it.id == taskId }
        val to = global.indexOfFirst { it.id == targetId }
        if (from < 0 || to < 0) return
        val reordered = moveItem(global, from, to)
        val positions = reordered.mapIndexed { i, t -> t.id to (i + 1).toLong() }.toMap()
        // оптимистично показываем новый порядок, затем сохраняем на ПК
        _state.update { s ->
            s.copy(tasks = s.tasks.map { t -> positions[t.id]?.let { t.copy(queuePosition = it) } ?: t })
        }
        viewModelScope.launch {
            try {
                container.guarded { container.tasks.reorderQueue(reordered.map { it.id }) }
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                postMessage(e.humanError())
            }
            refresh()
        }
    }

    fun addType(name: String) {
        val clean = name.trim()
        if (clean.isEmpty()) return
        runAction(null) {
            container.tasks.upsertTaskType(clean)
            reloadTypes()
            "Тип «$clean» сохранён"
        }
    }

    fun deleteType(type: TaskType) = runAction(null) {
        container.tasks.deleteTaskType(type.id)
        reloadTypes()
        "Тип «${type.name}» удалён"
    }

    /**
     * Действие с сервером: помечает задачу занятой, вызывает API под guarded (401 → отзыв),
     * показывает итоговое сообщение и перечитывает список.
     */
    private fun runAction(busyId: Long?, block: suspend () -> String?) {
        viewModelScope.launch {
            setBusy(busyId, true)
            val message: String? = try {
                container.guarded { block() }
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                e.humanError()
            } finally {
                setBusy(busyId, false)
            }
            message?.let { postMessage(it) }
            refresh()
        }
    }

    private fun setBusy(id: Long?, busy: Boolean) {
        if (id == null) return
        _state.update { s -> s.copy(busyIds = if (busy) s.busyIds + id else s.busyIds - id) }
    }
}
