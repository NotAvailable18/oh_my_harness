package com.moh.companion.ui.tasks

import androidx.compose.foundation.gestures.detectDragGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyItemScope
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Add
import androidx.compose.material.icons.filled.ArrowDownward
import androidx.compose.material.icons.filled.ArrowUpward
import androidx.compose.material.icons.filled.DragHandle
import androidx.compose.material.icons.filled.Label
import androidx.compose.material.icons.filled.PlayArrow
import androidx.compose.material.icons.filled.PushPin
import androidx.compose.material.icons.filled.Refresh
import androidx.compose.material.icons.filled.Remove
import androidx.compose.material.icons.filled.SkipNext
import androidx.compose.material.icons.filled.Stop
import androidx.compose.material.icons.outlined.PushPin
import androidx.compose.material3.Card
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.FilterChip
import androidx.compose.material3.FloatingActionButton
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.PrimaryTabRow
import androidx.compose.material3.Scaffold
import androidx.compose.material3.SnackbarHost
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.Tab
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TopAppBar
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.zIndex
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewmodel.compose.viewModel
import androidx.lifecycle.viewmodel.initializer
import androidx.lifecycle.viewmodel.viewModelFactory
import com.moh.companion.net.dto.Task
import com.moh.companion.net.dto.TaskStatus
import com.moh.companion.net.dto.Workspace
import com.moh.companion.ui.LocalAppContainer
import com.moh.companion.ui.nav.DeepLink
import com.moh.companion.ui.nav.DeepLinkBus

