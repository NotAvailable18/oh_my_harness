package com.moh.companion.ui.tasks

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Add
import androidx.compose.material.icons.filled.Check
import androidx.compose.material.icons.filled.Delete
import androidx.compose.material.icons.filled.Edit
import androidx.compose.material.icons.filled.PlayArrow
import androidx.compose.material.icons.filled.Stop
import androidx.compose.material.icons.outlined.PushPin
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.FilterChip
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.ListItem
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.SegmentedButton
import androidx.compose.material3.SegmentedButtonDefaults
import androidx.compose.material3.SingleChoiceSegmentedButtonRow
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.moh.companion.net.dto.Task
import com.moh.companion.net.dto.TaskStatus
import com.moh.companion.net.dto.TaskType
import com.moh.companion.net.dto.Workspace

/** Карточка задачи: описание, промпт, поля и действия. [task] == null — задача ещё не загружена. */
@OptIn(ExperimentalMaterial3Api::class, ExperimentalLayoutApi::class)
@Composable
fun TaskDetailSheet(
    task: Task?,
    busy: Boolean,
    onDismiss: () -> Unit,
    onStart: () -> Unit,
    onStop: () -> Unit,
    onComplete: () -> Unit,
    onTogglePin: () -> Unit,
    onEdit: () -> Unit,
    onDelete: () -> Unit,
) {
    val sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true)
    var confirmDelete by remember { mutableStateOf(false) }
    val titleText = task?.title.orEmpty()

    ModalBottomSheet(onDismissRequest = onDismiss, sheetState = sheetState) {
        if (task == null) {
            Box(Modifier.fillMaxWidth().height(160.dp), contentAlignment = Alignment.Center) {
                CircularProgressIndicator()
            }
            return@ModalBottomSheet
        }
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .verticalScroll(rememberScrollState())
                .padding(horizontal = 16.dp)
                .padding(bottom = 24.dp),
            verticalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            Text(task.title, style = MaterialTheme.typography.headlineSmall)
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                Tag(statusLabel(task.status))
                if (task.pinned) {
                    Tag(
                        "Закреплена",
                        container = MaterialTheme.colorScheme.tertiaryContainer,
                        content = MaterialTheme.colorScheme.onTertiaryContainer,
                    )
                }
            }
            InfoLine("Проект", task.workspacePath)
            InfoLine("Тип", task.taskTypeName)
            InfoLine("Модель", task.modelId)
            InfoLine("Приоритет", TaskPriority.label(task.priority))
            InfoLine("В очереди", task.queuePosition?.let { "позиция $it" })
            InfoLine("Этап", task.currentStage)
            InfoLine("План", task.planProgress)
            InfoLine("Создана", formatTaskDate(task.createdAt))
            InfoLine("Начата", task.startedAt?.let { formatTaskDate(it) })
            InfoLine("Завершена", task.finishedAt?.let { formatTaskDate(it) })

            task.description?.takeIf { it.isNotBlank() }?.let { text ->
                Text(text, style = MaterialTheme.typography.bodyMedium)
            }
            task.prompt?.takeIf { it.isNotBlank() }?.let { prompt ->
                Surface(shape = RoundedCornerShape(12.dp), color = MaterialTheme.colorScheme.surfaceContainerHigh) {
                    Column(Modifier.padding(12.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                        Text(
                            "Промпт задачи",
                            style = MaterialTheme.typography.labelMedium,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                        )
                        Text(prompt, style = MaterialTheme.typography.bodySmall.copy(fontFamily = FontFamily.Monospace))
                    }
                }
            }

            if (busy) {
                LinearProgressIndicator(Modifier.fillMaxWidth())
            }

            FlowRow(
                horizontalArrangement = Arrangement.spacedBy(8.dp),
                verticalArrangement = Arrangement.spacedBy(4.dp),
            ) {
                if (task.status == TaskStatus.TODO) {
                    Button(onClick = onStart, enabled = !busy) {
                        Icon(Icons.Filled.PlayArrow, contentDescription = null, modifier = Modifier.size(18.dp))
                        Spacer(Modifier.width(6.dp))
                        Text("Запустить")
                    }
                }
                if (task.status == TaskStatus.DOING) {
                    OutlinedButton(onClick = onStop, enabled = !busy) {
                        Icon(Icons.Filled.Stop, contentDescription = null, modifier = Modifier.size(18.dp))
                        Spacer(Modifier.width(6.dp))
                        Text("Остановить")
                    }
                }
                if (task.status != TaskStatus.DONE) {
                    OutlinedButton(onClick = onComplete, enabled = !busy) {
                        Icon(Icons.Filled.Check, contentDescription = null, modifier = Modifier.size(18.dp))
                        Spacer(Modifier.width(6.dp))
                        Text("Завершить")
                    }
                }
                if (task.status == TaskStatus.TODO) {
                    OutlinedButton(onClick = onTogglePin, enabled = !busy) {
                        Icon(Icons.Outlined.PushPin, contentDescription = null, modifier = Modifier.size(18.dp))
                        Spacer(Modifier.width(6.dp))
                        Text(if (task.pinned) "Открепить" else "Закрепить")
                    }
                }
                OutlinedButton(onClick = onEdit, enabled = !busy) {
                    Icon(Icons.Filled.Edit, contentDescription = null, modifier = Modifier.size(18.dp))
                    Spacer(Modifier.width(6.dp))
                    Text("Изменить")
                }
                TextButton(
                    onClick = { confirmDelete = true },
                    enabled = !busy,
                    colors = ButtonDefaults.textButtonColors(contentColor = MaterialTheme.colorScheme.error),
                ) {
                    Icon(Icons.Filled.Delete, contentDescription = null, modifier = Modifier.size(18.dp))
                    Spacer(Modifier.width(6.dp))
                    Text("Удалить")
                }
            }
        }
    }

    if (confirmDelete) {
        AlertDialog(
            onDismissRequest = { confirmDelete = false },
            title = { Text("Удалить задачу?") },
            text = { Text("Задача «$titleText» будет удалена без возможности восстановления.") },
            confirmButton = {
                TextButton(onClick = {
                    confirmDelete = false
                    onDelete()
                }) { Text("Удалить") }
            },
            dismissButton = { TextButton(onClick = { confirmDelete = false }) { Text("Отмена") } },
        )
    }
}

