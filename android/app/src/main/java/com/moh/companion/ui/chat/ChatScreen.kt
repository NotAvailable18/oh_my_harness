package com.moh.companion.ui.chat

import android.Manifest
import android.content.pm.PackageManager
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.Assignment
import androidx.compose.material.icons.filled.Archive
import androidx.compose.material.icons.filled.ArrowDownward
import androidx.compose.material.icons.filled.Close
import androidx.compose.material.icons.filled.Compress
import androidx.compose.material.icons.filled.Delete
import androidx.compose.material.icons.filled.Description
import androidx.compose.material.icons.filled.Insights
import androidx.compose.material.icons.filled.Memory
import androidx.compose.material.icons.filled.Menu
import androidx.compose.material.icons.filled.MoreVert
import androidx.compose.material.icons.filled.SmartToy
import androidx.compose.material3.AssistChip
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.DrawerValue
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalDrawerSheet
import androidx.compose.material3.ModalNavigationDrawer
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Scaffold
import androidx.compose.material3.SmallFloatingActionButton
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TopAppBar
import androidx.compose.material3.rememberDrawerState
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Alignment
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.core.content.ContextCompat
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewmodel.compose.viewModel
import com.moh.companion.net.dto.Subagent
import com.moh.companion.ui.LocalAppContainer
import com.moh.companion.ui.nav.DeepLink
import com.moh.companion.ui.nav.DeepLinkBus
import com.moh.companion.ui.subagents.statusColor
import kotlinx.coroutines.launch

/** Действия меню открытой сессии («⋮» в шапке). */
enum class SessionAction(val label: String) {
    COMPACT("Сжать контекст"),
    CONTEXT("Отчёт по контексту"),
    PLAN("План сессии"),
    STATS("Статистика"),
    ARCHIVE("В архив"),
    DELETE("Удалить"),
}

/**
 * Вкладка «Чат»: список проектов и сессий в drawer, таймлайн хода, композер, метрики.
 * Переход из уведомления (DeepLink.Session / Question) открывает сессию и гасится через consume().
 */
