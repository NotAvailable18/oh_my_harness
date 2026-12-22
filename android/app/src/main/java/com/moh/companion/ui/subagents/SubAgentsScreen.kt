package com.moh.companion.ui.subagents

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Refresh
import androidx.compose.material.icons.filled.Stop
import androidx.compose.material3.Card
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.FilterChip
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Scaffold
import androidx.compose.material3.SnackbarHost
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.Text
import androidx.compose.material3.TopAppBar
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewmodel.compose.viewModel
import androidx.lifecycle.viewmodel.initializer
import androidx.lifecycle.viewmodel.viewModelFactory
import com.moh.companion.net.dto.Subagent
import com.moh.companion.net.dto.SubagentLine
import com.moh.companion.ui.LocalAppContainer

private val RunningColor = Color(0xFF3ECF8E)
private val DoneColor = Color(0xFF8B5CF6)
private val FailedColor = Color(0xFFFF5B6A)
private val StoppedColor = Color(0xFF9E9E9E)

internal fun statusColor(status: String): Color = when (status) {
    "running" -> RunningColor
    "done" -> DoneColor
    "failed" -> FailedColor
    else -> StoppedColor
}

private fun statusLabel(status: String): String = when (status) {
    "running" -> "выполняется"
    "done" -> "готово"
    "failed" -> "ошибка"
    "stopped" -> "остановлен"
    else -> status
}

