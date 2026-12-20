package com.moh.companion.ui.chat

import android.graphics.BitmapFactory
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.Image
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.InsertDriveFile
import androidx.compose.material.icons.filled.AudioFile
import androidx.compose.material.icons.filled.Build
import androidx.compose.material.icons.filled.CheckCircle
import androidx.compose.material.icons.filled.ErrorOutline
import androidx.compose.material.icons.filled.ExpandLess
import androidx.compose.material.icons.filled.ExpandMore
import androidx.compose.material.icons.filled.Psychology
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.mikepenz.markdown.m3.Markdown
import com.mikepenz.markdown.m3.markdownTypography
import com.moh.companion.net.dto.Attachment
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

/** Лента чата: история и живой ход. [onAnswer] — ответ на вопрос (callId, пары «вариант — текст»). */
@Composable
fun ChatTimeline(
    rows: List<ChatItem>,
    listState: LazyListState,
    onAnswer: (String, List<Pair<String, String>>) -> Unit,
    modifier: Modifier = Modifier,
) {
    LazyColumn(
        state = listState,
        modifier = modifier.fillMaxWidth(),
        contentPadding = PaddingValues(horizontal = 12.dp, vertical = 8.dp),
        verticalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        items(items = rows, key = { it.key }) { row ->
            ChatRow(row, onAnswer)
        }
    }
}

@Composable
private fun ChatRow(item: ChatItem, onAnswer: (String, List<Pair<String, String>>) -> Unit) {
    when (item) {
        is ChatItem.User -> UserBubble(item)
        is ChatItem.Answer -> AnswerBubble(item.text)
        is ChatItem.Reasoning -> ReasoningCard(item)
        is ChatItem.Tool -> ToolCard(item)
        is ChatItem.Notice -> NoticeLine(item)
        is ChatItem.Turn -> TurnLine(item.summary)
        is ChatItem.Question -> QuestionCard(item.callId, item.items, onAnswer)
        is ChatItem.Thinking -> ThinkingLine()
    }
}

/** Ответ агента: Markdown, код моноширинным шрифтом. */
@Composable
fun ChatMarkdown(text: String, modifier: Modifier = Modifier) {
    val body = MaterialTheme.typography.bodyLarge
    val mono = FontFamily.Monospace
    Markdown(
        content = text,
        modifier = modifier,
        typography = markdownTypography(
            text = body,
            paragraph = body,
            code = MaterialTheme.typography.bodyMedium.copy(fontFamily = mono),
            inlineCode = body.copy(fontFamily = mono),
        ),
    )
}

@Composable
private fun UserBubble(item: ChatItem.User) {
    Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.End) {
        Surface(
            shape = RoundedCornerShape(topStart = 16.dp, topEnd = 16.dp, bottomEnd = 4.dp, bottomStart = 16.dp),
            color = MaterialTheme.colorScheme.primaryContainer,
            contentColor = MaterialTheme.colorScheme.onPrimaryContainer,
            modifier = Modifier.widthIn(max = 320.dp),
        ) {
            Column(Modifier.padding(12.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                item.attachments.forEach { AttachmentPreview(it) }
                if (item.text.isNotEmpty()) {
                    Text(item.text, style = MaterialTheme.typography.bodyLarge)
                }
            }
        }
    }
}

@Composable
private fun AttachmentPreview(attachment: Attachment) {
    when (attachment.kind) {
        "image" -> ImageAttachment(attachment)
        "audio" -> AttachmentLabel(Icons.Filled.AudioFile, attachment.name)
        else -> AttachmentLabel(Icons.AutoMirrored.Filled.InsertDriveFile, attachment.name)
    }
}

