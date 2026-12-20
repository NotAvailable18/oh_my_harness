package com.moh.companion.ui.settings

import androidx.compose.foundation.layout.Box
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
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Add
import androidx.compose.material.icons.filled.Close
import androidx.compose.material.icons.filled.Delete
import androidx.compose.material.icons.filled.Refresh
import androidx.compose.material.icons.filled.Visibility
import androidx.compose.material.icons.filled.VisibilityOff
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.RadioButton
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TopAppBar
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.text.input.VisualTransformation
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties

/**
 * Редактор провайдера во весь экран. Открывается поверх настроек, отдельный маршрут не нужен.
 * «Готово» применяет форму к черновику; запись на ПК выполняет «Сохранить» на экране настроек.
 */
@Composable
internal fun ProviderEditorDialog(
    vm: SettingsViewModel,
    editor: ProviderEditorState,
    fetching: Boolean,
) {
    val form = editor.form
    var confirmDelete by remember { mutableStateOf(false) }
    var revealKey by remember { mutableStateOf(false) }
    var manualModel by remember { mutableStateOf("") }
    var presetMenu by remember { mutableStateOf(false) }

    Dialog(
        onDismissRequest = { vm.closeEditor() },
        properties = DialogProperties(usePlatformDefaultWidth = false),
    ) {
        Surface(modifier = Modifier.fillMaxSize(), color = MaterialTheme.colorScheme.background) {
            Scaffold(
                topBar = {
                    TopAppBar(
                        title = { Text(if (form.isNew) "Новый провайдер" else form.name.ifBlank { "Провайдер" }) },
                        navigationIcon = {
                            IconButton(onClick = { vm.closeEditor() }) {
                                Icon(Icons.Filled.Close, contentDescription = "Закрыть редактор")
                            }
                        },
                        actions = {
                            TextButton(onClick = { vm.saveEditor() }) { Text("Готово") }
                        },
                    )
                },
            ) { padding ->
                LazyColumn(
                    modifier = Modifier.fillMaxSize().padding(padding),
                    contentPadding = PaddingValues(bottom = 32.dp),
                ) {
                    if (form.isNew) {
                        item(key = "preset") {
                            Box(Modifier.padding(horizontal = 16.dp, vertical = 8.dp)) {
                                OutlinedButton(onClick = { presetMenu = true }) {
                                    Text("Заполнить из шаблона")
                                }
                                DropdownMenu(expanded = presetMenu, onDismissRequest = { presetMenu = false }) {
                                    PROVIDER_PRESETS.forEach { preset ->
                                        DropdownMenuItem(
                                            text = { Text(preset.name) },
                                            onClick = {
                                                presetMenu = false
                                                vm.editorApplyPreset(preset)
                                            },
                                        )
                                    }
                                }
                            }
                        }
                    }

                    item(key = "name") {
                        SettingsTextField(
                            label = "Отображаемое имя",
                            value = form.name,
                            onValue = { value -> vm.editorSetName(value) },
                        )
                    }
                    item(key = "id") {
                        SettingsTextField(
                            label = "ID провайдера",
                            value = form.id,
                            onValue = { value -> vm.editorSetId(value) },
                            enabled = form.isNew,
                            supporting = if (form.isNew) {
                                "Латиница, цифры, «-» и «_». После создания не меняется."
                            } else {
                                null
                            },
                        )
                    }
                    item(key = "base-url") {
                        SettingsTextField(
                            label = "Адрес API",
                            value = form.baseUrl,
                            onValue = { value -> vm.editorUpdate { f -> f.copy(baseUrl = value) } },
                            keyboardType = KeyboardType.Uri,
                            supporting = "Например, https://api.deepseek.com/v1",
                        )
                    }

                    item(key = "protocol-title") { SettingsNote("Протокол API") }
                    items(PROVIDER_PROTOCOLS, key = { "protocol:${it.first}" }) { (value, label) ->
                        SettingsRadioRow(
                            title = label,
                            selected = form.protocol == value,
                            onClick = { vm.editorUpdate { f -> f.copy(protocol = value) } },
                        )
                    }

                    item(key = "api-key") {
                        OutlinedTextField(
                            value = form.apiKey,
                            onValueChange = { value -> vm.editorUpdate { f -> f.copy(apiKey = value) } },
                            label = { Text("Ключ API") },
                            singleLine = true,
                            visualTransformation = if (revealKey) VisualTransformation.None else PasswordVisualTransformation(),
                            keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Password),
                            trailingIcon = {
                                IconButton(onClick = { revealKey = !revealKey }) {
                                    Icon(
                                        imageVector = if (revealKey) Icons.Filled.VisibilityOff else Icons.Filled.Visibility,
                                        contentDescription = if (revealKey) "Скрыть ключ" else "Показать ключ",
                                    )
                                }
                            },
                            supportingText = {
                                Text(
                                    if (form.apiKeyEnv.isNotBlank()) {
                                        "Ключ берётся из переменной ${form.apiKeyEnv}, если поле пустое"
                                    } else {
                                        "Для локальных серверов подойдёт любое значение"
                                    },
                                )
                            },
                            modifier = Modifier
                                .fillMaxWidth()
                                .padding(horizontal = 16.dp, vertical = 6.dp),
                        )
                    }
                    item(key = "api-key-env") {
                        SettingsTextField(
                            label = "Переменная окружения с ключом",
                            value = form.apiKeyEnv,
                            onValue = { value -> vm.editorUpdate { f -> f.copy(apiKeyEnv = value) } },
                            supporting = "Например, DEEPSEEK_API_KEY",
                        )
                    }

                    item(key = "images-title") { SettingsNote("Картинки этому провайдеру") }
                    items(IMAGE_MODES, key = { "images:${it.first}" }) { (value, label) ->
                        SettingsRadioRow(
                            title = label,
                            selected = form.sendImages == value,
                            onClick = { vm.editorUpdate { f -> f.copy(sendImages = value) } },
                        )
                    }

                    item(key = "models-head") {
                        Row(
                            modifier = Modifier
                                .fillMaxWidth()
                                .padding(start = 16.dp, end = 8.dp, top = 20.dp, bottom = 4.dp),
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            Text(
                                text = "Модели",
                                style = MaterialTheme.typography.titleSmall,
                                color = MaterialTheme.colorScheme.primary,
                                modifier = Modifier.weight(1f),
                            )
                            if (fetching) {
                                CircularProgressIndicator(
                                    modifier = Modifier.padding(12.dp).size(24.dp),
                                    strokeWidth = 2.dp,
                                )
                            } else {
                                TextButton(onClick = { vm.fetchModelsForEditor() }) {
                                    Icon(Icons.Filled.Refresh, contentDescription = null)
                                    Spacer(Modifier.width(6.dp))
                                    Text("Загрузить модели")
                                }
                            }
                        }
                    }

                    val rows = form.models.modelRows()
                    if (rows.isEmpty()) {
                        item(key = "models-empty") {
                            SettingsNote("Список пуст. Загрузите модели из API или добавьте ID вручную.")
                        }
                    }
                    items(rows, key = { "model:${it.id}" }) { row ->
                        val chosen = form.selectedModel == row.id
                        SettingsRow(
                            title = row.label,
                            supporting = if (row.meta.isEmpty()) row.id else "${row.id} · ${row.meta}",
                            modifier = Modifier.selectable(
                                selected = chosen,
                                role = Role.RadioButton,
                                onClick = { vm.editorSelectModel(row.id) },
                            ),
                            trailing = {
                                RadioButton(selected = chosen, onClick = null)
                                IconButton(onClick = { vm.editorRemoveModel(row.id) }) {
                                    Icon(Icons.Filled.Delete, contentDescription = "Удалить модель ${row.label}")
                                }
                            },
                        )
                    }
                    item(key = "model-add") {
                        OutlinedTextField(
                            value = manualModel,
                            onValueChange = { manualModel = it },
                            label = { Text("ID модели вручную") },
                            singleLine = true,
                            trailingIcon = {
                                IconButton(
                                    onClick = {
                                        vm.editorAddModel(manualModel)
                                        manualModel = ""
                                    },
                                    enabled = manualModel.isNotBlank(),
                                ) {
                                    Icon(Icons.Filled.Add, contentDescription = "Добавить модель")
                                }
                            },
                            modifier = Modifier
                                .fillMaxWidth()
                                .padding(horizontal = 16.dp, vertical = 6.dp),
                        )
                    }

                    editor.error?.let { message ->
                        item(key = "editor-error") {
                            Text(
                                text = message,
                                color = MaterialTheme.colorScheme.error,
                                modifier = Modifier.padding(16.dp),
                            )
                        }
                    }

                    if (!form.isNew && form.kind == "custom") {
                        item(key = "delete-provider") {
                            TextButton(
                                onClick = { confirmDelete = true },
                                colors = ButtonDefaults.textButtonColors(
                                    contentColor = MaterialTheme.colorScheme.error,
                                ),
                                modifier = Modifier.padding(horizontal = 8.dp, vertical = 8.dp),
                            ) {
                                Text("Удалить провайдера")
                            }
                        }
                    }
                }
            }

            if (confirmDelete) {
                AlertDialog(
                    onDismissRequest = { confirmDelete = false },
                    title = { Text("Удалить провайдера?") },
                    text = {
                        Text(
                            "«${form.name.ifBlank { form.id }}» пропадёт из настроек вместе с моделями и ключом. " +
                                "Удаление попадёт на ПК после «Сохранить».",
                        )
                    },
                    confirmButton = {
                        TextButton(onClick = {
                            confirmDelete = false
                            vm.deleteProvider(form.id)
                        }) { Text("Удалить") }
                    },
                    dismissButton = { TextButton(onClick = { confirmDelete = false }) { Text("Отмена") } },
                )
            }
        }
    }
}