/** Раздел «Задачи»: вкладки todo / doing / done, очередь с перетаскиванием, карточки и редактор. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun TasksScreen() {
    val container = LocalAppContainer.current
    val vm: TasksViewModel = viewModel(factory = viewModelFactory { initializer { TasksViewModel(container) } })
    val state by vm.state.collectAsStateWithLifecycle()
    val link by DeepLinkBus.pending.collectAsStateWithLifecycle()

    val snackbar = remember { SnackbarHostState() }
    val listState = rememberLazyListState()
    var showTypes by rememberSaveable { mutableStateOf(false) }
    var dragId by remember { mutableStateOf<Long?>(null) }
    var dragDy by remember { mutableFloatStateOf(0f) }
    val sections = remember(state.tasks, state.projectPath) { state.sections }
    val error = state.error

    // переход из уведомления: открыть карточку задачи и погасить запрос
    LaunchedEffect(link) {
        val current = link
        if (current is DeepLink.Task) {
            DeepLinkBus.consume()
            vm.openTask(current.taskId)
        }
    }
    LaunchedEffect(state.message) {
        val text = state.message ?: return@LaunchedEffect
        snackbar.showSnackbar(text)
        vm.consumeMessage()
    }

    val actions = TaskActions(
        busyIds = state.busyIds,
        onOpen = { vm.openTask(it.id) },
        onStart = vm::start,
        onStop = vm::stop,
        onTogglePin = vm::togglePin,
    )
    val queueCallbacks = QueueCallbacks(
        onOpen = { vm.openTask(it.id) },
        onMove = { task, delta -> vm.moveVisible(task, delta) },
        onRemove = vm::removeFromQueue,
        onDragStart = { task ->
            dragId = task.id
            dragDy = 0f
        },
        onDrag = { dy -> dragDy += dy },
        onDragEnd = { task ->
            val target = dropTargetId(listState, sections.queue, task.id, dragDy)
            dragId = null
            dragDy = 0f
            if (target != null) vm.moveInQueue(task.id, target)
        },
        onDragCancel = {
            dragId = null
            dragDy = 0f
        },
    )

    Scaffold(
        topBar = {
            TopAppBar(
                title = { Text("Задачи") },
                actions = {
                    IconButton(onClick = { showTypes = true }) {
                        Icon(Icons.Filled.Label, contentDescription = "Типы задач")
                    }
                    IconButton(onClick = vm::refresh) {
                        Icon(Icons.Filled.Refresh, contentDescription = "Обновить")
                    }
                },
            )
        },
        floatingActionButton = {
            FloatingActionButton(onClick = vm::startCreate) {
                Icon(Icons.Filled.Add, contentDescription = "Новая задача")
            }
        },
        snackbarHost = { SnackbarHost(snackbar) },
    ) { padding ->
        Column(Modifier.fillMaxSize().padding(padding)) {
            if (state.workspaces.isNotEmpty()) {
                ProjectFilterRow(
                    workspaces = state.workspaces,
                    selected = state.projectPath,
                    onSelect = vm::selectProject,
                )
            }
            PrimaryTabRow(selectedTabIndex = state.tab.ordinal) {
                TaskTab.entries.forEach { tab ->
                    Tab(
                        selected = state.tab == tab,
                        onClick = { vm.selectTab(tab) },
                        text = {
                            Text(
                                "${tab.label} · ${sections.count(tab)}",
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis,
                            )
                        },
                    )
                }
            }
            if (error != null && state.tasks.isNotEmpty()) {
                ErrorBanner(text = error, onRetry = vm::refresh)
            }
            when {
                state.loading && state.tasks.isEmpty() -> CenteredProgress(Modifier.weight(1f))
                error != null && state.tasks.isEmpty() -> FullScreenError(
                    text = error,
                    onRetry = vm::refresh,
                    modifier = Modifier.weight(1f),
                )
                else -> LazyColumn(
                    state = listState,
                    modifier = Modifier.weight(1f),
                    contentPadding = PaddingValues(start = 16.dp, end = 16.dp, top = 8.dp, bottom = 96.dp),
                    verticalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    when (state.tab) {
                        TaskTab.TODO -> todoItems(
                            sections = sections,
                            actions = actions,
                            queue = queueCallbacks,
                            dragId = dragId,
                            dragDy = dragDy,
                            onStartNext = vm::startNext,
                        )
                        TaskTab.DOING -> plainTaskItems(
                            tasks = sections.doing,
                            emptyText = "Сейчас ничего не выполняется.",
                            actions = actions,
                        )
                        TaskTab.DONE -> plainTaskItems(
                            tasks = sections.done,
                            emptyText = "Завершённых задач пока нет.",
                            actions = actions,
                        )
                    }
                }
            }
        }
    }

    when (val panel = state.panel) {
        is TaskPanel.Detail -> {
            val task = state.taskById(panel.taskId)
            TaskDetailSheet(
                task = task,
                busy = panel.taskId in state.busyIds,
                onDismiss = vm::closePanel,
                onStart = { task?.let(vm::start) },
                onStop = { task?.let(vm::stop) },
                onComplete = { task?.let(vm::complete) },
                onTogglePin = { task?.let(vm::togglePin) },
                onEdit = { task?.let(vm::startEdit) },
                onDelete = { task?.let(vm::delete) },
            )
        }
        is TaskPanel.Edit -> {
            val editing = panel.taskId?.let { state.taskById(it) }
            val initial = remember(panel) { editing?.toDraft() ?: TaskDraft() }
            TaskEditorSheet(
                heading = if (panel.taskId == null) "Новая задача" else "Редактирование задачи",
                initial = initial,
                workspaces = state.workspaces,
                types = state.types,
                saving = state.saving,
                error = state.editorError,
                onDismiss = vm::closePanel,
                onSave = { draft -> vm.saveDraft(draft, panel.taskId) },
            )
        }
        null -> Unit
    }

    if (showTypes) {
        TaskTypesSheet(
            types = state.types,
            onAdd = vm::addType,
            onDelete = vm::deleteType,
            onDismiss = { showTypes = false },
        )
    }
}

/** Обработчики карточек задач (без очереди). */
private class TaskActions(
    val busyIds: Set<Long>,
    val onOpen: (Task) -> Unit,
    val onStart: (Task) -> Unit,
    val onStop: (Task) -> Unit,
    val onTogglePin: (Task) -> Unit,
)

