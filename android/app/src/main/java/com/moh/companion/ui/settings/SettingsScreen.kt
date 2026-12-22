package com.moh.companion.ui.settings

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.selection.selectable
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material.icons.filled.Add
import androidx.compose.material.icons.filled.Edit
import androidx.compose.material.icons.filled.Refresh
import androidx.compose.material3.Button
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.RadioButton
import androidx.compose.material3.Scaffold
import androidx.compose.material3.SnackbarHost
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TopAppBar
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewmodel.compose.viewModel
import androidx.lifecycle.viewmodel.initializer
import androidx.lifecycle.viewmodel.viewModelFactory
import com.moh.companion.data.local.ThemeMode
import com.moh.companion.net.dto.AppCfg
import com.moh.companion.net.dto.GuiSettings
import com.moh.companion.net.dto.Profile
import com.moh.companion.net.dto.Provider
import com.moh.companion.net.dto.SttSettings
import com.moh.companion.ui.LocalAppContainer

/**
 * Настройки: тема, провайдеры и модели, бюджет контекста, поведение агента, профиль, STT,
 * только чтение для озвучки и ассистента, переход к устройствам и уведомлениям.
 */
@Composable
fun SettingsScreen(onBack: () -> Unit, onDevices: () -> Unit, onNotifications: () -> Unit) {
    val container = LocalAppContainer.current
    val vm: SettingsViewModel = viewModel(factory = viewModelFactory { initializer { SettingsViewModel(container) } })
    val state by vm.state.collectAsStateWithLifecycle()
    val snackbar = remember { SnackbarHostState() }
    val note = state.note
    LaunchedEffect(note?.id) {
        note?.let { snackbar.showSnackbar(it.text) }
    }

    // Несохранённый черновик: системный «назад» сначала спрашивает
    BackHandler(enabled = state.dirty && state.editor == null && state.dialog == null) {
        vm.openDialog(SettingsDialog.LeaveUnsaved)
    }

    Scaffold(
        topBar = {
            TopAppBar(
                title = { Text("Настройки") },
                navigationIcon = {
                    IconButton(onClick = {
                        if (state.dirty) vm.openDialog(SettingsDialog.LeaveUnsaved) else onBack()
                    }) {
                        Icon(Icons.AutoMirrored.Filled.ArrowBack, contentDescription = "Назад")
                    }
                },
                actions = {
                    IconButton(
                        onClick = { vm.reload() },
                        enabled = !state.dirty && !state.loading && !state.saving,
                    ) {
                        Icon(Icons.Filled.Refresh, contentDescription = "Обновить настройки с ПК")
                    }
                    TextButton(
                        onClick = { vm.save() },
                        enabled = state.dirty && !state.saving,
                    ) {
                        Text(if (state.saving) "Сохранение…" else "Сохранить")
                    }
                },
            )
        },
        snackbarHost = { SnackbarHost(snackbar) },
    ) { padding ->
        Box(Modifier.fillMaxSize().padding(padding)) {
            val settings = state.settings
            when {
                settings != null && state.draft != null -> SettingsList(
                    state = state,
                    settings = settings,
                    vm = vm,
                    onDevices = onDevices,
                    onNotifications = onNotifications,
                )
                state.loading -> CircularProgressIndicator(Modifier.align(Alignment.Center))
                else -> LoadErrorView(
                    message = state.loadError ?: "Настройки не загружены.",
                    onRetry = { vm.reload() },
                )
            }
        }
    }

    state.editor?.let { editor ->
        ProviderEditorDialog(vm = vm, editor = editor, fetching = editor.form.id in state.fetchingIds)
    }

    when (state.dialog) {
        SettingsDialog.DefaultModel -> state.settings?.let { current ->
            DefaultModelDialog(
                settings = current,
                onPick = { id ->
                    vm.setDefaultModel(id)
                    vm.closeDialog()
                },
                onDismiss = { vm.closeDialog() },
            )
        }
        SettingsDialog.Profile -> ProfileDialog(
            profiles = state.profiles,
            selectedId = state.settings?.profileId.orEmpty(),
            onPick = { id ->
                vm.setDefaultProfile(id)
                vm.closeDialog()
            },
            onDismiss = { vm.closeDialog() },
        )
        SettingsDialog.LeaveUnsaved -> LeaveUnsavedDialog(
            saving = state.saving,
            onSave = {
                vm.closeDialog()
                vm.save(onSaved = onBack)
            },
            onDiscard = {
                vm.closeDialog()
                onBack()
            },
            onDismiss = { vm.closeDialog() },
        )
        else -> Unit
    }
}

