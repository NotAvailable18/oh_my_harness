package com.moh.companion.ui.chat

import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Archive
import androidx.compose.material.icons.filled.Check
import androidx.compose.material.icons.filled.CheckCircle
import androidx.compose.material.icons.filled.Delete
import androidx.compose.material.icons.filled.PlayArrow
import androidx.compose.material.icons.filled.RadioButtonUnchecked
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.FilterChip
import androidx.compose.material3.Icon
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.moh.companion.data.PlanStep
import com.moh.companion.net.dto.ContextReport
import com.moh.companion.net.dto.Profile
import com.moh.companion.net.dto.SessionMetrics
import java.time.Instant
import java.time.ZoneId
import java.util.Locale

/** Показывает открытый лист или диалог чата. Один лист за раз: состояние в [ChatUiState.sheet]. */
@Composable
fun ChatSheetHost(state: ChatUiState, vm: ChatViewModel) {
    val sheet = state.sheet ?: return
    val dismiss: () -> Unit = { vm.showSheet(null) }
    when (sheet) {
        ChatSheet.Model -> ModelSheet(state, vm, dismiss)
        ChatSheet.Profile -> ProfileSheet(state, vm, dismiss)
        is ChatSheet.Metric -> MetricSheet(sheet.tile, state, vm, dismiss)
        ChatSheet.Context -> ContextSheet(state, vm, dismiss)
        ChatSheet.Plan -> PlanSheet(state, dismiss)
        is ChatSheet.SessionActions -> SessionActionsSheet(sheet, vm, dismiss)
        is ChatSheet.ConfirmDelete -> ConfirmDeleteDialog(sheet, vm, dismiss)
        is ChatSheet.Archived -> ArchivedSheet(sheet, state, vm, dismiss)
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun SheetScaffold(title: String, onDismiss: () -> Unit, content: @Composable () -> Unit) {
    val sheetState = rememberModalBottomSheetState()
    ModalBottomSheet(onDismissRequest = onDismiss, sheetState = sheetState) {
        Column(
            Modifier
                .fillMaxWidth()
                .verticalScroll(rememberScrollState())
                .padding(horizontal = 16.dp)
                .padding(bottom = 24.dp),
            verticalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            Text(title, style = MaterialTheme.typography.titleLarge)
            content()
        }
    }
}

@Composable
private fun ModelSheet(state: ChatUiState, vm: ChatViewModel, onDismiss: () -> Unit) {
    LaunchedEffect(Unit) {
        if (state.settings == null) vm.loadSettings()
    }
    var chosen by rememberSaveable { mutableStateOf<String?>(null) }
    val settings = state.settings
    val currentModel = state.meta?.model ?: state.draftModel?.modelId
    SheetScaffold("Модель чата", onDismiss) {
        if (settings == null) {
            if (state.settingsLoading) {
                CircularProgressIndicator(Modifier.size(28.dp))
            }
        } else {
            val selectedId = chosen ?: settings.activeProvider
            val provider = settings.providers.firstOrNull { it.id == selectedId }
            Row(Modifier.fillMaxWidth().horizontalScroll(rememberScrollState())) {
                settings.providers.forEach { p ->
                    FilterChip(
                        selected = p.id == selectedId,
                        onClick = { chosen = p.id },
                        label = { Text(p.name.ifBlank { p.id }) },
                    )
                    Spacer(Modifier.width(6.dp))
                }
            }
            val models = provider?.models.orEmpty()
            if (models.isEmpty()) {
                Text(
                    "У провайдера нет моделей. Обновите список.",
                    style = MaterialTheme.typography.bodyMedium,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
            models.forEach { m ->
                val isCurrent = m.id == currentModel
                Row(
                    Modifier
                        .fillMaxWidth()
                        .heightIn(min = 48.dp)
                        .clickable(role = Role.Button) { vm.pickModel(selectedId, m.id) }
                        .padding(vertical = 4.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Column(Modifier.weight(1f)) {
                        Text(
                            text = (m.display ?: m.id) + if (m.images == true) " · изображения" else "",
                            style = MaterialTheme.typography.bodyLarge,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                        )
                        val context = m.context
                        if (context != null && context > 0) {
                            Text(
                                "${context / 1000}k контекст",
                                style = MaterialTheme.typography.bodySmall,
                                color = MaterialTheme.colorScheme.onSurfaceVariant,
                            )
                        }
                    }
                    if (isCurrent) Icon(Icons.Filled.Check, contentDescription = "Текущая модель")
                }
            }
            OutlinedButton(
                onClick = { vm.fetchModels(selectedId) },
                enabled = !state.settingsLoading,
                modifier = Modifier.heightIn(min = 48.dp),
            ) { Text("Обновить модели") }
        }
        state.settingsError?.let { Text(it, color = MaterialTheme.colorScheme.error) }
    }
}

@Composable
private fun ProfileSheet(state: ChatUiState, vm: ChatViewModel, onDismiss: () -> Unit) {
    LaunchedEffect(Unit) {
        if (state.profiles.isEmpty()) vm.loadProfiles()
    }
    val current = state.meta?.profile ?: state.draftProfile
    val hasMessages = (state.meta?.messages ?: 0L) > 0L
    SheetScaffold("Профиль чата", onDismiss) {
        if (state.profilesLoading && state.profiles.isEmpty()) {
            CircularProgressIndicator(Modifier.size(28.dp))
        }
        state.profilesError?.let { Text(it, color = MaterialTheme.colorScheme.error) }
        state.profiles.forEach { p -> ProfileRow(p, selected = p.id == current, onClick = { vm.pickProfile(p.id) }) }
        if (hasMessages) {
            Text(
                "В чате уже есть сообщения: профиль менять нельзя.",
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
        }
    }
}

@Composable
private fun ProfileRow(profile: Profile, selected: Boolean, onClick: () -> Unit) {
    Row(
        Modifier
            .fillMaxWidth()
            .heightIn(min = 48.dp)
            .clickable(role = Role.Button, onClick = onClick)
            .padding(vertical = 4.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Column(Modifier.weight(1f)) {
            Text(profile.name.ifBlank { profile.id }, style = MaterialTheme.typography.bodyLarge)
            if (profile.description.isNotBlank()) {
                Text(
                    profile.description,
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    maxLines = 2,
                    overflow = TextOverflow.Ellipsis,
                )
            }
        }
        if (selected) Icon(Icons.Filled.Check, contentDescription = "Выбран")
    }
}

@Composable
private fun MetricSheet(tile: MetricTile, state: ChatUiState, vm: ChatViewModel, onDismiss: () -> Unit) {
    val title = when (tile) {
        MetricTile.CONTEXT -> "Контекст запроса"
        MetricTile.TOKENS -> "Токены"
        MetricTile.RATE -> "Скорость"
        MetricTile.SESSION -> "Статистика сессии"
    }
    SheetScaffold(title, onDismiss) {
        val metrics = state.metrics
        if (metrics == null) {
            Text("Статистика пока недоступна.", color = MaterialTheme.colorScheme.onSurfaceVariant)
        } else {
            when (tile) {
                MetricTile.CONTEXT -> ContextContent(metrics, state.report, state.compacting, vm)
                MetricTile.TOKENS -> TokensContent(metrics)
                MetricTile.RATE -> RateContent(metrics, state.running, state.live.rate)
                MetricTile.SESSION -> SessionContent(metrics, state.report)
            }
        }
    }
}

@Composable
private fun ContextSheet(state: ChatUiState, vm: ChatViewModel, onDismiss: () -> Unit) {
    SheetScaffold("Отчёт по контексту", onDismiss) {
        val metrics = state.metrics
        val report = state.report
        if (metrics == null && report == null) {
            Text("Отчёт пока недоступен.", color = MaterialTheme.colorScheme.onSurfaceVariant)
        } else {
            ContextContent(metrics ?: SessionMetrics(), report, state.compacting, vm)
        }
    }
}

@Composable
private fun ContextContent(metrics: SessionMetrics, report: ContextReport?, compacting: Boolean, vm: ChatViewModel) {
    val ctx = ChatLogic.contextStat(metrics, report)
    LinearProgressIndicator(progress = { ctx.percent / 100f }, modifier = Modifier.fillMaxWidth())
    KeyValue("Занято", "~${ChatFormat.tokens(ctx.used)} из ${ChatFormat.tokens(ctx.budget)}")
    if (report != null) {
        KeyValue("System prompt", "~${ChatFormat.tokens(report.system)}")
        KeyValue("Tool definitions", "~${ChatFormat.tokens(report.tools)}")
        KeyValue("Messages", "~${ChatFormat.tokens(report.messages)}")
        if (report.compacted) {
            KeyValue("из них конспект", "~${ChatFormat.tokens(report.summary)} · покрыто ${report.count}")
        }
        KeyValue("Модель", report.model.ifBlank { "—" })
    }
    val fromModel = (report?.budgetSource ?: metrics.budgetSource) == "model"
    KeyValue("Бюджет", if (fromModel) "из окна модели" else "из настройки")
    Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        TextButton(onClick = { vm.refreshMetrics() }, modifier = Modifier.heightIn(min = 48.dp)) {
            Text("Пересчитать")
        }
        OutlinedButton(
            onClick = { vm.compactNow() },
            enabled = !compacting,
            modifier = Modifier.heightIn(min = 48.dp),
        ) {
            Text(if (compacting) "Сжимаю…" else "Сжать сейчас")
        }
    }
}

@Composable
private fun TokensContent(metrics: SessionMetrics) {
    val total = metrics.promptTokens + metrics.completionTokens
    val cache = ChatLogic.cachePercent(metrics.promptTokens, metrics.cachedTokens)
    KeyValue("Uncached input", ChatFormat.tokens(maxOf(0L, metrics.promptTokens - metrics.cachedTokens)))
    KeyValue("Cached input", ChatFormat.tokens(metrics.cachedTokens))
    KeyValue("Output", ChatFormat.tokens(metrics.completionTokens))
    KeyValue("Всего", ChatFormat.tokens(total))
    KeyValue("Cache hit", "$cache%")
    if (metrics.estimated) {
        Text(
            "токены посчитаны по тексту истории (старая сессия)",
            style = MaterialTheme.typography.bodySmall,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
    }
}

@Composable
private fun RateContent(metrics: SessionMetrics, running: Boolean, liveRate: Double) {
    val last = metrics.lastTurn
    if (running && liveRate > 0.0) {
        KeyValue("Сейчас (оценка)", String.format(Locale.ROOT, "%.1f ток/с", liveRate))
    }
    KeyValue("Последний ход", ChatFormat.rate(last?.let { ChatLogic.turnRate(it) } ?: 0.0))
    if (last != null) {
        KeyValue("Первый токен (TTFT)", ChatFormat.duration(last.ttftMs).ifEmpty { "—" })
        KeyValue("Время хода", ChatFormat.duration(last.totalMs).ifEmpty { "—" })
        KeyValue("Раунды", last.rounds.toString())
        KeyValue("Вызовы инструментов", last.toolCalls.toString())
    }
    Text(
        "* — оценка по символам во время стрима; точные токены приходят в конце хода.",
        style = MaterialTheme.typography.bodySmall,
        color = MaterialTheme.colorScheme.onSurfaceVariant,
    )
}

@Composable
private fun SessionContent(metrics: SessionMetrics, report: ContextReport?) {
    KeyValue("Ходы", metrics.turns.toString())
    KeyValue("Шаги", metrics.steps.toString())
    KeyValue("Prompt токены", ChatFormat.tokens(metrics.promptTokens))
    KeyValue("Completion токены", ChatFormat.tokens(metrics.completionTokens))
    KeyValue("Время модели", ChatFormat.duration(metrics.llmMs).ifEmpty { "—" })
    KeyValue("Время инструментов", ChatFormat.duration(metrics.toolsMs).ifEmpty { "—" })
    KeyValue("Бюджет контекста", ChatFormat.tokens(ChatLogic.contextStat(metrics, report).budget))
}

@Composable
private fun KeyValue(key: String, value: String) {
    Row(Modifier.fillMaxWidth().padding(vertical = 2.dp), verticalAlignment = Alignment.CenterVertically) {
        Text(
            key,
            style = MaterialTheme.typography.bodyMedium,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
            modifier = Modifier.weight(1f),
        )
        Text(value, style = MaterialTheme.typography.bodyMedium)
    }
}

@Composable
private fun PlanSheet(state: ChatUiState, onDismiss: () -> Unit) {
    SheetScaffold("План сессии", onDismiss) {
        val plan = state.plan
        val error = plan.error
        val data = plan.plan
        when {
            plan.loading -> CircularProgressIndicator(Modifier.size(28.dp))
            error != null -> Text(error, color = MaterialTheme.colorScheme.error)
            data != null -> {
                Text(data.title, style = MaterialTheme.typography.titleMedium)
                data.steps.sortedBy { it.position }.forEach { step -> PlanStepRow(step) }
            }
            plan.loaded -> Text(
                "В этой сессии плана нет.",
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
        }
    }
}

@Composable
private fun PlanStepRow(step: PlanStep) {
    val done = step.status == "done" || step.status == "completed"
    val doing = step.status == "doing" || step.status == "in_progress" || step.status == "running"
    Row(Modifier.fillMaxWidth().padding(vertical = 4.dp), verticalAlignment = Alignment.Top) {
        Icon(
            when {
                done -> Icons.Filled.CheckCircle
                doing -> Icons.Filled.PlayArrow
                else -> Icons.Filled.RadioButtonUnchecked
            },
            contentDescription = when {
                done -> "Выполнено"
                doing -> "В работе"
                else -> "Не начато"
            },
            tint = if (done) MaterialTheme.colorScheme.tertiary else MaterialTheme.colorScheme.onSurfaceVariant,
        )
        Spacer(Modifier.width(10.dp))
        Column(Modifier.weight(1f)) {
            Text(step.title, style = MaterialTheme.typography.bodyLarge)
            val note = step.note
            if (!note.isNullOrBlank()) {
                Text(note, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
            }
        }
    }
}

@Composable
private fun SessionActionsSheet(sheet: ChatSheet.SessionActions, vm: ChatViewModel, onDismiss: () -> Unit) {
    val title = sheet.meta.title.ifBlank { "Новый чат" }
    SheetScaffold(title, onDismiss) {
        ActionRow(Icons.Filled.Archive, "В архив", danger = false) {
            vm.archiveSession(sheet.workspaceId, sheet.meta.id)
        }
        ActionRow(Icons.Filled.Delete, "Удалить", danger = true) {
            vm.askDelete(sheet.workspaceId, sheet.meta.id, title)
        }
    }
}

@Composable
private fun ActionRow(icon: ImageVector, text: String, danger: Boolean, onClick: () -> Unit) {
    val color = if (danger) MaterialTheme.colorScheme.error else MaterialTheme.colorScheme.onSurface
    Row(
        Modifier
            .fillMaxWidth()
            .heightIn(min = 48.dp)
            .clickable(role = Role.Button, onClick = onClick)
            .padding(vertical = 4.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Icon(icon, contentDescription = null, tint = color)
        Spacer(Modifier.width(12.dp))
        Text(text, style = MaterialTheme.typography.bodyLarge, color = color)
    }
}

@Composable
private fun ConfirmDeleteDialog(sheet: ChatSheet.ConfirmDelete, vm: ChatViewModel, onDismiss: () -> Unit) {
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text("Удалить сессию?") },
        text = { Text("Сессия «${sheet.title}» и её история будут удалены.") },
        confirmButton = {
            TextButton(
                onClick = { vm.deleteSession(sheet.workspaceId, sheet.sessionId) },
                modifier = Modifier.heightIn(min = 48.dp),
            ) {
                Text("Удалить", color = MaterialTheme.colorScheme.error)
            }
        },
        dismissButton = {
            TextButton(onClick = onDismiss, modifier = Modifier.heightIn(min = 48.dp)) { Text("Отмена") }
        },
    )
}

@Composable
private fun ArchivedSheet(sheet: ChatSheet.Archived, state: ChatUiState, vm: ChatViewModel, onDismiss: () -> Unit) {
    SheetScaffold("Архив чатов", onDismiss) {
        if (state.archivedLoading) {
            CircularProgressIndicator(Modifier.size(28.dp))
        } else if (state.archived.isEmpty()) {
            Text("В архиве пусто.", color = MaterialTheme.colorScheme.onSurfaceVariant)
        }
        state.archived.forEach { meta ->
            Row(
                Modifier.fillMaxWidth().heightIn(min = 56.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Column(Modifier.weight(1f)) {
                    Text(
                        meta.title.ifBlank { "Новый чат" },
                        style = MaterialTheme.typography.bodyLarge,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                    Text(
                        ChatFormat.sessionSubtitle(meta, Instant.now(), ZoneId.systemDefault()),
                        style = MaterialTheme.typography.bodySmall,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                }
                TextButton(
                    onClick = { vm.restoreSession(sheet.workspaceId, meta.id) },
                    modifier = Modifier.heightIn(min = 48.dp),
                ) { Text("Восстановить") }
            }
        }
    }
}
