package com.moh.companion.ui.settings

import android.Manifest
import android.content.ActivityNotFoundException
import android.content.Context
import android.content.Intent
import android.os.Build
import android.provider.Settings
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.selection.toggleable
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material.icons.automirrored.filled.List
import androidx.compose.material.icons.filled.Settings
import androidx.compose.material.icons.filled.Warning
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.Card
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TimePicker
import androidx.compose.material3.TopAppBar
import androidx.compose.material3.rememberTimePickerState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.unit.dp
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LifecycleEventEffect
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewmodel.compose.viewModel
import com.moh.companion.notify.NotifyCategory

/**
 * Настройки уведомлений: мастер, 9 категорий, тихие часы, «не уведомлять, пока открыто»,
 * системные настройки каналов и переход к ленте событий.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun NotificationSettingsScreen(onBack: () -> Unit, onEventLog: () -> Unit) {
    val vm: NotificationSettingsViewModel = viewModel()
    val state by vm.state.collectAsStateWithLifecycle()
    val context = LocalContext.current
    val permissionLauncher = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) {
        vm.refreshSystem()
    }
    LifecycleEventEffect(Lifecycle.Event.ON_RESUME) { vm.refreshSystem() }

    Scaffold(
        topBar = {
            TopAppBar(
                title = { Text("Уведомления") },
                navigationIcon = {
                    IconButton(onClick = onBack) {
                        Icon(Icons.AutoMirrored.Filled.ArrowBack, contentDescription = "Назад")
                    }
                },
            )
        },
    ) { padding ->
        if (state.loading) {
            Box(Modifier.fillMaxSize().padding(padding), contentAlignment = Alignment.Center) {
                CircularProgressIndicator()
            }
            return@Scaffold
        }
        val prefs = state.prefs
        LazyColumn(
            modifier = Modifier.fillMaxSize().padding(padding),
            contentPadding = PaddingValues(bottom = 24.dp),
        ) {
            state.error?.let { message ->
                item {
                    Card(
                        modifier = Modifier.fillMaxWidth().padding(16.dp),
                        colors = CardDefaults.cardColors(containerColor = MaterialTheme.colorScheme.errorContainer),
                    ) {
                        Row(Modifier.padding(12.dp), verticalAlignment = Alignment.CenterVertically) {
                            Text(
                                message,
                                color = MaterialTheme.colorScheme.onErrorContainer,
                                modifier = Modifier.weight(1f),
                            )
                            TextButton(onClick = vm::dismissError) { Text("Скрыть") }
                        }
                    }
                }
            }

            item { SectionTitle("Общее") }
            item {
                SwitchRow(
                    title = "Уведомления",
                    supporting = "Ответы агента, вопросы, ошибки и задачи",
                    checked = prefs.masterEnabled,
                    onCheckedChange = { on ->
                        if (on && state.permissionMissing && Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
                            permissionLauncher.launch(Manifest.permission.POST_NOTIFICATIONS)
                        }
                        vm.setMaster(on)
                    },
                )
            }
            if (state.permissionMissing && prefs.masterEnabled && Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
                item {
                    WarningCard(
                        text = "Нет разрешения на показ уведомлений. Сообщения агента будут приходить только в ленту.",
                        action = "Разрешить",
                        onAction = { permissionLauncher.launch(Manifest.permission.POST_NOTIFICATIONS) },
                    )
                }
            }
            if (state.systemBlocked) {
                item {
                    WarningCard(
                        text = "Уведомления выключены в настройках Android.",
                        action = "Открыть настройки",
                        onAction = { openAppNotificationSettings(context) },
                    )
                }
            }

            item { HorizontalDivider(Modifier.padding(vertical = 8.dp)) }
            item { SectionTitle("Категории") }
            items(NotifyCategory.entries) { category ->
                SwitchRow(
                    title = category.label(),
                    supporting = category.channel.label,
                    checked = prefs.isEnabled(category),
                    enabled = prefs.masterEnabled,
                    onCheckedChange = { vm.setCategory(category, it) },
                )
            }

            item { HorizontalDivider(Modifier.padding(vertical = 8.dp)) }
            item { SectionTitle("Тишина и показ") }
            item {
                SwitchRow(
                    title = "Тихие часы",
                    supporting = "В это время приходят только вопросы агента",
                    checked = prefs.quietEnabled,
                    onCheckedChange = vm::setQuietEnabled,
                )
            }
            if (prefs.quietEnabled) {
                item {
                    ValueRow(
                        title = "С",
                        value = formatMinutes(prefs.quietFromMinutes),
                        onClick = { vm.openQuietPicker(QuietEdge.FROM) },
                    )
                }
                item {
                    ValueRow(
                        title = "До",
                        value = formatMinutes(prefs.quietToMinutes),
                        onClick = { vm.openQuietPicker(QuietEdge.TO) },
                    )
                }
            }
            item {
                SwitchRow(
                    title = "Не уведомлять, пока приложение открыто",
                    supporting = "Когда приложение на экране, уведомления не нужны",
                    checked = prefs.suppressWhenOpen,
                    onCheckedChange = vm::setSuppressWhenOpen,
                )
            }

            item { HorizontalDivider(Modifier.padding(vertical = 8.dp)) }
            item { SectionTitle("Система и служебные") }
            item {
                Text(
                    "Постоянное уведомление «Moh» показывает состояние соединения с ПК. Оно не звучит и не нужно для работы; " +
                        "скрыть его можно в настройках Android.",
                    style = MaterialTheme.typography.bodySmall,
                    modifier = Modifier.padding(horizontal = 16.dp, vertical = 4.dp),
                )
            }
            item {
                OutlinedButton(
                    onClick = { openAppNotificationSettings(context) },
                    modifier = Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 8.dp).heightIn(min = 48.dp),
                ) {
                    Icon(Icons.Filled.Settings, contentDescription = null)
                    Spacer(Modifier.width(8.dp))
                    Text("Настройки каналов в системе")
                }
            }
            item { HorizontalDivider(Modifier.padding(vertical = 8.dp)) }
            item {
                ValueRow(
                    title = "Лента событий",
                    value = "Последние 200",
                    icon = { Icon(Icons.AutoMirrored.Filled.List, contentDescription = null) },
                    onClick = onEventLog,
                )
            }
        }
    }

    state.quietPicker?.let { edge ->
        val minutes = if (edge == QuietEdge.FROM) state.prefs.quietFromMinutes else state.prefs.quietToMinutes
        QuietTimeDialog(
            edge = edge,
            initialMinutes = minutes,
            onConfirm = { vm.setQuietTime(edge, it) },
            onDismiss = vm::closeQuietPicker,
        )
    }
}

@Composable
private fun SectionTitle(text: String) {
    Text(
        text,
        style = MaterialTheme.typography.titleSmall,
        color = MaterialTheme.colorScheme.primary,
        modifier = Modifier.padding(start = 16.dp, end = 16.dp, top = 16.dp, bottom = 4.dp),
    )
}

/** Строка с переключателем. Касание по всей строке, а не только по тумблеру. */
@Composable
private fun SwitchRow(
    title: String,
    supporting: String?,
    checked: Boolean,
    onCheckedChange: (Boolean) -> Unit,
    enabled: Boolean = true,
) {
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .heightIn(min = 56.dp)
            .toggleable(value = checked, enabled = enabled, role = Role.Switch, onValueChange = onCheckedChange)
            .padding(horizontal = 16.dp, vertical = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Column(Modifier.weight(1f)) {
            Text(title, style = MaterialTheme.typography.bodyLarge)
            supporting?.let { Text(it, style = MaterialTheme.typography.bodySmall) }
        }
        Spacer(Modifier.width(12.dp))
        Switch(checked = checked, onCheckedChange = null, enabled = enabled)
    }
}

