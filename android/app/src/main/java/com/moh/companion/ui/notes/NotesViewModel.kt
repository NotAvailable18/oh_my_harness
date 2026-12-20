package com.moh.companion.ui.notes

import androidx.lifecycle.ViewModel
import androidx.lifecycle.ViewModelProvider
import androidx.lifecycle.viewModelScope
import androidx.lifecycle.viewmodel.initializer
import androidx.lifecycle.viewmodel.viewModelFactory
import com.moh.companion.AppContainer
import com.moh.companion.net.dto.Note
import com.moh.companion.ui.assistant.userMessage
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.FlowPreview
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.flow.debounce
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.drop
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch

/** Поля заметки в редакторе. Сравниваются с [NoteEditor.baseline], чтобы понять, есть ли несохранённые правки. */
data class NoteFields(
    val title: String = "",
    val content: String = "",
    val tags: List<String> = emptyList(),
)

/** Открытый редактор: новая заметка ([noteId] = null) или существующая. */
data class NoteEditor(
    val noteId: String?,
    val fields: NoteFields,
    val baseline: NoteFields,
    val tagInput: String = "",
    val preview: Boolean = false,
    val saving: Boolean = false,
    val error: String? = null,
    val confirmDelete: Boolean = false,
    val confirmDiscard: Boolean = false,
) {
    val isNew: Boolean get() = noteId == null
    val dirty: Boolean get() = fields != baseline || tagInput.isNotBlank()
}

data class NotesUiState(
    val query: String = "",
    val notes: List<Note> = emptyList(),
    val loading: Boolean = true,
    val error: String? = null,
    val editor: NoteEditor? = null,
)

/**
 * Заметки: список с поиском (сервер, с задержкой ввода), редактор, удаление с подтверждением.
 * Все вызовы идут через AppContainer.guarded, поэтому 401 отмечает отзыв устройства.
 */
@OptIn(FlowPreview::class)
class NotesViewModel(private val container: AppContainer) : ViewModel() {
    private val _state = MutableStateFlow(NotesUiState())
    val state: StateFlow<NotesUiState> = _state.asStateFlow()

    private val queryFlow = MutableStateFlow("")

    init {
        // первое значение потока («пустой запрос») не грузим: список загрузит refresh() при открытии вкладки
        viewModelScope.launch {
            queryFlow
                .drop(1)
                .debounce(SEARCH_DEBOUNCE_MS)
                .distinctUntilChanged()
                .collectLatest { q -> load(q) }
        }
    }

    /** Перезагрузка списка по текущему запросу. */
    fun refresh() {
        viewModelScope.launch { load(queryFlow.value) }
    }

    fun retry() = refresh()

    fun setQuery(text: String) {
        _state.update { it.copy(query = text) }
        queryFlow.value = text
    }

    fun dismissError() {
        _state.update { it.copy(error = null) }
    }

    fun openNew() {
        openEditor(noteId = null, fields = NoteFields())
    }

    fun openNote(note: Note) {
        openEditor(noteId = note.id, fields = NoteFields(note.title, note.content, note.tags))
    }

    fun setTitle(value: String) = updateEditor { it.copy(fields = it.fields.copy(title = value)) }

    fun setContent(value: String) = updateEditor { it.copy(fields = it.fields.copy(content = value)) }

    /** Запятая в поле тегов завершает тег, остаток остаётся в поле. */
    fun setTagInput(value: String) = updateEditor { e ->
        val (tags, rest) = NotesLogic.consumeTagInput(e.fields.tags, value)
        e.copy(fields = e.fields.copy(tags = tags), tagInput = rest)
    }

    fun addPendingTag() = updateEditor { e ->
        e.copy(fields = e.fields.copy(tags = NotesLogic.addTags(e.fields.tags, listOf(e.tagInput))), tagInput = "")
    }

    fun removeTag(tag: String) = updateEditor { e ->
        e.copy(fields = e.fields.copy(tags = NotesLogic.removeTag(e.fields.tags, tag)))
    }

    fun togglePreview() = updateEditor { it.copy(preview = !it.preview) }

    fun setConfirmDelete(show: Boolean) = updateEditor { it.copy(confirmDelete = show) }

    fun setConfirmDiscard(show: Boolean) = updateEditor { it.copy(confirmDiscard = show) }

    /** Назад из редактора: при несохранённых правках сначала спрашиваем. */
    fun requestClose() {
        val editor = _state.value.editor ?: return
        if (editor.dirty) setConfirmDiscard(true) else closeEditor()
    }

    fun discardAndClose() = closeEditor()

    /** Сохранение: создание или обновление. Незавершённый тег из поля добавляется сразу. */
    fun save() {
        val editor = _state.value.editor ?: return
        if (editor.saving) return
        val fields = editor.fields.copy(tags = NotesLogic.addTags(editor.fields.tags, listOf(editor.tagInput)))
        if (!NotesLogic.canSave(fields.title, fields.content)) {
            updateEditor { it.copy(error = "Добавьте название или текст заметки.") }
            return
        }
        val id = editor.noteId
        updateEditor { it.copy(saving = true, error = null) }
        viewModelScope.launch {
            val result = call {
                if (id == null) {
                    container.notes.create(fields.title, fields.content, fields.tags)
                } else {
                    container.notes.update(id, fields.title, fields.content, fields.tags)
                        ?: throw IllegalStateException("Заметка не найдена. Возможно, её удалили на ПК.")
                }
            }
            result
                .onSuccess {
                    _state.update { it.copy(editor = null) }
                    load(_state.value.query)
                }
                .onFailure { e -> updateEditor { it.copy(saving = false, error = e.userMessage()) } }
        }
    }

    /** Удаление открытой заметки (после подтверждения в UI). */
    fun deleteCurrent() {
        val editor = _state.value.editor ?: return
        val id = editor.noteId ?: return
        updateEditor { it.copy(confirmDelete = false, saving = true, error = null) }
        viewModelScope.launch {
            call { container.notes.delete(id) }
                .onSuccess {
                    _state.update { it.copy(editor = null) }
                    load(_state.value.query)
                }
                .onFailure { e -> updateEditor { it.copy(saving = false, error = e.userMessage()) } }
        }
    }

    private fun openEditor(noteId: String?, fields: NoteFields) {
        _state.update { it.copy(editor = NoteEditor(noteId = noteId, fields = fields, baseline = fields)) }
    }

    private fun closeEditor() {
        _state.update { it.copy(editor = null) }
    }

    /** Меняет открытый редактор; без редактора состояние не трогаем. */
    private fun updateEditor(transform: (NoteEditor) -> NoteEditor) {
        _state.update { s -> s.editor?.let { s.copy(editor = transform(it)) } ?: s }
    }

    private suspend fun load(query: String) {
        _state.update { it.copy(loading = true) }
        call { container.notes.list(query.trim().takeIf { it.isNotEmpty() }) }
            .onSuccess { list -> _state.update { it.copy(notes = list, loading = false, error = null) } }
            .onFailure { e -> _state.update { it.copy(loading = false, error = e.userMessage()) } }
    }

    /** Перевод исключений в Result. Отмена корутины пробрасывается. */
    private suspend fun <T> call(block: suspend () -> T): Result<T> = try {
        Result.success(container.guarded(block))
    } catch (e: CancellationException) {
        throw e
    } catch (e: Exception) {
        Result.failure(e)
    }

    companion object {
        private const val SEARCH_DEBOUNCE_MS = 300L

        fun factory(container: AppContainer): ViewModelProvider.Factory = viewModelFactory {
            initializer { NotesViewModel(container) }
        }
    }
}
