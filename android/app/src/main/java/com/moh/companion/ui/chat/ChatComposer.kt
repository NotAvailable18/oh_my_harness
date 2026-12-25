package com.moh.companion.ui.chat

import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.InsertDriveFile
import androidx.compose.material.icons.automirrored.filled.Send
import androidx.compose.material.icons.filled.AttachFile
import androidx.compose.material.icons.filled.AudioFile
import androidx.compose.material.icons.filled.Bolt
import androidx.compose.material.icons.filled.Close
import androidx.compose.material.icons.filled.Group
import androidx.compose.material.icons.filled.Image
import androidx.compose.material.icons.filled.Mic
import androidx.compose.material.icons.filled.Psychology
import androidx.compose.material.icons.filled.Stop
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.painterResource
import com.moh.companion.R
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.moh.companion.net.dto.Attachment

/** Состояние пикера раздумий для композера (молния/мозг + уровни активной модели). */
data class ComposerReasoning(
    val enabled: Boolean,
    val boltOn: Boolean,
    val brainOn: Boolean,
    val selected: String?,
    val levels: List<Pair<String, String>>,
    val note: String,
)

/**
 * Композер: вложения, поле ввода, отправка и «Стоп» во время хода.
 * Ряд кнопок над полем: «командная работа», молния/мозг (раздумья), микрофон.
 */
@Composable
fun ChatComposer(
    input: String,
    onInputChange: (String) -> Unit,
    attachments: List<Attachment>,
    onRemoveAttachment: (Int) -> Unit,
    running: Boolean,
    enabled: Boolean,
    onSend: () -> Unit,
    onStop: () -> Unit,
    pickers: AttachmentPickers,
    modifier: Modifier = Modifier,
    teamWorkOn: Boolean? = null,
    onToggleTeamWork: (() -> Unit)? = null,
    reasoning: ComposerReasoning? = null,
    onReasoningLevel: (String?) -> Unit = {},
    onReasoningEnabled: (Boolean) -> Unit = {},
    recording: Boolean = false,
    recordSeconds: Int = 0,
    onMic: (() -> Unit)? = null,
    queue: List<QueuedMessage> = emptyList(),
    onRemoveQueued: (String) -> Unit = {},
    onSendNow: (QueuedMessage) -> Unit = {},
) {
    val canSend = enabled && (input.isNotBlank() || attachments.isNotEmpty())
    val showButtonRow = teamWorkOn != null || reasoning != null || onMic != null || recording
    Surface(
        color = MaterialTheme.colorScheme.surface,
        tonalElevation = 2.dp,
        modifier = modifier.fillMaxWidth(),
    ) {
        Column(Modifier.padding(horizontal = 8.dp, vertical = 6.dp)) {
            if (queue.isNotEmpty()) {
                Row(
                    Modifier
                        .horizontalScroll(rememberScrollState())
                        .padding(bottom = 6.dp),
                    horizontalArrangement = Arrangement.spacedBy(6.dp),
                ) {
                    queue.forEach { item ->
                        Surface(
                            shape = RoundedCornerShape(12.dp),
                            color = MaterialTheme.colorScheme.secondaryContainer,
                            contentColor = MaterialTheme.colorScheme.onSecondaryContainer,
                        ) {
                            Row(verticalAlignment = Alignment.CenterVertically) {
                                Text(
                                    text = item.text.ifBlank { item.attachments.firstOrNull()?.name ?: "…" },
                                    style = MaterialTheme.typography.labelSmall,
                                    maxLines = 1,
                                    overflow = TextOverflow.Ellipsis,
                                    modifier = Modifier.width(120.dp).padding(start = 8.dp),
                                )
                                IconButton(onClick = { onSendNow(item) }, modifier = Modifier.size(28.dp)) {
                                    Icon(painterResource(R.drawable.ic_composer_zap), contentDescription = "Отправить сейчас", modifier = Modifier.size(14.dp))
                                }
                                IconButton(onClick = { onRemoveQueued(item.id) }, modifier = Modifier.size(28.dp)) {
                                    Icon(Icons.Filled.Close, contentDescription = "Убрать из очереди", modifier = Modifier.size(14.dp))
                                }
                            }
                        }
                    }
                }
            }
            if (attachments.isNotEmpty()) {
                Row(
                    Modifier
                        .fillMaxWidth()
                        .horizontalScroll(rememberScrollState())
                        .padding(bottom = 4.dp),
                ) {
                    attachments.forEachIndexed { index, attachment ->
                        AttachmentChip(attachment, onRemove = { onRemoveAttachment(index) })
                        Spacer(Modifier.width(6.dp))
                    }
                }
            }
            if (showButtonRow) {
                Row(verticalAlignment = Alignment.CenterVertically, modifier = Modifier.padding(bottom = 2.dp)) {
                    if (teamWorkOn != null && onToggleTeamWork != null) {
                        IconButton(onClick = onToggleTeamWork, enabled = enabled) {
                            Icon(
                                painterResource(R.drawable.ic_composer_usergroup),
                                contentDescription = if (teamWorkOn) "Командная работа: включена" else "Командная работа: выключена",
                                tint = if (teamWorkOn) {
                                    MaterialTheme.colorScheme.primary
                                } else {
                                    MaterialTheme.colorScheme.onSurfaceVariant
                                },
                            )
                        }
                    }
                    if (reasoning != null) {
                        // Молния = раздумья выключены для этой модели
                        IconButton(
                            onClick = { onReasoningLevel("off") },
                            enabled = enabled && reasoning.enabled,
                        ) {
                            Icon(
                                painterResource(R.drawable.ic_composer_zap),
                                contentDescription = "Без раздумий",
                                tint = if (reasoning.boltOn) {
                                    MaterialTheme.colorScheme.primary
                                } else {
                                    MaterialTheme.colorScheme.onSurfaceVariant
                                },
                            )
                        }
                        ReasoningBrain(reasoning, onReasoningLevel, onReasoningEnabled, enabled)
                    }
                    Spacer(Modifier.weight(1f))
                    if (recording) {
                        Text(
                            text = "● ${recordSeconds} с",
                            style = MaterialTheme.typography.labelMedium,
                            color = MaterialTheme.colorScheme.error,
                            modifier = Modifier.padding(end = 4.dp),
                        )
                    }
                    if (onMic != null) {
                        IconButton(onClick = onMic, enabled = enabled || recording) {
                            Icon(
                                if (recording) painterResource(R.drawable.ic_composer_stop) else painterResource(R.drawable.ic_composer_mic),
                                contentDescription = if (recording) "Остановить запись" else "Записать голосовое сообщение",
                                tint = if (recording) MaterialTheme.colorScheme.error else MaterialTheme.colorScheme.onSurfaceVariant,
                            )
                        }
                    }
                }
            }
            Row(verticalAlignment = Alignment.Bottom) {
                AttachMenu(pickers, enabled = enabled && !running)
                OutlinedTextField(
                    value = input,
                    onValueChange = onInputChange,
                    placeholder = { Text("Сообщение…") },
                    enabled = enabled,
                    maxLines = 5,
                    shape = RoundedCornerShape(24.dp),
                    modifier = Modifier.weight(1f),
                )
                if (running) {
                    IconButton(onClick = onStop) {
                        Icon(painterResource(R.drawable.ic_composer_stop), contentDescription = "Остановить ход")
                    }
                } else {
                    IconButton(onClick = onSend, enabled = canSend) {
                        Icon(painterResource(R.drawable.ic_composer_send), contentDescription = "Отправить")
                    }
                }
            }
        }
    }
}