@Composable
private fun ValueRow(
    title: String,
    value: String,
    onClick: () -> Unit,
    icon: (@Composable () -> Unit)? = null,
) {
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .heightIn(min = 56.dp)
            .clickable(role = Role.Button, onClick = onClick)
            .padding(horizontal = 16.dp, vertical = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        icon?.let {
            it()
            Spacer(Modifier.width(12.dp))
        }
        Text(title, style = MaterialTheme.typography.bodyLarge, modifier = Modifier.weight(1f))
        Text(value, style = MaterialTheme.typography.titleMedium, color = MaterialTheme.colorScheme.primary)
    }
}

@Composable
private fun WarningCard(text: String, action: String, onAction: () -> Unit) {
    Card(
        modifier = Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 4.dp),
        colors = CardDefaults.cardColors(containerColor = MaterialTheme.colorScheme.errorContainer),
    ) {
        Column(Modifier.padding(12.dp)) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Icon(Icons.Filled.Warning, contentDescription = null, tint = MaterialTheme.colorScheme.onErrorContainer)
                Spacer(Modifier.width(8.dp))
                Text(text, color = MaterialTheme.colorScheme.onErrorContainer, style = MaterialTheme.typography.bodyMedium)
            }
            Spacer(Modifier.height(8.dp))
            Button(onClick = onAction, modifier = Modifier.heightIn(min = 48.dp)) { Text(action) }
        }
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun QuietTimeDialog(
    edge: QuietEdge,
    initialMinutes: Int,
    onConfirm: (Int) -> Unit,
    onDismiss: () -> Unit,
) {
    val timeState = rememberTimePickerState(
        initialHour = initialMinutes / 60,
        initialMinute = initialMinutes % 60,
        is24Hour = true,
    )
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(if (edge == QuietEdge.FROM) "Начало тихих часов" else "Конец тихих часов") },
        text = { TimePicker(state = timeState) },
        confirmButton = {
            TextButton(onClick = { onConfirm(timeState.hour * 60 + timeState.minute) }) { Text("Готово") }
        },
        dismissButton = { TextButton(onClick = onDismiss) { Text("Отмена") } },
    )
}

private fun formatMinutes(minutes: Int): String = "%02d:%02d".format(minutes / 60, minutes % 60)

/** Подпись категории в настройках (тексты из таблицы плана, раздел 5.2). */
private fun NotifyCategory.label(): String = when (this) {
    NotifyCategory.TURN_DONE -> "Ответ агента готов"
    NotifyCategory.TURN_ERROR -> "Ошибка хода агента"
    NotifyCategory.QUESTION -> "Вопрос агента (ask_user)"
    NotifyCategory.SECRETARY_QUESTION -> "Ассистент ждёт ответа"
    NotifyCategory.SECRETARY_DONE -> "Ответ ассистента"
    NotifyCategory.SECRETARY_ERROR -> "Ошибка ассистента"
    NotifyCategory.TASK_DONE -> "Задача выполнена"
    NotifyCategory.TASK_PROGRESS -> "Прогресс отслеживаемых задач"
    NotifyCategory.TASK_ERROR -> "Ошибка задачи"
}

/** Экран системных настроек приложения: список каналов с их важностью и звуком. */
private fun openAppNotificationSettings(context: Context) {
    val intent = Intent(Settings.ACTION_APP_NOTIFICATION_SETTINGS)
        .putExtra(Settings.EXTRA_APP_PACKAGE, context.packageName)
    try {
        context.startActivity(intent)
    } catch (e: ActivityNotFoundException) {
        // системный экран недоступен: остаётся подсказка в тексте
    }
}
