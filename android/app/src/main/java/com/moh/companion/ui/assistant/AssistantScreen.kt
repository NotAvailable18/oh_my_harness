package com.moh.companion.ui.assistant

import android.Manifest
import android.content.pm.PackageManager
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.background
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.Send
import androidx.compose.material.icons.automirrored.filled.VolumeOff
import androidx.compose.material.icons.automirrored.filled.VolumeUp
import androidx.compose.material.icons.filled.Close
import androidx.compose.material.icons.filled.DeleteSweep
import androidx.compose.material.icons.filled.FiberManualRecord
import androidx.compose.material.icons.filled.Mic
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.AssistChip
import androidx.compose.material3.Card
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Surface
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
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.core.content.ContextCompat
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewmodel.compose.viewModel
import com.mikepenz.markdown.m3.Markdown
import com.moh.companion.net.dto.SecretaryMessage
import com.moh.companion.ui.LocalAppContainer
import com.moh.companion.ui.nav.DeepLink
import com.moh.companion.ui.nav.DeepLinkBus

/**
 * Вкладка «Ассистент»: чат секретаря (scope = mobile). Голос — удержание кнопки микрофона,
 * озвучка — тумблер в шапке, очистка журнала — с подтверждением.
 */
@Composable
fun AssistantScreen() {
    val container = LocalAppContainer.current
    val context = LocalContext.current
    val vm: AssistantViewModel = viewModel(factory = AssistantViewModel.factory(container, context.applicationContext))
    val state by vm.state.collectAsStateWithLifecycle()
    val link by DeepLinkBus.pending.collectAsStateWithLifecycle()

    var showRationale by remember { mutableStateOf(false) }
    val micPermission = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { granted ->
        if (!granted) vm.reportMicDenied()
    }

    LaunchedEffect(Unit) { vm.refresh() }
    LaunchedEffect(link) {
        if (link is DeepLink.Assistant) {
            vm.refresh()
            DeepLinkBus.consume()
        }
    }

    // Удержание: разрешение проверяем при каждом нажатии; без него показываем обоснование
    val micModifier = Modifier.pointerInput(state.canRecord) {
        detectTapGestures(
            onPress = {
                if (state.canRecord) {
                    val granted = ContextCompat.checkSelfPermission(context, Manifest.permission.RECORD_AUDIO) ==
                        PackageManager.PERMISSION_GRANTED
                    if (granted) {
                        vm.startVoice()
                        var released = false
                        try {
                            released = tryAwaitRelease()
                        } finally {
                            vm.stopVoice(cancelled = !released)
                        }
                    } else {
                        showRationale = true
                    }
                }
            },
        )
    }

    Scaffold(
        topBar = {
            TopAppBar(
                title = { Text("Ассистент") },
                actions = {
                    IconButton(onClick = { vm.setTtsOn(!state.ttsOn) }) {
                        Icon(
                            imageVector = if (state.ttsOn) Icons.AutoMirrored.Filled.VolumeUp else Icons.AutoMirrored.Filled.VolumeOff,
                            contentDescription = if (state.ttsOn) "Озвучка включена, выключить" else "Озвучка выключена, включить",
                        )
                    }
                    IconButton(onClick = { vm.setConfirmClear(true) }) {
                        Icon(Icons.Filled.DeleteSweep, contentDescription = "Очистить чат ассистента")
                    }
                },
            )
        },
    ) { padding ->
        Column(Modifier.fillMaxSize().padding(padding)) {
            StatusLines(state)
            state.error?.let { ErrorBanner(text = it, onDismiss = vm::dismissError) }
            MessageList(
                state = state,
                onSpeak = vm::speak,
                modifier = Modifier.weight(1f).fillMaxWidth(),
            )
            if (state.recording) RecordingBar(seconds = state.recordSeconds)
            if (state.transcribing) TranscribingBar()
            Composer(
                state = state,
                onInput = vm::setInput,
                onSend = vm::send,
                micModifier = micModifier,
            )
        }
    }

    if (showRationale) {
        AlertDialog(
            onDismissRequest = { showRationale = false },
            title = { Text("Доступ к микрофону") },
            text = {
                Text(
                    "Чтобы продиктовать сообщение, Moh запишет голос с микрофона. " +
                        "Запись отправляется на ПК только для распознавания и не сохраняется на телефоне.",
                )
            },
            confirmButton = {
                TextButton(onClick = {
                    showRationale = false
                    micPermission.launch(Manifest.permission.RECORD_AUDIO)
                }) { Text("Разрешить") }
            },
            dismissButton = {
                TextButton(onClick = { showRationale = false }) { Text("Не сейчас") }
            },
        )
    }

    if (state.confirmClear) {
        AlertDialog(
            onDismissRequest = { vm.setConfirmClear(false) },
            title = { Text("Очистить чат?") },
            text = { Text("Журнал ассистента этого телефона будет удалён. Задачи и заметки не затрагиваются.") },
            confirmButton = { TextButton(onClick = vm::clearHistory) { Text("Очистить") } },
            dismissButton = { TextButton(onClick = { vm.setConfirmClear(false) }) { Text("Отмена") } },
        )
    }
}