/**
 * Кнопка «мозг»: при выключенных раздумиях включает их (или возвращает уровень),
 * при включённых — открывает меню уровней. «Авто» убирает выбор — решает модель.
 */
@Composable
private fun ReasoningBrain(
    reasoning: ComposerReasoning,
    onLevel: (String?) -> Unit,
    onEnabled: (Boolean) -> Unit,
    enabled: Boolean,
) {
    var menu by remember { mutableStateOf(false) }
    Box {
        IconButton(
            onClick = {
                if (!reasoning.enabled) {
                    onEnabled(true)
                } else if (!reasoning.brainOn) {
                    // возврат к прежнему выбору: сохранённый уровень (не «off») или первый из списка
                    val prev = reasoning.selected?.takeIf { it.isNotBlank() && it != "off" }
                    onLevel(prev ?: reasoning.levels.firstOrNull()?.second)
                } else {
                    menu = true
                }
            },
            enabled = enabled,
        ) {
            Icon(
                painterResource(R.drawable.ic_composer_brain),
                contentDescription = "Раздумья: ${if (reasoning.brainOn) "включены" else "выключены"}",
                tint = if (reasoning.brainOn) {
                    MaterialTheme.colorScheme.primary
                } else {
                    MaterialTheme.colorScheme.onSurfaceVariant
                },
            )
        }
        DropdownMenu(expanded = menu, onDismissRequest = { menu = false }) {
            DropdownMenuItem(
                text = { Text(reasoning.note, style = MaterialTheme.typography.labelSmall) },
                onClick = { menu = false },
                enabled = false,
            )
            DropdownMenuItem(
                text = { Text("Авто — решает модель") },
                onClick = {
                    menu = false
                    onLevel(null)
                },
            )
            reasoning.levels.forEach { (level, apiValue) ->
                DropdownMenuItem(
                    text = { Text(level) },
                    onClick = {
                        menu = false
                        onLevel(apiValue)
                    },
                )
            }
        }
    }
}

@Composable
private fun AttachMenu(pickers: AttachmentPickers, enabled: Boolean) {
    var open by remember { mutableStateOf(false) }
    Box {
        IconButton(onClick = { open = true }, enabled = enabled) {
            Icon(painterResource(R.drawable.ic_composer_paperclip), contentDescription = "Прикрепить файл")
        }
        DropdownMenu(expanded = open, onDismissRequest = { open = false }) {
            DropdownMenuItem(
                text = { Text("Фото") },
                leadingIcon = { Icon(Icons.Filled.Image, contentDescription = null) },
                onClick = {
                    open = false
                    pickers.photo()
                },
            )
            DropdownMenuItem(
                text = { Text("Аудио") },
                leadingIcon = { Icon(Icons.Filled.AudioFile, contentDescription = null) },
                onClick = {
                    open = false
                    pickers.audio()
                },
            )
            DropdownMenuItem(
                text = { Text("Текстовый файл") },
                leadingIcon = { Icon(Icons.AutoMirrored.Filled.InsertDriveFile, contentDescription = null) },
                onClick = {
                    open = false
                    pickers.text()
                },
            )
        }
    }
}

@Composable
private fun AttachmentChip(attachment: Attachment, onRemove: () -> Unit) {
    Surface(
        shape = RoundedCornerShape(16.dp),
        color = MaterialTheme.colorScheme.surfaceVariant,
        contentColor = MaterialTheme.colorScheme.onSurfaceVariant,
    ) {
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.Start) {
            Spacer(Modifier.width(10.dp))
            Text(
                text = attachment.name,
                style = MaterialTheme.typography.labelMedium,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
                modifier = Modifier.width(140.dp),
            )
            IconButton(onClick = onRemove) {
                Icon(
                    Icons.Filled.Close,
                    contentDescription = "Убрать вложение «${attachment.name}»",
                    modifier = Modifier.size(18.dp),
                )
            }
        }
    }
}