/** Обработчики строк очереди, включая перетаскивание. */
private class QueueCallbacks(
    val onOpen: (Task) -> Unit,
    val onMove: (Task, Int) -> Unit,
    val onRemove: (Task) -> Unit,
    val onDragStart: (Task) -> Unit,
    val onDrag: (Float) -> Unit,
    val onDragEnd: (Task) -> Unit,
    val onDragCancel: () -> Unit,
)

/** Вкладка «К работе»: очередь сверху, затем остальные задачи. */
private fun LazyListScope.todoItems(
    sections: TaskSections,
    actions: TaskActions,
    queue: QueueCallbacks,
    dragId: Long?,
    dragDy: Float,
    onStartNext: () -> Unit,
) {
    if (sections.queue.isNotEmpty()) {
        item(key = "h-queue") {
            SectionHeader(
                title = "Очередь · ${sections.queue.size}",
                action = {
                    TextButton(onClick = onStartNext) {
                        Icon(Icons.Filled.SkipNext, contentDescription = null, modifier = Modifier.size(18.dp))
                        Spacer(Modifier.width(4.dp))
                        Text("Запустить следующую")
                    }
                },
            )
        }
        itemsIndexed(sections.queue, key = { _, task -> "q-${task.id}" }) { index, task ->
            QueueRow(
                task = task,
                position = index,
                isFirst = index == 0,
                isLast = index == sections.queue.lastIndex,
                busy = task.id in actions.busyIds,
                dragging = dragId == task.id,
                dragOffset = if (dragId == task.id) dragDy else 0f,
                onOpen = { queue.onOpen(task) },
                onMoveUp = { queue.onMove(task, -1) },
                onMoveDown = { queue.onMove(task, 1) },
                onRemove = { queue.onRemove(task) },
                onDragStart = { queue.onDragStart(task) },
                onDrag = queue.onDrag,
                onDragEnd = { queue.onDragEnd(task) },
                onDragCancel = queue.onDragCancel,
            )
        }
    }
    item(key = "h-todo") {
        SectionHeader(title = "Задачи · ${sections.todo.size}")
    }
    if (sections.queue.isEmpty() && sections.todo.isEmpty()) {
        item(key = "empty-todo") {
            EmptyHint("Задач нет. Нажмите «+», чтобы создать первую.")
        }
    }
    items(sections.todo, key = { task -> "t-${task.id}" }) { task ->
        TaskCard(
            task = task,
            busy = task.id in actions.busyIds,
            onOpen = { actions.onOpen(task) },
            onStart = { actions.onStart(task) },
            onStop = { actions.onStop(task) },
            onTogglePin = { actions.onTogglePin(task) },
        )
    }
}

/** Вкладки «В работе» и «Завершённые»: простой список карточек. */
private fun LazyListScope.plainTaskItems(tasks: List<Task>, emptyText: String, actions: TaskActions) {
    if (tasks.isEmpty()) {
        item(key = "empty-plain") { EmptyHint(emptyText) }
    }
    items(tasks, key = { task -> "p-${task.id}" }) { task ->
        TaskCard(
            task = task,
            busy = task.id in actions.busyIds,
            onOpen = { actions.onOpen(task) },
            onStart = { actions.onStart(task) },
            onStop = { actions.onStop(task) },
            onTogglePin = { actions.onTogglePin(task) },
        )
    }
}