/** Редактор задачи: создание и правка. Черновик хранится внутри, сохранение отдаёт [onSave]. */
@OptIn(ExperimentalMaterial3Api::class, ExperimentalLayoutApi::class)
@Composable
fun TaskEditorSheet(
    heading: String,
    initial: TaskDraft,
    workspaces: List<Workspace>,
    types: List<TaskType>,
    saving: Boolean,
    error: String?,
    onDismiss: () -> Unit,
    onSave: (TaskDraft) -> Unit,
) {
    val sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true)
    var draft by remember(initial) { mutableStateOf(initial) }
    var touched by remember { mutableStateOf(false) }

    ModalBottomSheet(onDismissRequest = onDismiss, sheetState = sheetState) {
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .verticalScroll(rememberScrollState())
                .imePadding()
                .padding(horizontal = 16.dp)
                .padding(bottom = 24.dp),
            verticalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            Text(heading, style = MaterialTheme.typography.titleLarge)

            val titleMissing = touched && draft.title.isBlank()
            OutlinedTextField(
                value = draft.title,
                onValueChange = { draft = draft.copy(title = it) },
                label = { Text("Название *") },
                singleLine = true,
                isError = titleMissing,
                supportingText = if (titleMissing) {
                    { Text("Укажите название задачи") }
                } else {
                    null
                },
                modifier = Modifier.fillMaxWidth(),
            )
            OutlinedTextField(
                value = draft.description,
                onValueChange = { draft = draft.copy(description = it) },
                label = { Text("Описание") },
                minLines = 2,
                maxLines = 5,
                modifier = Modifier.fillMaxWidth(),
            )
            OutlinedTextField(
                value = draft.prompt,
                onValueChange = { draft = draft.copy(prompt = it) },
                label = { Text("Промпт (что сделать агенту)") },
                minLines = 3,
                maxLines = 10,
                modifier = Modifier.fillMaxWidth(),
            )

            ProjectPicker(
                selected = draft.workspacePath,
                workspaces = workspaces,
                onSelect = { draft = draft.copy(workspacePath = it) },
            )

            OutlinedTextField(
                value = draft.taskType,
                onValueChange = { draft = draft.copy(taskType = it) },
                label = { Text("Тип задачи") },
                singleLine = true,
                modifier = Modifier.fillMaxWidth(),
            )
            if (types.isNotEmpty()) {
                FlowRow(
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                    verticalArrangement = Arrangement.spacedBy(4.dp),
                ) {
                    types.forEach { type ->
                        val selected = draft.taskType.trim() == type.name
                        FilterChip(
                            selected = selected,
                            onClick = { draft = draft.copy(taskType = if (selected) "" else type.name) },
                            label = { Text(type.name) },
                        )
                    }
                }
            }

            OutlinedTextField(
                value = draft.modelId,
                onValueChange = { draft = draft.copy(modelId = it) },
                label = { Text("Модель (необязательно)") },
                singleLine = true,
                modifier = Modifier.fillMaxWidth(),
            )

            Text("Приоритет", style = MaterialTheme.typography.labelLarge)
            SingleChoiceSegmentedButtonRow(modifier = Modifier.fillMaxWidth()) {
                TaskPriority.all.forEachIndexed { index, priority ->
                    SegmentedButton(
                        selected = draft.priority == priority,
                        onClick = { draft = draft.copy(priority = priority) },
                        shape = SegmentedButtonDefaults.itemShape(index = index, count = TaskPriority.all.size),
                    ) {
                        Text(TaskPriority.label(priority))
                    }
                }
            }

            error?.let {
                Text(it, color = MaterialTheme.colorScheme.error, style = MaterialTheme.typography.bodyMedium)
            }

            Row(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
                Button(
                    onClick = {
                        touched = true
                        if (draft.canSave) onSave(draft)
                    },
                    enabled = !saving,
                ) {
                    if (saving) {
                        CircularProgressIndicator(Modifier.size(18.dp), strokeWidth = 2.dp)
                        Spacer(Modifier.width(8.dp))
                    }
                    Text("Сохранить")
                }
                TextButton(onClick = onDismiss, enabled = !saving) { Text("Отмена") }
            }
        }
    }
}

