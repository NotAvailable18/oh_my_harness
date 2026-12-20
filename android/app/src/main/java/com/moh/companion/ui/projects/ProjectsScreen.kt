package com.moh.companion.ui.projects

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material.icons.filled.Add
import androidx.compose.material.icons.filled.Archive
import androidx.compose.material.icons.filled.Delete
import androidx.compose.material.icons.filled.Refresh
import androidx.compose.material.icons.filled.Unarchive
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.ExtendedFloatingActionButton
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.ListItem
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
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
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewmodel.compose.viewModel
import androidx.lifecycle.viewmodel.initializer
import androidx.lifecycle.viewmodel.viewModelFactory
import com.moh.companion.ui.LocalAppContainer
import com.moh.companion.ui.tasks.CenteredProgress
import com.moh.companion.ui.tasks.EmptyHint
import com.moh.companion.ui.tasks.ErrorBanner
import com.moh.companion.ui.tasks.FullScreenError
import com.moh.companion.ui.tasks.formatTaskDate

/** Раздел «Проекты»: активные проекты, добавление по пути на ПК, архив, удаление из списка. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun ProjectsScreen(onBack: () -> Unit) {
    val container = LocalAppContainer.current
    val vm: ProjectsViewModel = viewModel(factory = viewModelFactory { initializer { ProjectsViewModel(container) } })
    val state by vm.state.collectAsStateWithLifecycle()
    val snackbar = remember { SnackbarHostState() }

    LaunchedEffect(state.message) {
        val text = state.message ?: return@LaunchedEffect
        snackbar.showSnackbar(text)
        vm.consumeMessage()
    }

    val error = state.error
    Scaffold(
        topBar = {
            TopAppBar(
                title = { Text("Проекты") },
                navigationIcon = {
                    IconButton(onClick = onBack) {
                        Icon(Icons.AutoMirrored.Filled.ArrowBack, contentDescription = "Назад")
                    }
                },
                actions = {
                    IconButton(onClick = vm::refresh) {
                        Icon(Icons.Filled.Refresh, contentDescription = "Обновить")
                    }
                },
            )
        },
        floatingActionButton = {
            if (state.tab == ProjectTab.ACTIVE) {
                ExtendedFloatingActionButton(
                    onClick = vm::openAdd,
                    icon = { Icon(Icons.Filled.Add, contentDescription = null) },
                    text = { Text("Добавить проект") },
                )
            }
        },
        snackbarHost = { SnackbarHost(snackbar) },
    ) { padding ->
        Column(Modifier.fillMaxSize().padding(padding)) {
            PrimaryTabRow(selectedTabIndex = state.tab.ordinal) {
                ProjectTab.entries.forEach { tab ->
                    val count = if (tab == ProjectTab.ACTIVE) state.workspaces.size else state.archives.size
                    Tab(
                        selected = state.tab == tab,
                        onClick = { vm.selectTab(tab) },
                        text = { Text("${tab.label} · $count", maxLines = 1, overflow = TextOverflow.Ellipsis) },
                    )
                }
            }
            when {
                state.loading -> CenteredProgress(Modifier.weight(1f))
                error != null && state.workspaces.isEmpty() && state.archives.isEmpty() -> FullScreenError(
                    text = error,
                    onRetry = vm::refresh,
                    modifier = Modifier.weight(1f),
                )
                else -> {
                    if (error != null) ErrorBanner(text = error, onRetry = vm::refresh)
                    if (state.tab == ProjectTab.ACTIVE) {
                        ActiveProjects(state = state, vm = vm, modifier = Modifier.weight(1f))
                    } else {
                        ArchivedProjects(state = state, vm = vm, modifier = Modifier.weight(1f))
                    }
                }
            }
        }
    }

    if (state.adding) {
        AddProjectDialog(
            saving = state.addSaving,
            error = state.addError,
            onAdd = vm::add,
            onDismiss = vm::closeAdd,
        )
    }

    state.confirmRemove?.let { ws ->
        AlertDialog(
            onDismissRequest = vm::cancelRemove,
            title = { Text("Удалить проект из списка?") },
            text = {
                Text(
                    "Проект «${projectTitle(ws)}» исчезнет из списка. Папка на диске ПК останется, " +
                        "сессии перейдут в архив данных.",
                )
            },
            confirmButton = {
                TextButton(onClick = vm::confirmRemove) { Text("Удалить") }
            },
            dismissButton = { TextButton(onClick = vm::cancelRemove) { Text("Отмена") } },
        )
    }
}

@Composable
private fun ActiveProjects(state: ProjectsUiState, vm: ProjectsViewModel, modifier: Modifier) {
    LazyColumn(
        modifier = modifier.fillMaxWidth(),
        contentPadding = PaddingValues(bottom = 96.dp),
    ) {
        if (state.workspaces.isEmpty()) {
            item(key = "empty-active") {
                EmptyHint("Проектов пока нет. Добавьте папку проекта по её пути на ПК.")
            }
        }
        items(state.workspaces, key = { it.id }) { ws ->
            val busy = ws.id in state.busyIds
            ListItem(
                leadingContent = {
                    Text(ws.icon?.takeIf { it.isNotBlank() } ?: "⧉", style = MaterialTheme.typography.titleLarge)
                },
                headlineContent = { Text(projectTitle(ws), maxLines = 1, overflow = TextOverflow.Ellipsis) },
                supportingContent = { Text(ws.path, maxLines = 2, overflow = TextOverflow.Ellipsis) },
                trailingContent = {
                    if (busy) {
                        CircularProgressIndicator(Modifier.size(24.dp), strokeWidth = 2.dp)
                    } else {
                        Row(verticalAlignment = Alignment.CenterVertically) {
                            IconButton(onClick = { vm.archive(ws) }) {
                                Icon(Icons.Filled.Archive, contentDescription = "Перенести в архив")
                            }
                            IconButton(onClick = { vm.askRemove(ws) }) {
                                Icon(Icons.Filled.Delete, contentDescription = "Удалить проект из списка")
                            }
                        }
                    }
                },
            )
        }
    }
}

@Composable
private fun ArchivedProjects(state: ProjectsUiState, vm: ProjectsViewModel, modifier: Modifier) {
    val archives = sortArchives(state.archives)
    LazyColumn(
        modifier = modifier.fillMaxWidth(),
        contentPadding = PaddingValues(bottom = 24.dp),
    ) {
        if (archives.isEmpty()) {
            item(key = "empty-archive") {
                EmptyHint("Архив пуст. Здесь появляются проекты, которые перенесли в архив.")
            }
        }
        items(archives, key = { "${it.id}-${it.archivedAt}" }) { archive ->
            val busy = archive.id in state.busyIds
            ListItem(
                headlineContent = { Text(archiveTitle(archive), maxLines = 1, overflow = TextOverflow.Ellipsis) },
                supportingContent = {
                    Text(
                        "В архиве с ${formatTaskDate(archive.archivedAt)} · сессий: ${archive.sessions}\n${archive.path}",
                        maxLines = 3,
                        overflow = TextOverflow.Ellipsis,
                    )
                },
                trailingContent = {
                    if (busy) {
                        CircularProgressIndicator(Modifier.size(24.dp), strokeWidth = 2.dp)
                    } else {
                        IconButton(onClick = { vm.restore(archive) }) {
                            Icon(Icons.Filled.Unarchive, contentDescription = "Вернуть из архива")
                        }
                    }
                },
            )
        }
    }
}

/** Добавление проекта по полному пути на ПК. Название необязательно. */
@Composable
private fun AddProjectDialog(
    saving: Boolean,
    error: String?,
    onAdd: (String, String) -> Unit,
    onDismiss: () -> Unit,
) {
    var path by remember { mutableStateOf("") }
    var name by remember { mutableStateOf("") }

    AlertDialog(
        onDismissRequest = { if (!saving) onDismiss() },
        title = { Text("Новый проект") },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                OutlinedTextField(
                    value = path,
                    onValueChange = { path = it },
                    label = { Text("Путь к папке на ПК") },
                    placeholder = { Text("D:\\AI\\my-project") },
                    singleLine = true,
                    isError = error != null,
                    supportingText = if (error != null) {
                        { Text(error) }
                    } else {
                        null
                    },
                    keyboardOptions = KeyboardOptions(
                        capitalization = KeyboardCapitalization.None,
                        autoCorrectEnabled = false,
                    ),
                    modifier = Modifier.fillMaxWidth(),
                )
                OutlinedTextField(
                    value = name,
                    onValueChange = { name = it },
                    label = { Text("Название (необязательно)") },
                    placeholder = { Text("Из пути") },
                    singleLine = true,
                    modifier = Modifier.fillMaxWidth(),
                )
            }
        },
        confirmButton = {
            TextButton(
                onClick = { onAdd(path, name) },
                enabled = path.isNotBlank() && !saving,
            ) {
                if (saving) {
                    CircularProgressIndicator(Modifier.size(18.dp), strokeWidth = 2.dp)
                    Spacer(Modifier.width(8.dp))
                }
                Text("Добавить")
            }
        },
        dismissButton = {
            TextButton(onClick = onDismiss, enabled = !saving) { Text("Отмена") }
        },
    )
}