/** Раздел «Суб-агенты»: делегаты проекта (командная работа), чат и остановка. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun SubAgentsScreen(onBack: () -> Unit, workspaceId: String? = null) {
    val container = LocalAppContainer.current
    val vm: SubAgentsViewModel = viewModel(factory = viewModelFactory { initializer { SubAgentsViewModel(container) } })
    val state by vm.state.collectAsStateWithLifecycle()
    val snackbar = remember { SnackbarHostState() }

    // Переход с полоски чата: открыть проект, которому принадлежит сессия.
    LaunchedEffect(workspaceId) {
        workspaceId?.let { vm.selectWorkspace(it) }
    }

    LaunchedEffect(state.message) {
        val text = state.message ?: return@LaunchedEffect
        snackbar.showSnackbar(text)
        vm.consumeMessage()
    }

    val openAgent = state.agents.firstOrNull { it.id == state.openId }
    val err = state.error

    Scaffold(
        topBar = {
            TopAppBar(
                title = { Text("Суб-агенты") },
                navigationIcon = { IconButton(onClick = onBack) { Text("←") } },
                actions = {
                    IconButton(onClick = vm::refresh) {
                        Icon(Icons.Filled.Refresh, contentDescription = "Обновить")
                    }
                },
            )
        },
        snackbarHost = { SnackbarHost(snackbar) },
    ) { padding ->
        Column(Modifier.fillMaxSize().padding(padding)) {
            if (state.workspaces.isNotEmpty()) {
                LazyRow(
                    // Сам прокручивается; horizontalScroll сверху давал бесконечные
                    // ограничения и ронял экран при непустом списке проектов.
                    Modifier.fillMaxWidth().padding(horizontal = 12.dp),
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    items(state.workspaces, key = { it.id }) { ws ->
                        FilterChip(
                            selected = ws.id == state.workspaceId,
                            onClick = { vm.selectWorkspace(ws.id) },
                            label = { Text(ws.name.ifBlank { ws.path }) },
                        )
                    }
                }
                Spacer(Modifier.size(8.dp))
            }

            Box(Modifier.fillMaxSize()) {
                when {
                    state.loading -> CircularProgressIndicator(Modifier.align(Alignment.Center))
                    err != null && state.agents.isEmpty() -> Text(
                        err,
                        Modifier.align(Alignment.Center).padding(24.dp),
                        color = MaterialTheme.colorScheme.error,
                    )
                    state.agents.isEmpty() -> Text(
                        "Суб-агентов нет. Включите «Командная работа» в чате — модель сама делегирует задачи.",
                        Modifier.align(Alignment.Center).padding(24.dp),
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                    else -> LazyColumn(
                        Modifier.fillMaxSize().padding(horizontal = 4.dp),
                        verticalArrangement = Arrangement.spacedBy(8.dp),
                    ) {
                        items(state.agents, key = { it.id }) { agent ->
                            AgentCard(
                                agent = agent,
                                busy = agent.id in state.busyIds,
                                onClick = { vm.toggleChat(agent.id) },
                                onStop = { vm.stop(agent.id) },
                            )
                        }
                        item { Spacer(Modifier.size(12.dp)) }
                    }
                }
            }
        }
    }

    if (openAgent != null) {
        ModalBottomSheet(onDismissRequest = { vm.toggleChat(openAgent.id) }) {
            Column(Modifier.fillMaxWidth().padding(horizontal = 20.dp).padding(bottom = 28.dp)) {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Box(Modifier.size(9.dp).background(statusColor(openAgent.status), CircleShape))
                    Spacer(Modifier.width(8.dp))
                    Text(openAgent.name.ifBlank { openAgent.id }, style = MaterialTheme.typography.titleMedium)
                }
                Text(
                    openAgent.task,
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    modifier = Modifier.padding(top = 4.dp),
                )
                Spacer(Modifier.size(10.dp))
                if (state.chatLoading && state.chat == null) {
                    CircularProgressIndicator(Modifier.size(22.dp))
                } else {
                    val chat = state.chat
                    Column(Modifier.fillMaxWidth().verticalScroll(rememberScrollState())) {
                        for (line in chat?.lines ?: emptyList()) {
                            LineView(line)
                        }
                        if (chat != null && chat.lines.isEmpty()) {
                            Text("Чат пуст", color = MaterialTheme.colorScheme.onSurfaceVariant)
                        }
                    }
                }
                if (openAgent.status == "running") {
                    Spacer(Modifier.size(12.dp))
                    IconButton(
                        onClick = { vm.stop(openAgent.id) },
                        enabled = openAgent.id !in state.busyIds,
                    ) {
                        Icon(Icons.Filled.Stop, contentDescription = "Остановить", tint = FailedColor)
                    }
                }
            }
        }
    }
}

@Composable
private fun AgentCard(agent: Subagent, busy: Boolean, onClick: () -> Unit, onStop: () -> Unit) {
    Card(Modifier.fillMaxWidth().padding(horizontal = 12.dp).clickable(onClick = onClick)) {
        Row(Modifier.fillMaxWidth().padding(12.dp), verticalAlignment = Alignment.CenterVertically) {
            Box(Modifier.size(9.dp).background(statusColor(agent.status), CircleShape))
            Spacer(Modifier.width(10.dp))
            Column(Modifier.weight(1f)) {
                Text(
                    agent.name.ifBlank { agent.id },
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                    style = MaterialTheme.typography.titleSmall,
                )
                Text(
                    agent.task,
                    maxLines = 2,
                    overflow = TextOverflow.Ellipsis,
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
                Text(
                    buildString {
                        append(statusLabel(agent.status))
                        append(" · раундов ${agent.rounds}")
                        append(" · ${(agent.promptTokens + agent.completionTokens)} ток")
                    },
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
                agent.result?.takeIf { it.isNotBlank() }?.let {
                    Text(
                        it,
                        maxLines = 2,
                        overflow = TextOverflow.Ellipsis,
                        style = MaterialTheme.typography.bodySmall,
                        color = RunningColor,
                    )
                }
                agent.error?.takeIf { it.isNotBlank() }?.let {
                    Text(
                        it,
                        maxLines = 2,
                        overflow = TextOverflow.Ellipsis,
                        style = MaterialTheme.typography.bodySmall,
                        color = FailedColor,
                    )
                }
            }
            if (agent.status == "running") {
                IconButton(onClick = onStop, enabled = !busy) {
                    Icon(Icons.Filled.Stop, contentDescription = "Остановить", tint = FailedColor)
                }
            }
        }
    }
}

/** Строка чата делегата: реплика, вызов инструмента или заголовок среза. */
@Composable
private fun LineView(line: SubagentLine) {
    val muted = MaterialTheme.colorScheme.onSurfaceVariant
    val accent = MaterialTheme.colorScheme.primary
    when (line.kind) {
        "head" -> Text(
            line.text,
            style = MaterialTheme.typography.labelMedium,
            color = muted,
            modifier = Modifier.padding(top = 8.dp, bottom = 2.dp),
        )
        "toolcall" -> Text(
            "🔧 ${line.name ?: "инструмент"} ${if (line.ok == false) "✗" else "✓"}",
            style = MaterialTheme.typography.bodySmall,
            color = if (line.ok == false) FailedColor else accent,
            modifier = Modifier.padding(top = 4.dp),
        )
        "tool" -> Text(
            line.text,
            style = MaterialTheme.typography.bodySmall,
            color = muted,
            modifier = Modifier.padding(start = 10.dp),
            maxLines = 6,
            overflow = TextOverflow.Ellipsis,
        )
        "user" -> Text(
            line.text,
            style = MaterialTheme.typography.bodySmall,
            modifier = Modifier.padding(top = 6.dp),
        )
        else -> Text(
            line.text,
            style = MaterialTheme.typography.bodySmall,
            modifier = Modifier.padding(top = 2.dp),
        )
    }
}
