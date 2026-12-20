package com.moh.companion.ui.notes

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material.icons.filled.Add
import androidx.compose.material.icons.filled.Close
import androidx.compose.material.icons.filled.Delete
import androidx.compose.material.icons.filled.Done
import androidx.compose.material.icons.filled.Edit
import androidx.compose.material.icons.filled.Search
import androidx.compose.material.icons.filled.Visibility
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Card
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.InputChip
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TopAppBar
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewmodel.compose.viewModel
import com.mikepenz.markdown.m3.Markdown
import com.moh.companion.net.dto.Note
import com.moh.companion.ui.LocalAppContainer

/** Вкладка «Заметки»: список с поиском, редактор (название, текст, теги) с превью Markdown, удаление с подтверждением. */
@Composable
fun NotesScreen() {
    val container = LocalAppContainer.current
    val vm: NotesViewModel = viewModel(factory = NotesViewModel.factory(container))
    val state by vm.state.collectAsStateWithLifecycle()

    LaunchedEffect(Unit) { vm.refresh() }

    val editor = state.editor
    BackHandler(enabled = editor != null) { vm.requestClose() }

    if (editor == null) {
        NotesListScreen(state = state, vm = vm)
    } else {
        NoteEditorScreen(editor = editor, vm = vm)
    }
}

@Composable
private fun NotesListScreen(state: NotesUiState, vm: NotesViewModel) {
    Scaffold(
        topBar = {
            TopAppBar(
                title = { Text("Заметки") },
                actions = {
                    IconButton(onClick = vm::openNew) {
                        Icon(Icons.Filled.Add, contentDescription = "Новая заметка")
                    }
                },
            )
        },
    ) { padding ->
        Column(
            Modifier.fillMaxSize().padding(padding).padding(horizontal = 12.dp),
            verticalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            OutlinedTextField(
                value = state.query,
                onValueChange = vm::setQuery,
                modifier = Modifier.fillMaxWidth().padding(top = 8.dp),
                singleLine = true,
                placeholder = { Text("Поиск заметок…") },
                leadingIcon = { Icon(Icons.Filled.Search, contentDescription = null) },
                trailingIcon = {
                    if (state.query.isNotEmpty()) {
                        IconButton(onClick = { vm.setQuery("") }) {
                            Icon(Icons.Filled.Close, contentDescription = "Очистить поиск")
                        }
                    }
                },
            )
            if (state.loading) LinearProgressIndicator(Modifier.fillMaxWidth())
            state.error?.let { message ->
                ErrorCard(message = message, onRetry = vm::retry, onDismiss = vm::dismissError)
            }
            NotesBody(state = state, onOpen = vm::openNote)
        }
    }
}

@Composable
private fun NotesBody(state: NotesUiState, onOpen: (Note) -> Unit) {
    when {
        state.notes.isNotEmpty() -> LazyColumn(
            modifier = Modifier.fillMaxSize(),
            verticalArrangement = Arrangement.spacedBy(8.dp),
            contentPadding = PaddingValues(bottom = 16.dp),
        ) {
            items(state.notes, key = { it.id }) { note ->
                NoteCard(note = note, onClick = { onOpen(note) })
            }
        }
        state.loading -> Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
            CircularProgressIndicator()
        }
        state.error == null -> Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
            Text(
                text = if (state.query.isBlank()) "Заметок нет." else "Ничего не найдено.",
                style = MaterialTheme.typography.bodyMedium,
            )
        }
    }
}

@Composable
private fun NoteCard(note: Note, onClick: () -> Unit) {
    Card(onClick = onClick, modifier = Modifier.fillMaxWidth()) {
        Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
            Text(
                text = note.title.ifBlank { "(без названия)" },
                style = MaterialTheme.typography.titleMedium,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
            val snippet = NotesLogic.snippet(note.content)
            if (snippet.isNotEmpty()) {
                Text(
                    text = snippet,
                    style = MaterialTheme.typography.bodyMedium,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    maxLines = 2,
                    overflow = TextOverflow.Ellipsis,
                )
            }
            if (note.tags.isNotEmpty()) {
                Text(
                    text = note.tags.joinToString("  ") { "#$it" },
                    style = MaterialTheme.typography.labelMedium,
                    color = MaterialTheme.colorScheme.primary,
                )
            }
        }
    }
}

@Composable
private fun ErrorCard(message: String, onRetry: () -> Unit, onDismiss: () -> Unit) {
    Card(
        colors = CardDefaults.cardColors(containerColor = MaterialTheme.colorScheme.errorContainer),
        modifier = Modifier.fillMaxWidth(),
    ) {
        Column(Modifier.padding(start = 16.dp, end = 4.dp, top = 4.dp, bottom = 4.dp)) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Text(
                    text = message,
                    color = MaterialTheme.colorScheme.onErrorContainer,
                    style = MaterialTheme.typography.bodyMedium,
                    modifier = Modifier.weight(1f),
                )
                IconButton(onClick = onDismiss) {
                    Icon(Icons.Filled.Close, contentDescription = "Скрыть ошибку")
                }
            }
            TextButton(onClick = onRetry) { Text("Повторить") }
        }
    }
}