/** Выбор проекта: «Без проекта» или один из проектов. Путь, которого нет в списке, тоже показываем. */
@Composable
private fun ProjectPicker(selected: String?, workspaces: List<Workspace>, onSelect: (String?) -> Unit) {
    var expanded by remember { mutableStateOf(false) }
    val selectedKey = normalizeProjectPath(selected)
    val known = workspaces.any { normalizeProjectPath(it.path) == selectedKey }

    Box(Modifier.fillMaxWidth()) {
        OutlinedTextField(
            value = selected.orEmpty(),
            onValueChange = {},
            readOnly = true,
            label = { Text("Проект") },
            placeholder = { Text("Без проекта") },
            singleLine = true,
            modifier = Modifier.fillMaxWidth(),
        )
        // прозрачный слой поверх поля: открывает меню по нажатию
        Box(Modifier.matchParentSize().clickable { expanded = true })
        DropdownMenu(expanded = expanded, onDismissRequest = { expanded = false }) {
            DropdownMenuItem(
                text = { Text("Без проекта") },
                onClick = {
                    onSelect(null)
                    expanded = false
                },
            )
            if (selected != null && !known) {
                DropdownMenuItem(
                    text = { Text(pathBaseName(selected), maxLines = 1, overflow = TextOverflow.Ellipsis) },
                    onClick = {
                        onSelect(selected)
                        expanded = false
                    },
                )
            }
            workspaces.forEach { ws ->
                DropdownMenuItem(
                    text = {
                        Column {
                            Text(ws.name.ifBlank { pathBaseName(ws.path) }, maxLines = 1, overflow = TextOverflow.Ellipsis)
                            Text(
                                ws.path,
                                style = MaterialTheme.typography.bodySmall,
                                color = MaterialTheme.colorScheme.onSurfaceVariant,
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis,
                            )
                        }
                    },
                    onClick = {
                        onSelect(ws.path)
                        expanded = false
                    },
                )
            }
        }
    }
}

/** Справочник типов задач: список, добавление и удаление. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun TaskTypesSheet(
    types: List<TaskType>,
    onAdd: (String) -> Unit,
    onDelete: (TaskType) -> Unit,
    onDismiss: () -> Unit,
) {
    val sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true)
    var newName by remember { mutableStateOf("") }
    var toDelete by remember { mutableStateOf<TaskType?>(null) }

    ModalBottomSheet(onDismissRequest = onDismiss, sheetState = sheetState) {
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .verticalScroll(rememberScrollState())
                .imePadding()
                .padding(horizontal = 16.dp)
                .padding(bottom = 24.dp),
            verticalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            Text("Типы задач", style = MaterialTheme.typography.titleLarge)
            Row(verticalAlignment = Alignment.CenterVertically) {
                OutlinedTextField(
                    value = newName,
                    onValueChange = { newName = it },
                    label = { Text("Новый тип") },
                    singleLine = true,
                    modifier = Modifier.weight(1f),
                )
                IconButton(
                    onClick = {
                        onAdd(newName)
                        newName = ""
                    },
                    enabled = newName.isNotBlank(),
                ) {
                    Icon(Icons.Filled.Add, contentDescription = "Добавить тип")
                }
            }
            if (types.isEmpty()) {
                Text(
                    "Типов пока нет.",
                    style = MaterialTheme.typography.bodyMedium,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
            types.forEach { type ->
                ListItem(
                    headlineContent = { Text(type.name, maxLines = 1, overflow = TextOverflow.Ellipsis) },
                    trailingContent = {
                        IconButton(onClick = { toDelete = type }) {
                            Icon(Icons.Filled.Delete, contentDescription = "Удалить тип ${type.name}")
                        }
                    },
                )
            }
        }
    }

    toDelete?.let { type ->
        AlertDialog(
            onDismissRequest = { toDelete = null },
            title = { Text("Удалить тип?") },
            text = { Text("Тип «${type.name}» будет удалён из справочника. Задачи с этим типом останутся без типа.") },
            confirmButton = {
                TextButton(onClick = {
                    toDelete = null
                    onDelete(type)
                }) { Text("Удалить") }
            },
            dismissButton = { TextButton(onClick = { toDelete = null }) { Text("Отмена") } },
        )
    }
}