/** Доступность распознавания и, если известно, ограничения озвучки на ПК (только для показа). */
@Composable
private fun StatusLines(state: AssistantUiState) {
    val sttText = when (val stt = state.stt) {
        SttAvailability.Checking -> "Распознавание: проверяем…"
        is SttAvailability.Available ->
            if (stt.detail.isEmpty()) "Распознавание: доступно" else "Распознавание: доступно · ${stt.detail}"
        is SttAvailability.Unavailable -> "Распознавание недоступно: ${stt.reason}"
    }
    val cfg = state.cfg
    val ttsNote = when {
        cfg == null -> null
        !cfg.ttsEnabled -> "Озвучка на ПК выключена. Изменить её можно только на ПК."
        cfg.ttsMuted -> "На ПК включён mute, озвучка на телефоне приглушена. Изменить можно только на ПК."
        else -> null
    }
    Column(Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 4.dp)) {
        Text(
            text = sttText,
            style = MaterialTheme.typography.labelMedium,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
        if (ttsNote != null) {
            Text(
                text = ttsNote,
                style = MaterialTheme.typography.labelMedium,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
        }
    }
}

@Composable
private fun ErrorBanner(text: String, onDismiss: () -> Unit) {
    Card(
        colors = CardDefaults.cardColors(containerColor = MaterialTheme.colorScheme.errorContainer),
        modifier = Modifier.fillMaxWidth().padding(horizontal = 12.dp, vertical = 4.dp),
    ) {
        Row(verticalAlignment = Alignment.CenterVertically, modifier = Modifier.padding(start = 12.dp)) {
            Text(
                text = text,
                color = MaterialTheme.colorScheme.onErrorContainer,
                style = MaterialTheme.typography.bodyMedium,
                modifier = Modifier.weight(1f),
            )
            IconButton(onClick = onDismiss) {
                Icon(Icons.Filled.Close, contentDescription = "Скрыть ошибку")
            }
        }
    }
}

@Composable
private fun MessageList(
    state: AssistantUiState,
    onSpeak: (String) -> Unit,
    modifier: Modifier = Modifier,
) {
    val listState = rememberLazyListState()
    val hasContent = state.messages.isNotEmpty() || state.pendingUser != null || state.stream.isNotEmpty() || state.running
    LaunchedEffect(state.messages.size, state.pendingUser, state.stream.length, state.running) {
        val last = listState.layoutInfo.totalItemsCount - 1
        if (last >= 0) listState.animateScrollToItem(last)
    }
    Box(modifier = modifier, contentAlignment = Alignment.Center) {
        when {
            state.loading && !hasContent -> CircularProgressIndicator()
            !hasContent -> Text(
                text = "Попроси завести задачу, заметку или запустить что-нибудь. " +
                    "Это отдельный ассистент — не путается с десктопным.",
                style = MaterialTheme.typography.bodyMedium,
                textAlign = TextAlign.Center,
                modifier = Modifier.padding(24.dp),
            )
            else -> LazyColumn(
                state = listState,
                modifier = Modifier.fillMaxSize(),
                contentPadding = PaddingValues(12.dp),
                verticalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                items(state.messages, key = { it.id }) { message ->
                    MessageItem(message = message, ttsEffective = state.ttsEffective, onSpeak = onSpeak)
                }
                state.pendingUser?.let { text ->
                    item(key = "pending") {
                        Bubble(fromUser = true, text = text, attachments = emptyList(), speakable = false, onSpeak = {})
                    }
                }
                if (state.stream.isNotEmpty()) {
                    item(key = "stream") {
                        Bubble(
                            fromUser = false,
                            text = state.stream + " ▌",
                            attachments = emptyList(),
                            speakable = false,
                            onSpeak = {},
                        )
                    }
                } else if (state.running) {
                    item(key = "thinking") { Thinking() }
                }
            }
        }
    }
}

@Composable
private fun MessageItem(message: SecretaryMessage, ttsEffective: Boolean, onSpeak: (String) -> Unit) {
    val fromUser = message.role == "user"
    val body = MessageText.split(message.content)
    Bubble(
        fromUser = fromUser,
        text = body.text,
        attachments = body.attachments,
        speakable = !fromUser && ttsEffective && body.text.isNotBlank(),
        onSpeak = { onSpeak(body.text) },
    )
}

@Composable
private fun Bubble(
    fromUser: Boolean,
    text: String,
    attachments: List<String>,
    speakable: Boolean,
    onSpeak: () -> Unit,
) {
    val colors = MaterialTheme.colorScheme
    Column(Modifier.fillMaxWidth(), horizontalAlignment = if (fromUser) Alignment.End else Alignment.Start) {
        Surface(
            color = if (fromUser) colors.primaryContainer else colors.surfaceContainerHigh,
            contentColor = if (fromUser) colors.onPrimaryContainer else colors.onSurface,
            shape = RoundedCornerShape(16.dp),
            modifier = Modifier.widthIn(max = 560.dp),
        ) {
            Column(Modifier.padding(12.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                if (text.isNotBlank()) {
                    if (fromUser) {
                        Text(text = text, style = MaterialTheme.typography.bodyLarge)
                    } else {
                        Markdown(content = text)
                    }
                }
                attachments.forEach { name ->
                    AssistChip(
                        onClick = {},
                        label = { Text(name) },
                        leadingIcon = {
                            Icon(Icons.Filled.Mic, contentDescription = "Голосовая запись", modifier = Modifier.size(18.dp))
                        },
                    )
                }
            }
        }
        if (speakable) {
            IconButton(onClick = onSpeak) {
                Icon(Icons.AutoMirrored.Filled.VolumeUp, contentDescription = "Озвучить ответ")
            }
        }
    }
}

@Composable
private fun Thinking() {
    Row(Modifier.padding(start = 4.dp), verticalAlignment = Alignment.CenterVertically) {
        CircularProgressIndicator(modifier = Modifier.size(16.dp), strokeWidth = 2.dp)
        Spacer(Modifier.width(8.dp))
        Text("думает…", style = MaterialTheme.typography.bodyMedium)
    }
}

@Composable
private fun RecordingBar(seconds: Int) {
    Row(
        Modifier
            .fillMaxWidth()
            .background(MaterialTheme.colorScheme.errorContainer)
            .padding(horizontal = 16.dp, vertical = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Icon(
            Icons.Filled.FiberManualRecord,
            contentDescription = null,
            tint = MaterialTheme.colorScheme.error,
            modifier = Modifier.size(12.dp),
        )
        Spacer(Modifier.width(8.dp))
        Text(
            "Запись… $seconds с. Отпустите кнопку, чтобы распознать.",
            style = MaterialTheme.typography.bodyMedium,
            color = MaterialTheme.colorScheme.onErrorContainer,
        )
    }
}

@Composable
private fun TranscribingBar() {
    Row(
        Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        CircularProgressIndicator(modifier = Modifier.size(16.dp), strokeWidth = 2.dp)
        Spacer(Modifier.width(8.dp))
        Text("Распознаю речь…", style = MaterialTheme.typography.bodyMedium)
    }
}

@Composable
private fun Composer(
    state: AssistantUiState,
    onInput: (String) -> Unit,
    onSend: () -> Unit,
    micModifier: Modifier,
) {
    Row(
        Modifier.fillMaxWidth().padding(horizontal = 8.dp, vertical = 8.dp),
        verticalAlignment = Alignment.Bottom,
    ) {
        OutlinedTextField(
            value = state.input,
            onValueChange = onInput,
            modifier = Modifier.weight(1f),
            placeholder = { Text("Ассистенту: «создай задачу …»") },
            maxLines = 4,
            enabled = !state.recording && !state.transcribing,
            keyboardOptions = KeyboardOptions(imeAction = ImeAction.Send),
            keyboardActions = KeyboardActions(onSend = { if (state.canSend) onSend() }),
        )
        IconButton(onClick = {}, enabled = state.canRecord, modifier = micModifier) {
            Icon(Icons.Filled.Mic, contentDescription = "Удерживайте, чтобы продиктовать")
        }
        IconButton(onClick = onSend, enabled = state.canSend) {
            Icon(Icons.AutoMirrored.Filled.Send, contentDescription = "Отправить")
        }
    }
}