@Composable
private fun NoteEditorScreen(editor: NoteEditor, vm: NotesViewModel) {
    Scaffold(
        topBar = {
            TopAppBar(
                title = { Text(if (editor.isNew) "Новая заметка" else "Заметка") },
                navigationIcon = {
                    IconButton(onClick = vm::requestClose) {
                        Icon(Icons.AutoMirrored.Filled.ArrowBack, contentDescription = "Назад")
                    }
                },
                actions = {
                    IconButton(onClick = vm::togglePreview) {
                        Icon(
                            imageVector = if (editor.preview) Icons.Filled.Edit else Icons.Filled.Visibility,
                            contentDescription = if (editor.preview) "Вернуться к редактированию" else "Показать превью Markdown",
                        )
                    }
                    if (!editor.isNew) {
                        IconButton(onClick = { vm.setConfirmDelete(true) }, enabled = !editor.saving) {
                            Icon(Icons.Filled.Delete, contentDescription = "Удалить заметку")
                        }
                    }
                    IconButton(onClick = vm::save, enabled = !editor.saving) {
                        Icon(Icons.Filled.Done, contentDescription = "Сохранить заметку")
                    }
                },
            )
        },
    ) { padding ->
        Column(
            Modifier
                .fillMaxSize()
                .padding(padding)
                .verticalScroll(rememberScrollState())
                .padding(16.dp),
            verticalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            if (editor.saving) LinearProgressIndicator(Modifier.fillMaxWidth())
            editor.error?.let { text ->
                Text(text = text, color = MaterialTheme.colorScheme.error, style = MaterialTheme.typography.bodyMedium)
            }
            OutlinedTextField(
                value = editor.fields.title,
                onValueChange = vm::setTitle,
                modifier = Modifier.fillMaxWidth(),
                label = { Text("Название") },
                singleLine = true,
            )
            TagsEditor(editor = editor, vm = vm)
            if (editor.preview) {
                PreviewBlock(content = editor.fields.content)
            } else {
                OutlinedTextField(
                    value = editor.fields.content,
                    onValueChange = vm::setContent,
                    modifier = Modifier.fillMaxWidth(),
                    label = { Text("Текст (Markdown)") },
                    minLines = 8,
                )
            }
        }
    }

    if (editor.confirmDelete) {
        AlertDialog(
            onDismissRequest = { vm.setConfirmDelete(false) },
            title = { Text("Удалить заметку?") },
            text = { Text("Заметка «${editor.fields.title.ifBlank { "без названия" }}» будет удалена без восстановления.") },
            confirmButton = {
                TextButton(onClick = vm::deleteCurrent) {
                    Text("Удалить", color = MaterialTheme.colorScheme.error)
                }
            },
            dismissButton = {
                TextButton(onClick = { vm.setConfirmDelete(false) }) { Text("Отмена") }
            },
        )
    }

    if (editor.confirmDiscard) {
        AlertDialog(
            onDismissRequest = { vm.setConfirmDiscard(false) },
            title = { Text("Закрыть без сохранения?") },
            text = { Text("Несохранённые изменения будут потеряны.") },
            confirmButton = { TextButton(onClick = vm::discardAndClose) { Text("Закрыть") } },
            dismissButton = { TextButton(onClick = { vm.setConfirmDiscard(false) }) { Text("Продолжить") } },
        )
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun TagsEditor(editor: NoteEditor, vm: NotesViewModel) {
    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Text("Теги", style = MaterialTheme.typography.labelLarge)
        if (editor.fields.tags.isNotEmpty()) {
            FlowRow(
                horizontalArrangement = Arrangement.spacedBy(8.dp),
                verticalArrangement = Arrangement.spacedBy(4.dp),
            ) {
                editor.fields.tags.forEach { tag ->
                    InputChip(
                        selected = false,
                        onClick = { vm.removeTag(tag) },
                        label = { Text("#$tag") },
                        trailingIcon = {
                            Icon(
                                Icons.Filled.Close,
                                contentDescription = "Удалить тег #$tag",
                                modifier = Modifier.size(18.dp),
                            )
                        },
                    )
                }
            }
        }
        OutlinedTextField(
            value = editor.tagInput,
            onValueChange = vm::setTagInput,
            modifier = Modifier.fillMaxWidth(),
            label = { Text("Новый тег") },
            placeholder = { Text("через запятую или Enter") },
            singleLine = true,
            keyboardOptions = KeyboardOptions(imeAction = ImeAction.Done),
            keyboardActions = KeyboardActions(onDone = { vm.addPendingTag() }),
            trailingIcon = {
                IconButton(onClick = vm::addPendingTag, enabled = editor.tagInput.isNotBlank()) {
                    Icon(Icons.Filled.Add, contentDescription = "Добавить тег")
                }
            },
        )
    }
}

@Composable
private fun PreviewBlock(content: String) {
    if (content.isBlank()) {
        Text(
            text = "Текст пуст.",
            style = MaterialTheme.typography.bodyMedium,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
    } else {
        Markdown(content = content, modifier = Modifier.fillMaxWidth())
    }
}