@Composable
private fun SettingsList(
    state: SettingsUiState,
    settings: GuiSettings,
    vm: SettingsViewModel,
    onDevices: () -> Unit,
    onNotifications: () -> Unit,
) {
    LazyColumn(
        modifier = Modifier.fillMaxSize(),
        contentPadding = PaddingValues(bottom = 32.dp),
    ) {
        themeSection(mode = state.themeMode, onPick = { mode -> vm.setThemeMode(mode) })
        providersSection(settings = settings, fetchingIds = state.fetchingIds, vm = vm)
        defaultModelSection(settings = settings, onOpen = { vm.openDialog(SettingsDialog.DefaultModel) })
        contextSection(settings = settings, vm = vm)
        agentSection(settings = settings, vm = vm)
        profileSection(settings = settings, profiles = state.profiles, onOpen = { vm.openDialog(SettingsDialog.Profile) })
        voiceSection(stt = settings.stt, vm = vm)
        appCfgSection(cfg = state.appCfg)
        deviceSection(onDevices = onDevices, onNotifications = onNotifications)
    }
}

private fun LazyListScope.themeSection(mode: ThemeMode, onPick: (ThemeMode) -> Unit) {
    item(key = "theme-title") { SettingsSectionTitle("Тема оформления") }
    items(ThemeMode.entries, key = { "theme:${it.storageKey}" }) { option ->
        SettingsRadioRow(
            title = option.label,
            selected = option == mode,
            onClick = { onPick(option) },
        )
    }
    item(key = "theme-note") {
        SettingsNote("«Системная» следует теме телефона. Выбор запоминается на этом устройстве.")
    }
}

private fun LazyListScope.providersSection(settings: GuiSettings, fetchingIds: Set<String>, vm: SettingsViewModel) {
    item(key = "providers-title") { SettingsSectionTitle("Провайдеры") }
    if (settings.providers.isEmpty()) {
        item(key = "providers-empty") { SettingsNote("Провайдеров пока нет. Добавьте провайдера, чтобы выбрать модель.") }
    }
    items(settings.providers, key = { "provider:${it.id}" }) { provider ->
        ProviderRow(
            provider = provider,
            active = provider.id == settings.activeProvider,
            fetching = provider.id in fetchingIds,
            onActivate = { vm.setActiveProvider(provider.id) },
            onFetch = { vm.fetchModels(provider.id) },
            onEdit = { vm.openProvider(provider.id) },
        )
    }
    item(key = "providers-add") {
        OutlinedButton(
            onClick = { vm.openNewProvider() },
            modifier = Modifier.padding(horizontal = 16.dp, vertical = 8.dp),
        ) {
            Icon(Icons.Filled.Add, contentDescription = null)
            Spacer(Modifier.width(8.dp))
            Text("Добавить провайдера")
        }
    }
}

@Composable
private fun ProviderRow(
    provider: Provider,
    active: Boolean,
    fetching: Boolean,
    onActivate: () -> Unit,
    onFetch: () -> Unit,
    onEdit: () -> Unit,
) {
    val keyStatus = when {
        !provider.apiKeyEnv.isNullOrBlank() -> "ключ из ${provider.apiKeyEnv}"
        !provider.apiKey.isNullOrBlank() -> "ключ задан"
        else -> "ключ не задан"
    }
    val chosen = provider.selectedModel?.takeIf { it.isNotBlank() }?.let { " · модель: $it" }.orEmpty()
    val kindLabel = if (provider.kind == "custom") " · свой" else ""
    SettingsRow(
        title = "${provider.name}$kindLabel",
        supporting = "${provider.baseUrl}\nмоделей: ${provider.models.size}$chosen · $keyStatus",
        modifier = Modifier.selectable(selected = active, role = Role.RadioButton, onClick = onActivate),
        trailing = {
            RadioButton(selected = active, onClick = null)
            if (fetching) {
                CircularProgressIndicator(
                    modifier = Modifier.padding(12.dp).size(24.dp),
                    strokeWidth = 2.dp,
                )
            } else {
                IconButton(onClick = onFetch) {
                    Icon(Icons.Filled.Refresh, contentDescription = "Загрузить модели: ${provider.name}")
                }
            }
            IconButton(onClick = onEdit) {
                Icon(Icons.Filled.Edit, contentDescription = "Изменить провайдера: ${provider.name}")
            }
        },
    )
}