@Composable
private fun ImageAttachment(attachment: Attachment) {
    val data = attachment.data
    val bitmap by produceState<ImageBitmap?>(initialValue = null, key1 = data) {
        value = if (data.isNullOrEmpty()) null else withContext(Dispatchers.Default) { decodeImage(data) }
    }
    val loaded = bitmap
    if (loaded != null) {
        Image(
            bitmap = loaded,
            contentDescription = attachment.name,
            contentScale = ContentScale.Fit,
            modifier = Modifier
                .heightIn(max = 220.dp)
                .clip(RoundedCornerShape(8.dp)),
        )
    } else {
        AttachmentLabel(Icons.Filled.AudioFile, attachment.name)
    }
}

/** Декодирует base64-картинку. null, если данные повреждены. */
private fun decodeImage(base64: String): ImageBitmap? = try {
    val bytes = java.util.Base64.getDecoder().decode(base64)
    BitmapFactory.decodeByteArray(bytes, 0, bytes.size)?.asImageBitmap()
} catch (e: IllegalArgumentException) {
    null
}

@Composable
private fun AttachmentLabel(icon: ImageVector, name: String) {
    Surface(
        shape = RoundedCornerShape(8.dp),
        color = MaterialTheme.colorScheme.surfaceVariant,
        contentColor = MaterialTheme.colorScheme.onSurfaceVariant,
    ) {
        Row(
            Modifier.padding(horizontal = 8.dp, vertical = 6.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Icon(icon, contentDescription = null, modifier = Modifier.size(16.dp))
            Spacer(Modifier.width(6.dp))
            Text(name, style = MaterialTheme.typography.labelMedium, maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
    }
}

@Composable
private fun AnswerBubble(text: String) {
    Surface(
        shape = RoundedCornerShape(16.dp),
        color = MaterialTheme.colorScheme.surfaceContainerHigh,
        modifier = Modifier.fillMaxWidth(),
    ) {
        Box(Modifier.padding(12.dp)) {
            ChatMarkdown(text)
        }
    }
}

@Composable
private fun ReasoningCard(item: ChatItem.Reasoning) {
    var expanded by rememberSaveable(item.key) { mutableStateOf(item.live) }
    Surface(
        shape = RoundedCornerShape(12.dp),
        color = MaterialTheme.colorScheme.surfaceContainer,
        modifier = Modifier.fillMaxWidth(),
    ) {
        Column(Modifier.padding(horizontal = 12.dp)) {
            Row(
                Modifier
                    .fillMaxWidth()
                    .heightIn(min = 48.dp)
                    .clickable(role = Role.Button) { expanded = !expanded },
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Icon(Icons.Filled.Psychology, contentDescription = null, modifier = Modifier.size(18.dp))
                Spacer(Modifier.width(8.dp))
                Text(
                    text = reasoningTitle(item),
                    style = MaterialTheme.typography.bodyMedium,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    modifier = Modifier.weight(1f),
                )
                Icon(
                    if (expanded) Icons.Filled.ExpandLess else Icons.Filled.ExpandMore,
                    contentDescription = if (expanded) "Свернуть раздумье" else "Развернуть раздумье",
                )
            }
            if (expanded) {
                Text(
                    text = item.text,
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    modifier = Modifier.padding(bottom = 12.dp),
                )
            }
        }
    }
}

private fun reasoningTitle(item: ChatItem.Reasoning): String = when {
    item.live -> "раздумье…"
    else -> {
        val base = "раздумье · ${item.text.length} симв."
        val ms = item.ms
        if (ms != null && ms > 0) "$base · ${ChatFormat.duration(ms)}" else base
    }
}

@Composable
private fun ToolCard(item: ChatItem.Tool) {
    var expanded by rememberSaveable(item.key) { mutableStateOf(false) }
    val statusColor = when {
        !item.done -> MaterialTheme.colorScheme.primary
        item.ok -> MaterialTheme.colorScheme.tertiary
        else -> MaterialTheme.colorScheme.error
    }
    Surface(
        shape = RoundedCornerShape(12.dp),
        color = MaterialTheme.colorScheme.surfaceContainer,
        border = BorderStroke(1.dp, statusColor.copy(alpha = 0.4f)),
        modifier = Modifier.fillMaxWidth(),
    ) {
        Column(Modifier.padding(horizontal = 12.dp)) {
            Row(
                Modifier
                    .fillMaxWidth()
                    .heightIn(min = 48.dp)
                    .clickable(role = Role.Button) { expanded = !expanded },
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Icon(Icons.Filled.Build, contentDescription = null, modifier = Modifier.size(18.dp), tint = statusColor)
                Spacer(Modifier.width(8.dp))
                Text(
                    text = item.name,
                    style = MaterialTheme.typography.labelLarge,
                    fontFamily = FontFamily.Monospace,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier.weight(1f),
                )
                ToolStatus(item, statusColor)
                Icon(
                    if (expanded) Icons.Filled.ExpandLess else Icons.Filled.ExpandMore,
                    contentDescription = if (expanded) "Свернуть вызов инструмента" else "Развернуть вызов инструмента",
                )
            }
            if (expanded) {
                if (item.arguments.isNotEmpty()) {
                    Text(
                        text = ChatFormat.short(item.arguments, 600),
                        style = MaterialTheme.typography.bodySmall,
                        fontFamily = FontFamily.Monospace,
                        modifier = Modifier.padding(bottom = 6.dp),
                    )
                }
                if (item.done && item.output.isNotEmpty()) {
                    Text(
                        text = ChatFormat.short(item.output, 1200),
                        style = MaterialTheme.typography.bodySmall,
                        fontFamily = FontFamily.Monospace,
                        modifier = Modifier.padding(bottom = 12.dp),
                    )
                }
            }
        }
    }
}

@Composable
private fun ToolStatus(item: ChatItem.Tool, color: Color) {
    if (!item.done) {
        CircularProgressIndicator(Modifier.size(14.dp), strokeWidth = 2.dp, color = color)
        return
    }
    val ms = ChatFormat.duration(item.ms)
    if (ms.isNotEmpty()) {
        Text(ms, style = MaterialTheme.typography.labelSmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
        Spacer(Modifier.width(6.dp))
    }
    Icon(
        if (item.ok) Icons.Filled.CheckCircle else Icons.Filled.ErrorOutline,
        contentDescription = if (item.ok) "Выполнено" else "Ошибка",
        modifier = Modifier.size(16.dp),
        tint = color,
    )
}

@Composable
private fun NoticeLine(item: ChatItem.Notice) {
    Text(
        text = item.text,
        style = MaterialTheme.typography.bodySmall,
        color = MaterialTheme.colorScheme.onSurfaceVariant,
        textAlign = TextAlign.Center,
        modifier = Modifier
            .fillMaxWidth()
            .padding(vertical = 4.dp),
    )
}

@Composable
private fun TurnLine(summary: TurnSummary) {
    val parts = buildList {
        if (summary.totalMs > 0) add("⏱ ${ChatFormat.duration(summary.totalMs)}")
        if (summary.completionTokens > 0) add("▣ ${summary.completionTokens} ток")
        if (summary.rounds > 0) add("↻ ${summary.rounds}")
        if (summary.toolCalls > 0) add("🔧 ${summary.toolCalls}")
    }
    if (parts.isEmpty()) return
    Text(
        text = parts.joinToString(" · "),
        style = MaterialTheme.typography.bodySmall,
        color = MaterialTheme.colorScheme.onSurfaceVariant,
        textAlign = TextAlign.Center,
        modifier = Modifier.fillMaxWidth(),
    )
}

@Composable
private fun ThinkingLine() {
    Row(verticalAlignment = Alignment.CenterVertically) {
        CircularProgressIndicator(Modifier.size(16.dp), strokeWidth = 2.dp)
        Spacer(Modifier.width(8.dp))
        Text(
            "думает…",
            style = MaterialTheme.typography.bodySmall,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
    }
}
