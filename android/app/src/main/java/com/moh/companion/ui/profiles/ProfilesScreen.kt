package com.moh.companion.ui.profiles

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material.icons.filled.Add
import androidx.compose.material.icons.filled.ContentCopy
import androidx.compose.material.icons.filled.Delete
import androidx.compose.material.icons.filled.Refresh
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.ExtendedFloatingActionButton
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.ListItem
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Scaffold
import androidx.compose.material3.SnackbarHost
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TopAppBar
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewmodel.compose.viewModel
import androidx.lifecycle.viewmodel.initializer
import androidx.lifecycle.viewmodel.viewModelFactory
import com.moh.companion.net.dto.Profile
import com.moh.companion.ui.LocalAppContainer
import com.moh.companion.ui.tasks.CenteredProgress
import com.moh.companion.ui.tasks.EmptyHint
import com.moh.companion.ui.tasks.ErrorBanner
import com.moh.companion.ui.tasks.FullScreenError
import com.moh.companion.ui.tasks.Tag

/** Раздел «Профили»: список, просмотр встроенных, создание и правка своих, удаление с подтверждением. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun ProfilesScreen(onBack: () -> Unit) {
    val container = LocalAppContainer.current
    val vm: ProfilesViewModel = viewModel(factory = viewModelFactory { initializer { ProfilesViewModel(container) } })
    val state by vm.state.collectAsStateWithLifecycle()
    val snackbar = remember { SnackbarHostState() }
    val error = state.error

    LaunchedEffect(state.message) {
        val text = state.message ?: return@LaunchedEffect
        snackbar.showSnackbar(text)
        vm.consumeMessage()
    }

    Scaffold(
        topBar = {
            TopAppBar(
                title = { Text("Профили") },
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
            ExtendedFloatingActionButton(
                onClick = { vm.startCreate() },
                icon = { Icon(Icons.Filled.Add, contentDescription = null) },
                text = { Text("Новый профиль") },
            )
        },
        snackbarHost = { SnackbarHost(snackbar) },
    ) { padding ->
        Column(Modifier.fillMaxSize().padding(padding)) {
            if (state.busy) {
                LinearProgressIndicator(Modifier.fillMaxWidth())
            }
            when {
                state.loading -> CenteredProgress(Modifier.weight(1f))
                error != null && state.profiles.isEmpty() -> FullScreenError(
                    text = error,
                    onRetry = vm::refresh,
                    modifier = Modifier.weight(1f),
                )
                else -> {
                    if (error != null) ErrorBanner(text = error, onRetry = vm::refresh)
                    LazyColumn(
                        modifier = Modifier.weight(1f).fillMaxWidth(),
                        contentPadding = PaddingValues(bottom = 96.dp),
                    ) {
                        if (state.profiles.isEmpty()) {
                            item(key = "empty") { EmptyHint("Профилей пока нет.") }
                        }
                        items(state.profiles, key = { it.id }) { profile ->
                            ProfileRow(profile = profile, onClick = { vm.openProfile(profile) })
                        }
                    }
                }
            }
        }
    }

    when (val panel = state.panel) {
        is ProfilePanel.View -> {
            val profile = state.profileById(panel.profileId)
            if (profile != null) {
                ProfileViewSheet(
                    profile = profile,
                    onDismiss = vm::closePanel,
                    onCopy = { vm.startCopy(profile) },
                )
            }
        }
        is ProfilePanel.Edit -> {
            val existing = state.profileById(panel.profileId)
            val initial = remember(panel) { panel.seed ?: existing?.toDraft() ?: ProfileDraft() }
            ProfileEditorSheet(
                heading = if (existing == null) "Новый профиль" else "Редактирование профиля",
                initial = initial,
                saving = state.saving,
                error = state.editorError,
                onDismiss = vm::closePanel,
                onSave = { draft -> vm.save(draft, panel.profileId) },
                onDelete = if (existing != null && canDelete(existing)) {
                    { vm.askDelete(existing) }
                } else {
                    null
                },
            )
        }
        null -> Unit
    }

    state.confirmDelete?.let { profile ->
        AlertDialog(
            onDismissRequest = vm::cancelDelete,
            title = { Text("Удалить профиль?") },
            text = { Text("Профиль «${profile.name}» будет удалён. Это действие нельзя отменить.") },
            confirmButton = { TextButton(onClick = vm::confirmDelete) { Text("Удалить") } },
            dismissButton = { TextButton(onClick = vm::cancelDelete) { Text("Отмена") } },
        )
    }
}

@Composable
private fun ProfileRow(profile: Profile, onClick: () -> Unit) {
    ListItem(
        modifier = Modifier.clickable(onClick = onClick),
        headlineContent = {
            Text(profile.name.ifBlank { profile.id }, maxLines = 1, overflow = TextOverflow.Ellipsis)
        },
        supportingContent = {
            Text(
                profile.description.ifBlank { "Инструменты: ${toolsSummary(profile.tools)}" },
                maxLines = 2,
                overflow = TextOverflow.Ellipsis,
            )
        },
        trailingContent = {
            if (profile.builtin) {
                Tag("встроенный")
            }
        },
    )
}

private fun toolsSummary(tools: List<String>): String =
    if (tools.isEmpty()) "все инструменты ядра" else tools.joinToString(", ")

/** Просмотр встроенного профиля. Изменить нельзя, но можно создать копию. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun ProfileViewSheet(profile: Profile, onDismiss: () -> Unit, onCopy: () -> Unit) {
    val sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true)
    ModalBottomSheet(onDismissRequest = onDismiss, sheetState = sheetState) {
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .verticalScroll(rememberScrollState())
                .padding(horizontal = 16.dp)
                .padding(bottom = 24.dp),
            verticalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            Text(profile.name, style = MaterialTheme.typography.headlineSmall)
            Text(
                "Встроенный профиль открыт только для просмотра. Чтобы изменить его, создайте копию.",
                style = MaterialTheme.typography.bodyMedium,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
            if (profile.description.isNotBlank()) {
                Text(profile.description, style = MaterialTheme.typography.bodyMedium)
            }
            LabeledBlock(
                label = "Промпт",
                value = profile.prompt?.takeIf { it.isNotBlank() } ?: "Базовый промпт ядра",
                monospace = true,
            )
            LabeledBlock(
                label = "Инструменты",
                value = if (profile.tools.isEmpty()) "Все инструменты ядра" else profile.tools.joinToString(", "),
            )
            LabeledBlock(
                label = "MCP-серверы",
                value = if (profile.mcp.isEmpty()) "Не подключены" else profile.mcp.joinToString(", "),
            )
            OutlinedButton(onClick = onCopy) {
                Icon(Icons.Filled.ContentCopy, contentDescription = null, modifier = Modifier.size(18.dp))
                Spacer(Modifier.width(6.dp))
                Text("Создать копию")
            }
        }
    }
}

/** Редактор профиля: создание и правка пользовательских профилей. Списки вводятся через запятую. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun ProfileEditorSheet(
    heading: String,
    initial: ProfileDraft,
    saving: Boolean,
    error: String?,
    onDismiss: () -> Unit,
    onSave: (ProfileDraft) -> Unit,
    onDelete: (() -> Unit)?,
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

            val nameMissing = touched && draft.name.isBlank()
            OutlinedTextField(
                value = draft.name,
                onValueChange = { draft = draft.copy(name = it) },
                label = { Text("Название *") },
                singleLine = true,
                isError = nameMissing,
                supportingText = if (nameMissing) {
                    { Text("Укажите название профиля") }
                } else {
                    null
                },
                modifier = Modifier.fillMaxWidth(),
            )
            OutlinedTextField(
                value = draft.description,
                onValueChange = { draft = draft.copy(description = it) },
                label = { Text("Описание") },
                singleLine = true,
                modifier = Modifier.fillMaxWidth(),
            )
            OutlinedTextField(
                value = draft.prompt,
                onValueChange = { draft = draft.copy(prompt = it) },
                label = { Text("Системный промпт") },
                supportingText = { Text("Пусто — базовый промпт ядра") },
                minLines = 3,
                maxLines = 10,
                modifier = Modifier.fillMaxWidth(),
            )
            OutlinedTextField(
                value = draft.tools,
                onValueChange = { draft = draft.copy(tools = it) },
                label = { Text("Инструменты") },
                supportingText = { Text("Через запятую. Пусто — все инструменты ядра") },
                minLines = 2,
                modifier = Modifier.fillMaxWidth(),
            )
            OutlinedTextField(
                value = draft.mcp,
                onValueChange = { draft = draft.copy(mcp = it) },
                label = { Text("MCP-серверы") },
                supportingText = { Text("Через запятую. Пусто — MCP не подключается") },
                minLines = 2,
                modifier = Modifier.fillMaxWidth(),
            )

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

            onDelete?.let { confirm ->
                TextButton(
                    onClick = confirm,
                    enabled = !saving,
                    colors = ButtonDefaults.textButtonColors(contentColor = MaterialTheme.colorScheme.error),
                ) {
                    Icon(Icons.Filled.Delete, contentDescription = null, modifier = Modifier.size(18.dp))
                    Spacer(Modifier.width(6.dp))
                    Text("Удалить профиль")
                }
            }
        }
    }
}

@Composable
private fun LabeledBlock(label: String, value: String, monospace: Boolean = false) {
    Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
        Text(label, style = MaterialTheme.typography.labelMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
        Text(
            value,
            style = if (monospace) {
                MaterialTheme.typography.bodySmall.copy(fontFamily = FontFamily.Monospace)
            } else {
                MaterialTheme.typography.bodyMedium
            },
        )
    }
}