private fun LazyListScope.defaultModelSection(settings: GuiSettings, onOpen: () -> Unit) {
    item(key = "model-title") { SettingsSectionTitle("Модель по умолчанию") }
    item(key = "model-row") {
        val effective = effectiveModelId(settings)
        SettingsRow(
            title = effective?.let { modelLabelOf(settings, it) } ?: "Не выбрана",
            supporting = if (settings.selectedModel.isNullOrBlank()) {
                "Авто: берётся из активного провайдера"
            } else {
                "Выбрана вручную"
            },
            modifier = Modifier.clickable(onClick = onOpen),
        )
    }
    item(key = "model-note") {
        SettingsNote(
            "Используется в чате, задачах и ассистенте, если модель не указана явно. " +
                "Список появляется после «Загрузить модели» у провайдера.",
        )
    }
}

private fun LazyListScope.contextSection(settings: GuiSettings, vm: SettingsViewModel) {
    item(key = "context-title") { SettingsSectionTitle("Контекст") }
    item(key = "context-budget") {
        SettingsNumberField(
            label = "Бюджет контекста, токенов",
            value = settings.contextBudgetTokens,
            onValue = { vm.setTopNumber("context_budget_tokens", it) },
            supporting = "≈ ${formatContextSize(settings.contextBudgetTokens)} токенов",
        )
    }
    item(key = "context-trigger") {
        SettingsNumberField(
            label = "Порог автосжатия, % бюджета",
            value = settings.compactTriggerPercent,
            onValue = { vm.setTopNumber("compact_trigger_percent", it) },
            supporting = "От 5 до 95. Сжатие начнётся около " +
                "${settings.contextBudgetTokens * settings.compactTriggerPercent / 100} токенов",
        )
    }
    item(key = "context-auto") {
        SettingsSwitchRow(
            title = "Автосжатие контекста",
            checked = settings.autoCompact,
            onCheckedChange = { vm.setTopBoolean("auto_compact", it) },
            supporting = "Старая часть разговора сворачивается в конспект. Вручную — команда /compact.",
        )
    }
}

private fun LazyListScope.agentSection(settings: GuiSettings, vm: SettingsViewModel) {
    item(key = "agent-title") { SettingsSectionTitle("Поведение агента") }
    item(key = "agent-rounds") {
        SettingsNumberField(
            label = "Максимум раундов инструментов",
            value = settings.maxToolRounds,
            onValue = { vm.setTopNumber("max_tool_rounds", it) },
            supporting = "Потолок раундов на один ход",
        )
    }
    item(key = "agent-loops") {
        SettingsNumberField(
            label = "Повторов одного вызова — это цикл",
            value = settings.loopRepeats,
            onValue = { vm.setTopNumber("loop_repeats", it) },
            supporting = "За повтор до порога модель получает предупреждение, на пороге ход останавливается",
        )
    }
    item(key = "agent-show-reasoning") {
        SettingsSwitchRow(
            title = "Показывать размышления",
            checked = settings.showReasoning,
            onCheckedChange = { vm.setTopBoolean("show_reasoning", it) },
        )
    }
    item(key = "agent-reasoning-title") { SettingsNote("Размышления по умолчанию") }
    items(REASONING_MODES, key = { "reasoning:${it.first ?: "auto"}" }) { (value, label) ->
        SettingsRadioRow(
            title = label,
            selected = settings.reasoningMode == value,
            onClick = { vm.setTopText("reasoning_mode", value) },
        )
    }
    item(key = "agent-reasoning-note") {
        SettingsNote("Это значение по умолчанию. Уровень размышлений можно задать отдельно для каждой модели.")
    }
    item(key = "agent-language-title") { SettingsNote("Язык ответов") }
    items(ANSWER_LANGUAGES, key = { "language:${it.first ?: "user"}" }) { (value, label) ->
        SettingsRadioRow(
            title = label,
            selected = normalizeAnswerLanguage(settings.language) == value,
            onClick = { vm.setTopText("language", value) },
        )
    }
    item(key = "agent-language-note") {
        SettingsNote("Настройка уходит в системный промпт одним правилом: отвечать на языке обращения либо на языке программы.")
    }
}

private fun LazyListScope.profileSection(settings: GuiSettings, profiles: List<Profile>, onOpen: () -> Unit) {
    item(key = "profile-title") { SettingsSectionTitle("Профиль по умолчанию") }
    item(key = "profile-row") {
        val name = profiles.firstOrNull { it.id == settings.profileId }?.name ?: settings.profileId
        SettingsRow(
            title = name,
            supporting = "Для новых чатов. Уже начатые сессии его не меняют.",
            modifier = Modifier.clickable(onClick = onOpen),
        )
    }
}

