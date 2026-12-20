package com.moh.companion.ui.settings

import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import com.moh.companion.net.dto.GuiSettings
import com.moh.companion.net.dto.Profile

/** Выбор модели по умолчанию из моделей всех провайдеров. «Авто» означает модель активного провайдера. */
@Composable
internal fun DefaultModelDialog(
    settings: GuiSettings,
    onPick: (String?) -> Unit,
    onDismiss: () -> Unit,
) {
    val effective = effectiveModelId(settings)
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text("Модель по умолчанию") },
        text = {
            LazyColumn(modifier = Modifier.heightIn(max = 420.dp)) {
                item(key = "model-auto") {
                    SettingsRadioRow(
                        title = "Авто",
                        selected = settings.selectedModel.isNullOrBlank(),
                        onClick = { onPick(null) },
                        supporting = effective?.let { "сейчас: ${modelLabelOf(settings, it)}" }
                            ?: "нет моделей: загрузите их у провайдера",
                    )
                }
                settings.providers.forEach { provider ->
                    if (provider.models.isNotEmpty()) {
                        item(key = "model-head:${provider.id}") {
                            Text(
                                text = provider.name,
                                style = MaterialTheme.typography.labelLarge,
                                color = MaterialTheme.colorScheme.primary,
                                modifier = Modifier.padding(start = 16.dp, top = 12.dp, bottom = 4.dp),
                            )
                        }
                    }
                    items(provider.models, key = { "model:${provider.id}:${it.id}" }) { model ->
                        val row = model.toRow()
                        SettingsRadioRow(
                            title = row.label,
                            selected = settings.selectedModel == model.id,
                            onClick = { onPick(model.id) },
                            supporting = row.meta.ifEmpty { null },
                        )
                    }
                }
            }
        },
        confirmButton = { TextButton(onClick = onDismiss) { Text("Закрыть") } },
    )
}

/** Выбор профиля по умолчанию для новых чатов. */
@Composable
internal fun ProfileDialog(
    profiles: List<Profile>,
    selectedId: String,
    onPick: (String) -> Unit,
    onDismiss: () -> Unit,
) {
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text("Профиль по умолчанию") },
        text = {
            if (profiles.isEmpty()) {
                Text("Профили не загружены. Проверьте связь с ПК.")
            } else {
                LazyColumn(modifier = Modifier.heightIn(max = 420.dp)) {
                    items(profiles, key = { "profile:${it.id}" }) { profile ->
                        val details = listOfNotNull(
                            profile.description.takeIf { it.isNotBlank() },
                            if (profile.builtin) "встроенный" else null,
                        ).joinToString(" · ")
                        SettingsRadioRow(
                            title = profile.name,
                            selected = profile.id == selectedId,
                            onClick = { onPick(profile.id) },
                            supporting = details.ifEmpty { null },
                        )
                    }
                }
            }
        },
        confirmButton = { TextButton(onClick = onDismiss) { Text("Закрыть") } },
    )
}

/** Выход из экрана при несохранённом черновике: сохранить, не сохранять или остаться. */
@Composable
internal fun LeaveUnsavedDialog(
    saving: Boolean,
    onSave: () -> Unit,
    onDiscard: () -> Unit,
    onDismiss: () -> Unit,
) {
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text("Несохранённые изменения") },
        text = { Text("Сохранить настройки на ПК перед выходом?") },
        confirmButton = {
            Row {
                TextButton(onClick = onDiscard) { Text("Не сохранять") }
                TextButton(onClick = onSave, enabled = !saving) { Text("Сохранить") }
            }
        },
        dismissButton = { TextButton(onClick = onDismiss) { Text("Отмена") } },
    )
}