@Composable
fun ChatScreen(onSubagents: (String?) -> Unit = {}) {
    val container = LocalAppContainer.current
    val vm: ChatViewModel = viewModel(factory = ChatViewModel.factory(container))
    val state by vm.state.collectAsStateWithLifecycle()
    val link by DeepLinkBus.pending.collectAsStateWithLifecycle()
    val drawer = rememberDrawerState(DrawerValue.Closed)
    val scope = rememberCoroutineScope()
    val listState = rememberLazyListState()

    LaunchedEffect(link) {
        when (val current = link) {
            is DeepLink.Session -> {
                vm.openLink(current.sessionId, current.workspaceId)
                DeepLinkBus.consume()
            }
            is DeepLink.Question -> {
                current.sessionId?.let { vm.openLink(it, null) }
                DeepLinkBus.consume()
            }
            else -> Unit
        }
    }
    LaunchedEffect(drawer.currentValue) {
        if (drawer.currentValue == DrawerValue.Open) vm.refreshGroups()
    }
    // пикеру раздумий и режиму микрофона нужны настройки
    LaunchedEffect(Unit) { vm.ensureSettings() }

    ModalNavigationDrawer(
        drawerState = drawer,
        drawerContent = {
            ModalDrawerSheet {
                ChatDrawer(
                    state = state,
                    onNewChat = { ws ->
                        vm.open(ws, null)
                        scope.launch { drawer.close() }
                    },
                    onOpen = { ws, meta ->
                        vm.open(ws, meta.id)
                        scope.launch { drawer.close() }
                    },
                    onMore = { ws, meta -> vm.showSheet(ChatSheet.SessionActions(ws.id, meta)) },
                    onArchive = { ws -> vm.openArchived(ws.id) },
                    onRetry = { vm.refreshGroups() },
                )
            }
        },
    ) {
        ChatScaffold(
            state = state,
            vm = vm,
            listState = listState,
            onMenu = { scope.launch { drawer.open() } },
            onSubagents = onSubagents,
        )
    }
    ChatSheetHost(state, vm)
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun ChatScaffold(
    state: ChatUiState,
    vm: ChatViewModel,
    listState: androidx.compose.foundation.lazy.LazyListState,
    onMenu: () -> Unit,
    onSubagents: (String?) -> Unit,
) {
    val pickers = rememberAttachmentPickers { result ->
        when (result) {
            is AttachmentResult.Ok -> vm.addAttachment(result.attachment)
            is AttachmentResult.Failed -> vm.postError(result.message)
        }
    }
    // микрофон: разрешение RECORD_AUDIO запрашивает UI, запись — в ViewModel
    val context = LocalContext.current
    val micLauncher = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { granted ->
        if (granted) vm.startRecording() else vm.reportMicDenied()
    }
    val picker = remember(state.settingsRaw, state.settings, state.meta, state.draftModel) {
        vm.reasoningPicker()
    }
    val hasSession = state.workspace != null && (state.sid != null || state.draft)
    val rows = remember(state.timeline, state.live, state.running) {
        ChatLogic.buildRows(state.timeline, state.live, state.running)
    }
    // Авто-фоллов («прилипание» к низу): пока пользователь у дна ленты, хвост держится у края
    // вьюпорта. Скролл вверх «отлипляет», возврат вниз — снова прилипает.
    val scope = rememberCoroutineScope()
    val stick = remember { mutableStateOf(true) }
    val bottomPadPx = with(LocalDensity.current) { 96.dp.toPx() }

    // Отслеживаем конец скролла: у дна — stick=true, иначе false.
    LaunchedEffect(listState) {
        snapshotFlow { listState.isScrollInProgress }.collect { scrolling ->
            if (scrolling) return@collect
            val info = listState.layoutInfo
            if (info.totalItemsCount == 0) return@collect
            val last = info.visibleItemsInfo.lastOrNull()
            val atBottom = last != null &&
                last.index == info.totalItemsCount - 1 &&
                last.offset + last.size <= info.viewportEndOffset + bottomPadPx
            stick.value = atBottom
        }
    }

    // Фолловер: пока stick, хвост ленты прижат к низу — в том числе когда дельта ответа
    // растёт внутри последней карточки (размер списка при этом не меняется).
    // высота клавиатуры: rootWindowInsets обновляется при смене инсетов
    val imeBottom = LocalView.current.rootWindowInsets
        ?.let { androidx.core.view.WindowInsetsCompat.toWindowInsetsCompat(it) }
        ?.getInsets(androidx.core.view.WindowInsetsCompat.Type.ime())?.bottom ?: 0
    LaunchedEffect(stick.value) {
        if (!stick.value) return@LaunchedEffect
        val ime = imeBottom
        snapshotFlow {
            val info = listState.layoutInfo
            if (info.totalItemsCount == 0) return@snapshotFlow 0
            val last = info.visibleItemsInfo.lastOrNull()
            if (last == null || last.index < info.totalItemsCount - 1) {
                -1 // хвост вне экрана (например, открыли старую сессию)
            } else {
                (last.offset + last.size) - info.viewportEndOffset
            }
        }.collect { delta ->
            // пока клавиатура открыта, вьюпорт сжимается — автоподкрутка только дёргает ленту
            if (imeBottom > 0) return@collect
            if (!stick.value || listState.isScrollInProgress) return@collect
            if (delta < 0) {
                val total = listState.layoutInfo.totalItemsCount
                if (total > 0) listState.scrollToItem(total - 1)
            } else if (delta > 0) {
                // хвост виден, но торчит ниже края — дотягиваем ленту
                listState.scroll { scrollBy(delta.toFloat()) }
            }
        }
    }

    // Смена сессии: сбрасываем прилипание и встаём к низу ленты.
    LaunchedEffect(state.sid) {
        if (state.sid != null) stick.value = true
    }

    Scaffold(
        topBar = {
            Column {
                ChatTopBar(
                    state = state,
                    onMenu = onMenu,
                    onModel = { vm.openModel() },
                    onProfile = { vm.openProfile() },
                    onAction = { action ->
                        when (action) {
                            SessionAction.COMPACT -> vm.compactNow()
                            SessionAction.CONTEXT -> vm.openContext()
                            SessionAction.PLAN -> vm.openPlan()
                            SessionAction.STATS -> vm.openMetric(MetricTile.SESSION)
                            SessionAction.ARCHIVE -> vm.archiveCurrent()
                            SessionAction.DELETE -> vm.askDeleteCurrent()
                        }
                    },
                )
                if (state.subagents.isNotEmpty()) {
                    SubagentStrip(
                        subagents = state.subagents,
                        onClick = { onSubagents(state.workspace?.id) },
                    )
                }
            }
        },
        bottomBar = {
            // нижняя панель: композер сразу над клавиатурой, метрики под ним —
            // всё вместе встаёт над клавиатурой штатными инсетами Scaffold
            Column(
                Modifier
                    .fillMaxWidth()
                    .background(MaterialTheme.colorScheme.surface),
            ) {
                if (hasSession) {
                    ChatComposer(
                        input = state.input,
                        onInputChange = { vm.setInput(it) },
                        attachments = state.attachments,
                        onRemoveAttachment = { vm.removeAttachment(it) },
                        running = state.running,
                        enabled = state.sid != null || state.draft,
                        // отправка своего сообщения — всегда встаём к низу ленты
                        onSend = {
                            stick.value = true
                            vm.send()
                        },
                        onStop = { vm.stop() },
                        pickers = pickers,
                        teamWorkOn = state.teamWorkOn,
                        onToggleTeamWork = { vm.toggleTeamWork() },
                        reasoning = ComposerReasoning(
                            enabled = picker.enabled,
                            boltOn = picker.boltOn,
                            brainOn = picker.brainOn,
                            selected = picker.selected,
                            levels = picker.levels,
                            note = picker.note,
                        ),
                        onReasoningLevel = { vm.setReasoningLevel(it) },
                        onReasoningEnabled = { vm.setReasoningEnabled(it) },
                        recording = state.recording,
                        recordSeconds = state.recordSeconds,
                        onMic = {
                            if (state.recording) {
                                vm.stopRecording()
                            } else {
                                val granted = ContextCompat.checkSelfPermission(
                                    context,
                                    Manifest.permission.RECORD_AUDIO,
                                ) == PackageManager.PERMISSION_GRANTED
                                if (granted) vm.startRecording() else micLauncher.launch(Manifest.permission.RECORD_AUDIO)
                            }
                        },
                        queue = state.queue,
                        onRemoveQueued = { vm.removeQueued(it) },
                        onSendNow = { vm.sendNow(it) },
                    )
                }
                val metrics = state.metrics
                if (hasSession && state.sid != null && metrics != null && metrics.turns > 0) {
                    ChatMetricsBar(
                        metrics = metrics,
                        report = state.report,
                        running = state.running,
                        liveRate = state.live.rate,
                        onTile = { vm.openMetric(it) },
                    )
                }
            }
        },
    ) { padding ->
        Column(Modifier.fillMaxSize().padding(padding)) {
            state.error?.let { ErrorBanner(it, onDismiss = { vm.dismissError() }) }
            when {
                state.workspace == null -> CenteredHint(
                    title = "Проект не выбран",
                    text = "Добавьте проект в разделе «Ещё» → «Проекты».",
                )
                state.sid == null && !state.draft -> SelectChatHint(
                    onOpenList = onMenu,
                    onNewChat = { vm.open(state.workspace, null) },
                )
                state.timelineLoading && state.timeline.isEmpty() -> Box(
                    Modifier.fillMaxSize(),
                    contentAlignment = Alignment.Center,
                ) {
                    CircularProgressIndicator()
                }
                rows.isEmpty() -> CenteredHint(
                    title = "Новый чат",
                    text = "Напишите первое сообщение: сессия создастся вместе с ним.",
                )
                else -> Box(Modifier.weight(1f)) {
                    ChatTimeline(
                        rows = rows,
                        listState = listState,
                        onAnswer = { callId, answers -> vm.answerQuestion(callId, answers) },
                        modifier = Modifier.fillMaxSize(),
                    )
                    // кнопка «к последнему»: появляется, когда пользователь отлип от дна
                    if (!stick.value && rows.isNotEmpty()) {
                        SmallFloatingActionButton(
                            onClick = {
                                stick.value = true
                                scope.launch {
                                    val total = listState.layoutInfo.totalItemsCount
                                    if (total > 0) listState.animateScrollToItem(total - 1)
                                }
                            },
                            shape = CircleShape,
                            containerColor = MaterialTheme.colorScheme.primaryContainer,
                            contentColor = MaterialTheme.colorScheme.onPrimaryContainer,
                            modifier = Modifier
                                .align(Alignment.BottomEnd)
                                .padding(16.dp),
                        ) {
                            Icon(Icons.Filled.ArrowDownward, contentDescription = "К последнему сообщению")
                        }
                    }
                }
            }
        }
    }
}

/** Полоска субагентов сессии (паритет с десктопом): чипы с индикатором статуса под шапкой чата. */
@Composable
private fun SubagentStrip(
    subagents: List<Subagent>,
    onClick: () -> Unit,
) {
    Surface(
        color = MaterialTheme.colorScheme.surfaceContainerLow,
        modifier = Modifier
            .fillMaxWidth()
            .clickable(onClick = onClick),
    ) {
        Row(
            Modifier.padding(horizontal = 12.dp, vertical = 6.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Icon(
                Icons.Filled.SmartToy,
                contentDescription = null,
                tint = MaterialTheme.colorScheme.onSurfaceVariant,
                modifier = Modifier.size(18.dp),
            )
            Spacer(Modifier.width(8.dp))
            Text(
                "Субагенты",
                style = MaterialTheme.typography.labelMedium,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
            Spacer(Modifier.width(8.dp))
            Row(
                Modifier
                    .weight(1f)
                    .horizontalScroll(rememberScrollState()),
                horizontalArrangement = Arrangement.spacedBy(6.dp),
            ) {
                subagents.forEach { agent ->
                    AssistChip(
                        onClick = onClick,
                        label = {
                            Text(
                                text = agent.name.ifBlank { agent.task.ifBlank { "субагент" } },
                                style = MaterialTheme.typography.labelSmall,
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis,
                            )
                        },
                        leadingIcon = {
                            Box(
                                Modifier
                                    .size(8.dp)
                                    .clip(CircleShape)
                                    .background(statusColor(agent.status)),
                            )
                        },
                    )
                }
            }
        }
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun ChatTopBar(
    state: ChatUiState,
    onMenu: () -> Unit,
    onModel: () -> Unit,
    onProfile: () -> Unit,
    onAction: (SessionAction) -> Unit,
) {
    val title = state.meta?.title?.takeIf { it.isNotBlank() }
        ?: if (state.sid != null || state.draft) "Новый чат" else "Чат"
    val messages = state.meta?.messages ?: 0L
    val showProfile = state.workspace != null && (state.sid == null || messages == 0L)
    val profileLabel = state.draftProfile ?: state.meta?.profile ?: "профиль"
    var menuOpen by remember { mutableStateOf(false) }

    TopAppBar(
        title = {
            Column {
                Text(
                    text = title,
                    style = MaterialTheme.typography.titleMedium,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
                state.workspace?.let { ws ->
                    Text(
                        text = ws.name.ifBlank { ws.path },
                        style = MaterialTheme.typography.bodySmall,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                }
            }
        },
        navigationIcon = {
            IconButton(onClick = onMenu) {
                Icon(Icons.Filled.Menu, contentDescription = "Список чатов")
            }
        },
        actions = {
            if (showProfile) {
                AssistChip(
                    onClick = onProfile,
                    label = { Text(profileLabel, maxLines = 1, overflow = TextOverflow.Ellipsis) },
                )
                Spacer(Modifier.width(4.dp))
            }
            if (state.workspace != null) {
                IconButton(onClick = onModel) {
                    Icon(Icons.Filled.Memory, contentDescription = "Модель чата")
                }
            }
            Box {
                IconButton(onClick = { menuOpen = true }, enabled = state.workspace != null) {
                    Icon(Icons.Filled.MoreVert, contentDescription = "Меню сессии")
                }
                DropdownMenu(expanded = menuOpen, onDismissRequest = { menuOpen = false }) {
                    SessionAction.entries.forEach { action ->
                        DropdownMenuItem(
                            text = { Text(action.label) },
                            leadingIcon = { Icon(actionIcon(action), contentDescription = null) },
                            enabled = state.sid != null && !(action == SessionAction.COMPACT && state.compacting),
                            onClick = {
                                menuOpen = false
                                onAction(action)
                            },
                        )
                    }
                }
            }
        },
    )
}

private fun actionIcon(action: SessionAction) = when (action) {
    SessionAction.COMPACT -> Icons.Filled.Compress
    SessionAction.CONTEXT -> Icons.Filled.Description
    SessionAction.PLAN -> Icons.AutoMirrored.Filled.Assignment
    SessionAction.STATS -> Icons.Filled.Insights
    SessionAction.ARCHIVE -> Icons.Filled.Archive
    SessionAction.DELETE -> Icons.Filled.Delete
}

@Composable
private fun ErrorBanner(message: String, onDismiss: () -> Unit) {
    Surface(color = MaterialTheme.colorScheme.errorContainer, modifier = Modifier.fillMaxWidth()) {
        Row(
            Modifier.padding(start = 16.dp, end = 4.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Text(
                text = message,
                style = MaterialTheme.typography.bodyMedium,
                color = MaterialTheme.colorScheme.onErrorContainer,
                modifier = Modifier.weight(1f).padding(vertical = 8.dp),
            )
            IconButton(onClick = onDismiss) {
                Icon(Icons.Filled.Close, contentDescription = "Скрыть сообщение об ошибке")
            }
        }
    }
}

@Composable
private fun CenteredHint(title: String, text: String) {
    Column(
        modifier = Modifier.fillMaxSize().padding(24.dp),
        verticalArrangement = Arrangement.Center,
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        Text(title, style = MaterialTheme.typography.titleMedium)
        Spacer(Modifier.size(8.dp))
        Text(
            text,
            style = MaterialTheme.typography.bodyMedium,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
            textAlign = TextAlign.Center,
        )
    }
}

@Composable
private fun SelectChatHint(onOpenList: () -> Unit, onNewChat: () -> Unit) {
    Column(
        modifier = Modifier.fillMaxSize().padding(24.dp),
        verticalArrangement = Arrangement.Center,
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        Text("Выберите чат", style = MaterialTheme.typography.titleMedium)
        Spacer(Modifier.size(8.dp))
        Text(
            "Откройте список проектов или начните новый чат.",
            style = MaterialTheme.typography.bodyMedium,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
            textAlign = TextAlign.Center,
        )
        Spacer(Modifier.size(16.dp))
        OutlinedButton(onClick = onOpenList, modifier = Modifier.heightIn(min = 48.dp)) { Text("Список чатов") }
        Spacer(Modifier.size(8.dp))
        OutlinedButton(onClick = onNewChat, modifier = Modifier.heightIn(min = 48.dp)) { Text("Новый чат") }
    }
}
