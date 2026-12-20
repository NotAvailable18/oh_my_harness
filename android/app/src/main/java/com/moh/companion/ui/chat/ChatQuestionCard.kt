package com.moh.companion.ui.chat

import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Button
import androidx.compose.material3.FilledTonalButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.snapshots.SnapshotStateMap
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.unit.dp

/**
 * Карточка вопроса ask_user. Одиночный и множественный выбор, свой вариант.
 * Закрытый на другом клиенте вопрос (все варианты с ответом) гаснет и не принимает ввод.
 */
@Composable
fun QuestionCard(
    callId: String,
    items: List<LiveQuestionItem>,
    onAnswer: (String, List<Pair<String, String>>) -> Unit,
) {
    val picked = remember(callId) { mutableStateMapOf<String, List<String>>() }
    val custom = remember(callId) { mutableStateMapOf<String, String>() }
    val closed = items.isNotEmpty() && items.all { it.answer != null }
    val unanswered = items.filter { it.answer == null }
    val pending: List<Pair<String, String>> = unanswered.mapNotNull { entry ->
        ChatLogic.composeAnswer(picked[entry.item.id].orEmpty(), custom[entry.item.id].orEmpty())
            ?.let { entry.item.id to it }
    }
    val canSend = !closed && unanswered.isNotEmpty() && pending.size == unanswered.size

    Surface(
        shape = RoundedCornerShape(16.dp),
        color = MaterialTheme.colorScheme.surfaceContainerHigh,
        border = BorderStroke(1.dp, MaterialTheme.colorScheme.outlineVariant),
        modifier = Modifier
            .fillMaxWidth()
            .alpha(if (closed) 0.5f else 1f),
    ) {
        Column(Modifier.padding(12.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
            Text(
                text = if (closed) "Вопрос закрыт" else "Агент ждёт ответа",
                style = MaterialTheme.typography.labelLarge,
                color = MaterialTheme.colorScheme.primary,
            )
            items.forEach { entry ->
                QuestionItemBlock(entry, picked, custom)
            }
            if (!closed) {
                Button(
                    onClick = { onAnswer(callId, pending) },
                    enabled = canSend,
                    modifier = Modifier.heightIn(min = 48.dp),
                ) {
                    Text(if (items.size > 1) "Ответить на всё" else "Ответить")
                }
            }
        }
    }
}

@Composable
private fun QuestionItemBlock(
    entry: LiveQuestionItem,
    picked: SnapshotStateMap<String, List<String>>,
    custom: SnapshotStateMap<String, String>,
) {
    val id = entry.item.id
    val answer = entry.answer
    Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
        Text(
            text = "❓ ${entry.item.question}",
            style = MaterialTheme.typography.titleSmall,
        )
        if (answer != null) {
            Text(
                text = "→ $answer",
                style = MaterialTheme.typography.bodyMedium,
                color = MaterialTheme.colorScheme.tertiary,
            )
            return@Column
        }
        val current = picked[id].orEmpty()
        entry.item.options.forEach { option ->
            val selected = option in current
            val onClick = {
                val next = when {
                    !entry.item.multi -> listOf(option)
                    selected -> current - option
                    else -> current + option
                }
                picked[id] = next
            }
            if (selected) {
                FilledTonalButton(
                    onClick = onClick,
                    modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp),
                ) {
                    Text(option)
                }
            } else {
                OutlinedButton(
                    onClick = onClick,
                    modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp),
                ) {
                    Text(option)
                }
            }
        }
        OutlinedTextField(
            value = custom[id].orEmpty(),
            onValueChange = { custom[id] = it },
            placeholder = { Text("Свой вариант…") },
            singleLine = true,
            modifier = Modifier.fillMaxWidth(),
        )
    }
}
