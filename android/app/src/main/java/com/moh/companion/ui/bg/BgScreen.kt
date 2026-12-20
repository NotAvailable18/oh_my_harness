package com.moh.companion.ui.bg

import androidx.compose.foundation.clickable
import androidx.compose.foundation.background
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
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Refresh
import androidx.compose.material.icons.filled.Stop
import androidx.compose.material3.Card
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.ExperimentalMaterial3Api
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
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewmodel.compose.viewModel
import androidx.lifecycle.viewmodel.initializer
import androidx.lifecycle.viewmodel.viewModelFactory
import com.moh.companion.net.dto.BgJob
import com.moh.companion.ui.LocalAppContainer
import java.time.Duration
import java.time.Instant
import kotlinx.coroutines.delay

private val RunningColor = Color(0xFF3ECF8E)
private val DoneColor = Color(0xFF8B5CF6)
private val FailedColor = Color(0xFFFF5B6A)
private val StoppedColor = Color(0xFF9E9E9E)

private fun statusColor(status: String): Color = when (status) {
    "running" -> RunningColor
    "done" -> DoneColor
    "failed" -> FailedColor
    else -> StoppedColor
}

private fun stateLabel(job: BgJob): String = when (job.status) {
    "running" -> "исполняется"
    "done" -> "готово"
    "failed" -> "ошибка"
    "stopped" -> "остановлена"
    else -> job.status
}

/** «1:23» / «1:02:03» с момента запуска; пусто, если дату не разобрать. */
internal fun elapsed(startedAt: String?, now: Long): String {
    if (startedAt.isNullOrBlank()) return ""
    val t0 = runCatching { Instant.parse(startedAt) }.getOrNull() ?: return ""
    val s = maxOf(0, Duration.between(t0, Instant.ofEpochMilli(now)).seconds)
    val h = s / 3600
    val m = (s % 3600) / 60
    val sec = s % 60
    return if (h > 0) "%d:%02d:%02d".format(h, m, sec) else "%d:%02d".format(m, sec)
}

/** Раздел «Фоновые задачи»: долгие процессы, запущенные агентом (bg_exec). */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun BgScreen(onBack: () -> Unit) {
    val container = LocalAppContainer.current
    val vm: BgViewModel = viewModel(factory = viewModelFactory { initializer { BgViewModel(container) } })
    val state by vm.state.collectAsStateWithLifecycle()
    val snackbar = remember { SnackbarHostState() }

    // тик для живого времени исполняющихся задач
    LaunchedEffect(Unit) {
        while (true) {
            delay(1_000)
            tick.value = System.currentTimeMillis()
        }
    }
    LaunchedEffect(state.message) {
        val text = state.message ?: return@LaunchedEffect
        snackbar.showSnackbar(text)
        vm.consumeMessage()
    }

    val openJob = state.jobs.firstOrNull { it.id == state.openId }
    val err = state.error

    Scaffold(
        topBar = {
            TopAppBar(
                title = { Text("Фоновые задачи") },
                navigationIcon = {
                    IconButton(onClick = onBack) { Text("←") }
                },
                actions = {
                    IconButton(onClick = vm::refresh) {
                        Icon(Icons.Filled.Refresh, contentDescription = "Обновить")
                    }
                },
            )
        },
        snackbarHost = { SnackbarHost(snackbar) },
    ) { padding ->
        Box(Modifier.fillMaxSize().padding(padding)) {
            when {
                state.loading -> CircularProgressIndicator(Modifier.align(Alignment.Center))
                err != null && state.jobs.isEmpty() -> Text(
                    err,
                    Modifier.align(Alignment.Center).padding(24.dp),
                    color = MaterialTheme.colorScheme.error,
                )
                state.jobs.isEmpty() -> Text(
                    "Фоновых задач нет. Агент запускает их сам командой bg_exec — здесь можно посмотреть лог или остановить.",
                    Modifier.align(Alignment.Center).padding(24.dp),
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
                else -> LazyColumn(Modifier.fillMaxSize(), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    items(state.jobs, key = { it.id }) { job ->
                        BgCard(
                            job = job,
                            busy = job.id in state.busyIds,
                            onClick = { vm.toggleOpen(job.id) },
                            onStop = { vm.stop(job.id) },
                        )
                    }
                    item { Spacer(Modifier.size(12.dp)) }
                }
            }
        }
    }

    if (openJob != null) {
        ModalBottomSheet(onDismissRequest = vm::closeLog) {
            Column(Modifier.fillMaxWidth().padding(horizontal = 20.dp).padding(bottom = 28.dp)) {
                Text("Лог · ${openJob.id}", style = MaterialTheme.typography.titleMedium)
                Spacer(Modifier.size(4.dp))
                Text(
                    openJob.command,
                    fontFamily = FontFamily.Monospace,
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
                Text(
                    buildString {
                        append(stateLabel(openJob))
                        openJob.pid?.let { append(" · pid $it") }
                        openJob.exitCode?.let { append(" · код $it") }
                        openJob.logPath?.let { append("\n$it") }
                    },
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
                Spacer(Modifier.size(10.dp))
                if (state.logLoading && state.log == null) {
                    CircularProgressIndicator(Modifier.size(22.dp))
                } else {
                    Column(
                        Modifier
                            .fillMaxWidth()
                            .verticalScroll(rememberScrollState()),
                    ) {
                        SelectionContainer {
                            Text(
                                state.log ?: "—",
                                fontFamily = FontFamily.Monospace,
                                style = MaterialTheme.typography.bodySmall,
                            )
                        }
                    }
                }
                if (openJob.status == "running") {
                    Spacer(Modifier.size(12.dp))
                    IconButton(
                        onClick = { vm.stop(openJob.id) },
                        enabled = openJob.id !in state.busyIds,
                    ) {
                        Icon(Icons.Filled.Stop, contentDescription = "Остановить", tint = FailedColor)
                    }
                }
            }
        }
    }
}

@Composable
private fun BgCard(job: BgJob, busy: Boolean, onClick: () -> Unit, onStop: () -> Unit) {
    Card(Modifier.fillMaxWidth().padding(horizontal = 16.dp).clickable(onClick = onClick)) {
        Row(
            Modifier.fillMaxWidth().padding(12.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Box(
                Modifier.size(9.dp)
                    .background(statusColor(job.status), CircleShape),
            )
            Spacer(Modifier.width(10.dp))
            Column(Modifier.weight(1f)) {
                Text(
                    job.command,
                    maxLines = 2,
                    overflow = TextOverflow.Ellipsis,
                    fontFamily = FontFamily.Monospace,
                    style = MaterialTheme.typography.bodySmall,
                )
                val tail = if (job.status == "running") {
                    "исполняется · ${elapsed(job.startedAt, tick.value)}"
                } else {
                    buildString {
                        append(stateLabel(job))
                        job.exitCode?.let { append(" · код $it") }
                    }
                }
                Text(
                    tail,
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
            if (job.status == "running") {
                IconButton(onClick = onStop, enabled = !busy) {
                    Icon(Icons.Filled.Stop, contentDescription = "Остановить", tint = FailedColor)
                }
            }
        }
    }
}

/** Общий тик времени (обновляется раз в секунду из экрана). */
private val tick = mutableLongStateOf(System.currentTimeMillis())