private fun LazyListScope.voiceSection(stt: SttSettings, vm: SettingsViewModel) {
    item(key = "voice-title") { SettingsSectionTitle("Распознавание речи (STT)") }
    item(key = "stt-enabled") {
        SettingsSwitchRow(
            title = "Использовать STT-сервер",
            checked = stt.enabled,
            onCheckedChange = { vm.setSttBoolean("enabled", it) },
        )
    }
    item(key = "stt-url") {
        SettingsTextField(
            label = "Адрес STT-сервера",
            value = stt.baseUrl,
            onValue = { vm.setSttText("base_url", it) },
            keyboardType = KeyboardType.Uri,
        )
    }
    item(key = "stt-mode-title") { SettingsNote("Что делать с записью голоса") }
    items(STT_MODES, key = { "stt-mode:${it.first}" }) { (value, label) ->
        SettingsRadioRow(
            title = label,
            selected = stt.mode == value,
            onClick = { vm.setSttText("mode", value) },
        )
    }
    item(key = "stt-text-title") { SettingsNote("Головка модели") }
    items(STT_TEXT_MODES, key = { "stt-text:${it.first}" }) { (value, label) ->
        SettingsRadioRow(
            title = label,
            selected = stt.textMode == value,
            onClick = { vm.setSttText("text_mode", value) },
        )
    }
    item(key = "stt-language") {
        SettingsTextField(
            label = "Язык",
            value = stt.language,
            onValue = { vm.setSttText("language", it) },
            supporting = "Код языка, например ru или en",
        )
    }
    item(key = "stt-auto-send") {
        SettingsSwitchRow(
            title = "Автоотправка записи",
            checked = stt.autoSend,
            onCheckedChange = { vm.setSttBoolean("auto_send", it) },
            supporting = "Запись уходит в модель сразу после распознавания",
        )
    }
    item(key = "stt-timeout") {
        SettingsNumberField(
            label = "Таймаут запроса, с",
            value = stt.timeoutS,
            onValue = { vm.setSttNumber("timeout_s", it) },
        )
    }
}

private fun LazyListScope.appCfgSection(cfg: AppCfg?) {
    item(key = "cfg-title") { SettingsSectionTitle("Озвучка и ассистент (только чтение)") }
    if (cfg == null) {
        item(key = "cfg-empty") { SettingsNote("Конфиг ПК не загружен.") }
        return
    }
    item(key = "cfg-tts") {
        SettingsRow(title = "Озвучка ответов", supporting = yesNo(cfg.ttsEnabled, "включена", "выключена"))
    }
    item(key = "cfg-muted") {
        SettingsRow(title = "Озвучка приглушена на ПК", supporting = yesNo(cfg.ttsMuted, "да", "нет"))
    }
    item(key = "cfg-stt-mode") {
        SettingsRow(
            title = "Голосовые записи в ассистенте",
            supporting = secretarySttModeLabel(cfg.secretarySttMode),
        )
    }
    item(key = "cfg-auto-send") {
        SettingsRow(
            title = "Автоотправка голоса в ассистенте",
            supporting = yesNo(cfg.secretaryAutoSendVoice, "да", "нет"),
        )
    }
    item(key = "cfg-auto-stop") {
        SettingsRow(
            title = "Авто-стоп записи",
            supporting = if (cfg.sttAutoStopMs <= 0L) "выключен" else "${cfg.sttAutoStopMs} мс",
        )
    }
    item(key = "cfg-note") {
        SettingsNote("Эти параметры меняются в десктопе Moh: у моста нет команды записи app_cfg.")
    }
}

private fun LazyListScope.deviceSection(onDevices: () -> Unit, onNotifications: () -> Unit) {
    item(key = "device-title") { SettingsSectionTitle("Устройство и уведомления") }
    item(key = "device-link") {
        SettingsRow(
            title = "Устройства и подключение",
            supporting = "Имя ПК, адрес, отпечаток, отключение",
            modifier = Modifier.clickable(onClick = onDevices),
        )
    }
    item(key = "notify-link") {
        SettingsRow(
            title = "Уведомления",
            supporting = "Категории, тихие часы, лента событий",
            modifier = Modifier.clickable(onClick = onNotifications),
        )
    }
}

@Composable
private fun LoadErrorView(message: String, onRetry: () -> Unit) {
    Column(
        modifier = Modifier.fillMaxSize().padding(24.dp),
        verticalArrangement = Arrangement.Center,
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        Text(message, style = MaterialTheme.typography.bodyLarge, color = MaterialTheme.colorScheme.onSurfaceVariant)
        Spacer(Modifier.height(16.dp))
        Button(onClick = onRetry) { Text("Повторить") }
    }
}

private fun yesNo(value: Boolean, yes: String, no: String): String = if (value) yes else no