@Composable
private fun SectionHeader(title: String, action: (@Composable () -> Unit)? = null) {
    Row(
        modifier = Modifier.fillMaxWidth().padding(top = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Text(
            title,
            modifier = Modifier.weight(1f),
            style = MaterialTheme.typography.titleSmall,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
        action?.invoke()
    }
}

/** Карточка задачи: данные слева, действия справа. Нажатие открывает карточку. */
@Composable
private fun LazyItemScope.TaskCard(
    task: Task,
    busy: Boolean,
    onOpen: () -> Unit,
    onStart: () -> Unit,
    onStop: () -> Unit,
    onTogglePin: () -> Unit,
) {
    Card(onClick = onOpen, modifier = Modifier.fillMaxWidth().animateItem()) {
        Row(
            modifier = Modifier.padding(start = 16.dp, top = 8.dp, bottom = 8.dp, end = 4.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            TaskSummary(task = task, modifier = Modifier.weight(1f))
            when {
                busy -> Box(Modifier.size(48.dp), contentAlignment = Alignment.Center) {
                    CircularProgressIndicator(Modifier.size(24.dp), strokeWidth = 2.dp)
                }
                task.status == TaskStatus.TODO -> {
                    IconButton(onClick = onTogglePin) {
                        Icon(
                            if (task.pinned) Icons.Filled.PushPin else Icons.Outlined.PushPin,
                            contentDescription = if (task.pinned) "Открепить задачу" else "Закрепить задачу",
                        )
                    }
                    IconButton(onClick = onStart) {
                        Icon(Icons.Filled.PlayArrow, contentDescription = "Запустить задачу")
                    }
                }
                task.status == TaskStatus.DOING -> IconButton(onClick = onStop) {
                    Icon(Icons.Filled.Stop, contentDescription = "Остановить задачу")
                }
            }
        }
    }
}

/** Строка очереди: ручка перетаскивания, кнопки вверх и вниз, снятие с очереди. */
@Composable
private fun LazyItemScope.QueueRow(
    task: Task,
    position: Int,
    isFirst: Boolean,
    isLast: Boolean,
    busy: Boolean,
    dragging: Boolean,
    dragOffset: Float,
    onOpen: () -> Unit,
    onMoveUp: () -> Unit,
    onMoveDown: () -> Unit,
    onRemove: () -> Unit,
    onDragStart: () -> Unit,
    onDrag: (Float) -> Unit,
    onDragEnd: () -> Unit,
    onDragCancel: () -> Unit,
) {
    // жесты сохраняют актуальные лямбды без перезапуска pointerInput
    val currentDragStart by rememberUpdatedState(onDragStart)
    val currentDrag by rememberUpdatedState(onDrag)
    val currentDragEnd by rememberUpdatedState(onDragEnd)
    val currentDragCancel by rememberUpdatedState(onDragCancel)

    Card(
        onClick = onOpen,
        modifier = Modifier
            .fillMaxWidth()
            .animateItem()
            .zIndex(if (dragging) 1f else 0f)
            .graphicsLayer { translationY = dragOffset },
    ) {
        Row(
            modifier = Modifier.padding(start = 4.dp, end = 4.dp, top = 4.dp, bottom = 4.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Box(
                modifier = Modifier
                    .size(48.dp)
                    .pointerInput(task.id) {
                        detectDragGestures(
                            onDragStart = { currentDragStart() },
                            onDragEnd = { currentDragEnd() },
                            onDragCancel = { currentDragCancel() },
                            onDrag = { change, amount ->
                                change.consume()
                                currentDrag(amount.y)
                            },
                        )
                    },
                contentAlignment = Alignment.Center,
            ) {
                Icon(Icons.Filled.DragHandle, contentDescription = "Перетащить в очереди")
            }
            Column(
                modifier = Modifier.weight(1f).padding(horizontal = 4.dp),
                verticalArrangement = Arrangement.spacedBy(4.dp),
            ) {
                Text(
                    "${position + 1}. ${task.title}",
                    style = MaterialTheme.typography.titleMedium,
                    maxLines = 2,
                    overflow = TextOverflow.Ellipsis,
                )
                TaskMeta(task)
            }
            if (busy) {
                Box(Modifier.size(48.dp), contentAlignment = Alignment.Center) {
                    CircularProgressIndicator(Modifier.size(24.dp), strokeWidth = 2.dp)
                }
            } else {
                Column {
                    IconButton(onClick = onMoveUp, enabled = !isFirst) {
                        Icon(Icons.Filled.ArrowUpward, contentDescription = "Выше в очереди")
                    }
                    IconButton(onClick = onMoveDown, enabled = !isLast) {
                        Icon(Icons.Filled.ArrowDownward, contentDescription = "Ниже в очереди")
                    }
                }
                IconButton(onClick = onRemove) {
                    Icon(Icons.Filled.Remove, contentDescription = "Убрать из очереди")
                }
            }
        }
    }
}

@Composable
private fun TaskSummary(task: Task, modifier: Modifier = Modifier) {
    Column(modifier = modifier, verticalArrangement = Arrangement.spacedBy(4.dp)) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            if (task.pinned) {
                Icon(
                    Icons.Filled.PushPin,
                    contentDescription = "Закреплена",
                    modifier = Modifier.size(16.dp),
                    tint = MaterialTheme.colorScheme.primary,
                )
                Spacer(Modifier.width(4.dp))
            }
            Text(
                task.title,
                style = MaterialTheme.typography.titleMedium,
                maxLines = 2,
                overflow = TextOverflow.Ellipsis,
            )
        }
        TaskMeta(task)
        task.currentStage?.takeIf { it.isNotBlank() }?.let { stage ->
            Text(
                "→ $stage",
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.primary,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
        }
    }
}

/** Метки задачи: тип, проект, модель, приоритет. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun TaskMeta(task: Task) {
    FlowRow(
        horizontalArrangement = Arrangement.spacedBy(6.dp),
        verticalArrangement = Arrangement.spacedBy(4.dp),
    ) {
        task.taskTypeName?.takeIf { it.isNotBlank() }?.let { Tag(it) }
        task.workspacePath?.takeIf { it.isNotBlank() }?.let { path ->
            Tag(
                pathBaseName(path),
                container = MaterialTheme.colorScheme.tertiaryContainer,
                content = MaterialTheme.colorScheme.onTertiaryContainer,
            )
        }
        task.modelId?.takeIf { it.isNotBlank() }?.let { model ->
            Tag(
                model,
                container = MaterialTheme.colorScheme.surfaceContainerHighest,
                content = MaterialTheme.colorScheme.onSurfaceVariant,
            )
        }
        if (task.priority == TaskPriority.HIGH) {
            Tag(
                "Высокий приоритет",
                container = MaterialTheme.colorScheme.errorContainer,
                content = MaterialTheme.colorScheme.onErrorContainer,
            )
        }
    }
}

/** Фильтр по проекту: «Все проекты» или один из проектов. Пути сравниваются без учёта регистра. */
@Composable
private fun ProjectFilterRow(workspaces: List<Workspace>, selected: String?, onSelect: (String?) -> Unit) {
    val selectedKey = normalizeProjectPath(selected)
    LazyRow(
        modifier = Modifier.padding(vertical = 4.dp),
        contentPadding = PaddingValues(horizontal = 16.dp),
        horizontalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        item(key = "all") {
            FilterChip(
                selected = selectedKey == null,
                onClick = { onSelect(null) },
                label = { Text("Все проекты") },
            )
        }
        items(workspaces, key = { it.id }) { ws ->
            FilterChip(
                selected = selectedKey != null && selectedKey == normalizeProjectPath(ws.path),
                onClick = { onSelect(ws.path) },
                label = {
                    Text(
                        ws.name.ifBlank { pathBaseName(ws.path) },
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                },
            )
        }
    }
}

/**
 * Строка очереди, под центром которой оказался перетаскиваемый элемент.
 * Считаем по видимым строкам: вне экрана их границ не знаем.
 */
private fun dropTargetId(listState: LazyListState, queue: List<Task>, draggedId: Long, dragDy: Float): Long? {
    val infos = listState.layoutInfo.visibleItemsInfo
    val dragged = infos.firstOrNull { it.key == "q-$draggedId" } ?: return null
    val centerY = dragged.offset + dragged.size / 2f + dragDy
    val rows = queue.mapIndexedNotNull { index, task ->
        infos.firstOrNull { it.key == "q-${task.id}" }?.let { info ->
            DragRow(index = index, top = info.offset.toFloat(), bottom = (info.offset + info.size).toFloat())
        }
    }
    val targetIndex = dropTargetIndex(centerY, rows) ?: return null
    return queue.getOrNull(targetIndex)?.id?.takeIf { it != draggedId }
}
