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
import androidx.compose.foundation.layout.height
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
import androidx.compose.material.icons.filled.AttachFile
import androidx.compose.material.icons.filled.Build
import androidx.compose.material.icons.filled.CheckCircle
import androidx.compose.material.icons.filled.Description
import androidx.compose.material.icons.filled.Edit
import androidx.compose.material.icons.filled.ErrorOutline
import androidx.compose.material.icons.filled.ExpandLess
import androidx.compose.material.icons.filled.ExpandMore
import androidx.compose.material.icons.filled.FolderOpen
import androidx.compose.material.icons.filled.Image
import androidx.compose.material.icons.filled.List
import androidx.compose.material.icons.filled.Psychology
import androidx.compose.material.icons.filled.QuestionAnswer
import androidx.compose.material.icons.filled.Terminal
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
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
import coil3.compose.AsyncImage
import com.moh.companion.net.dto.Attachment
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.contentOrNull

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
        is ChatItem.Answer -> AnswerBubble(item)
        is ChatItem.Reasoning -> ReasoningCard(item)
        is ChatItem.Tool -> ToolCard(item)
        is ChatItem.Notice -> NoticeLine(item)
        is ChatItem.Turn -> TurnLine(item.summary)
        is ChatItem.Question -> QuestionCard(item.callId, item.items, onAnswer)
        is ChatItem.Thinking -> ThinkingLine()
    }
}

/** Ответ агента: Markdown, код моноширинным шрифтом, картинки отдельными блоками. */
@Composable
fun ChatMarkdown(text: String, modifier: Modifier = Modifier) {
    // модель иногда отдаёт карточки dsh-ui сырым JSON без фенса — распознаём и рисуем
    val trimmed = text.trim()
    if (trimmed.startsWith("{") && trimmed.contains("\"items\"")) {
        val ok = try {
            (Json.parseToJsonElement(trimmed) as? kotlinx.serialization.json.JsonObject)?.get("items") is JsonArray
        } catch (e: Exception) {
            false
        }
        if (ok) {
            GenuiFence(trimmed)
            return
        }
    }
    Column(modifier) {
        markdownParts(text).forEach { part ->
            when (part) {
                is MdPart.Text -> MarkdownBody(part.text)
                is MdPart.Image -> MarkdownImage(part.alt, part.url)
                is MdPart.Genui -> GenuiFence(part.json)
            }
        }
    }
}

private sealed interface MdPart {
    data class Text(val text: String) : MdPart
    data class Image(val alt: String, val url: String) : MdPart
    data class Genui(val json: String) : MdPart
}

private val MD_IMAGE = Regex("""!\[([^\]]*)\]\(\s*([^)\s]+)\s*\)""")
private val MD_GENUFENCE = Regex("```dsh-ui\\s*\\n?(.*?)\\n?```", RegexOption.DOT_MATCHES_ALL)

@Composable
private fun markdownParts(text: String): List<MdPart> = remember(text) {
    val out = ArrayList<MdPart>()
    var pos = 0
    // фенсы dsh-ui и картинки в порядке появления в тексте
    data class Hit(val start: Int, val end: Int, val kind: String, val body: String)
    val hits = buildList {
        MD_IMAGE.findAll(text).forEach { m ->
            add(Hit(m.range.first, m.range.last + 1, "image", m.groupValues[1] + "|" + m.groupValues[2]))
        }
        MD_GENUFENCE.findAll(text).forEach { m ->
            add(Hit(m.range.first, m.range.last + 1, "genui", m.groupValues[1]))
        }
    }.sortedBy { it.start }
    hits.forEach { hit ->
        if (hit.start < pos) return@forEach // пересечений не бывает, страховка
        if (hit.start > pos) out.add(MdPart.Text(text.substring(pos, hit.start)))
        when (hit.kind) {
            "image" -> {
                val (alt, url) = hit.body.split('|', limit = 2).let { it[0] to it.getOrElse(1) { "" } }
                out.add(MdPart.Image(alt, url))
            }
            else -> out.add(MdPart.Genui(hit.body))
        }
        pos = hit.end
    }
    if (pos < text.length) out.add(MdPart.Text(text.substring(pos)))
    out
}

@Composable
private fun MarkdownBody(text: String) {
    val body = MaterialTheme.typography.bodyLarge
    val mono = FontFamily.Monospace
    Markdown(
        content = text,
        typography = markdownTypography(
            text = body,
            paragraph = body,
            code = MaterialTheme.typography.bodyMedium.copy(fontFamily = mono),
            inlineCode = body.copy(fontFamily = mono),
        ),
    )
}

/** Картинка из ответа: data: декодируем сами, остальное тянет Coil. */
/**
 * Фенс ```dsh-ui``` из ответа: карточки (callout/list/badge/keyvalue/table/steps).
 * Десктоп рисует их нативно; телефон — упрощённо, но читаемо, без сырого JSON.
 */
@Composable
private fun GenuiFence(json: String) {
    val root = try {
        Json.parseToJsonElement(json) as? kotlinx.serialization.json.JsonObject
    } catch (e: Exception) {
        null
    }
    val items = (root?.get("items") as? JsonArray) ?: return
    Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
        items.forEach { el ->
            val obj = el as? kotlinx.serialization.json.JsonObject ?: return@forEach
            when (obj.str("type")) {
                "callout" -> {
                    val tone = obj.str("tone")
                    val bg = when (tone) {
                        "warn" -> MaterialTheme.colorScheme.errorContainer
                        "info" -> MaterialTheme.colorScheme.primaryContainer
                        "ok", "success" -> MaterialTheme.colorScheme.tertiaryContainer
                        else -> MaterialTheme.colorScheme.surfaceContainerHigh
                    }
                    Surface(shape = RoundedCornerShape(12.dp), color = bg, modifier = Modifier.fillMaxWidth()) {
                        Column(Modifier.padding(10.dp)) {
                            obj.str("title")?.let {
                                Text(it, style = MaterialTheme.typography.labelLarge)
                            }
                            obj.str("content")?.let {
                                Text(it, style = MaterialTheme.typography.bodyMedium, modifier = Modifier.padding(top = 4.dp))
                            }
                        }
                    }
                }
                "list" -> {
                    val list = obj.get("items") as? JsonArray ?: return@forEach
                    Column(Modifier.padding(horizontal = 4.dp)) {
                        list.forEach { li ->
                            val s = li.toString().trim('"')
                            Row(Modifier.padding(vertical = 2.dp)) {
                                Text("• ", style = MaterialTheme.typography.bodyMedium)
                                Text(s, style = MaterialTheme.typography.bodyMedium)
                            }
                        }
                    }
                }
                "badge" -> {
                    val label = obj.str("label") ?: return@forEach
                    Surface(shape = RoundedCornerShape(8.dp), color = MaterialTheme.colorScheme.surfaceContainerHigh) {
                        Text(label, style = MaterialTheme.typography.labelMedium, modifier = Modifier.padding(horizontal = 10.dp, vertical = 4.dp))
                    }
                }
                "keyvalue" -> {
                    val pairs = obj.get("pairs") as? JsonArray ?: return@forEach
                    Column(Modifier.padding(horizontal = 4.dp)) {
                        pairs.forEach { p ->
                            val po = p as? kotlinx.serialization.json.JsonObject ?: return@forEach
                            Row(Modifier.padding(vertical = 2.dp)) {
                                Text("${po.str("key") ?: ""}: ", style = MaterialTheme.typography.bodyMedium)
                                Text(po.str("value") ?: "", style = MaterialTheme.typography.bodyMedium)
                            }
                        }
                    }
                }
                "table" -> {
                    val cols = obj.get("columns") as? JsonArray
                    val rows = obj.get("rows") as? JsonArray
                    Surface(shape = RoundedCornerShape(12.dp), color = MaterialTheme.colorScheme.surfaceContainerHigh, modifier = Modifier.fillMaxWidth()) {
                        Column(Modifier.padding(10.dp)) {
                            cols?.forEach { Text(it.toString().trim('"'), style = MaterialTheme.typography.labelMedium) }
                            rows?.forEach { r ->
                                val ro = r as? JsonArray ?: return@forEach
                                Text(ro.joinToString(" · ") { it.toString().trim('"') }, style = MaterialTheme.typography.bodyMedium)
                            }
                        }
                    }
                }
                else -> {
                    // неизвестный тип — показываем тело карточки без обёрток
                    Text(ChatFormat.short(obj.toString(), 400), style = MaterialTheme.typography.bodySmall)
                }
            }
        }
    }
}

private fun kotlinx.serialization.json.JsonObject.str(key: String): String? =
    (this[key] as? JsonPrimitive)?.contentOrNull

/** Картинка из ответа: data: декодируем сами, остальное тянет Coil. */
@Composable
private fun MarkdownImage(alt: String, url: String) {
    val modifier = Modifier
        .padding(vertical = 6.dp)
        .heightIn(max = 260.dp)
        .clip(RoundedCornerShape(8.dp))
    if (url.startsWith("data:")) {
        val comma = url.indexOf(',')
        val base64 = if (comma >= 0) url.substring(comma + 1) else ""
        val bitmap by produceState<ImageBitmap?>(initialValue = null, key1 = url) {
            value = if (base64.isBlank()) null else withContext(Dispatchers.Default) { decodeImage(base64) }
        }
        val loaded = bitmap
        if (loaded != null) {
            Image(bitmap = loaded, contentDescription = alt.ifBlank { "изображение из ответа" }, contentScale = ContentScale.Fit, modifier = modifier)
        }
        return
    }
    AsyncImage(model = url, contentDescription = alt.ifBlank { "изображение из ответа" }, contentScale = ContentScale.Fit, modifier = modifier)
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
private fun AnswerBubble(item: ChatItem.Answer) {
    Surface(
        shape = RoundedCornerShape(16.dp),
        color = MaterialTheme.colorScheme.surfaceContainerHigh,
        modifier = Modifier.fillMaxWidth(),
    ) {
        Column(Modifier.padding(12.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
            ChatMarkdown(item.text)
            // картинки, прикреплённые агентом (attach_file), — под ответом, как на ПК
            item.attachments.forEach { AttachmentPreview(it) }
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
                Icon(toolIcon(item.name), contentDescription = null, modifier = Modifier.size(18.dp), tint = statusColor)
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
                    ToolArguments(item.name, item.arguments)
                }
                if (item.done && item.output.isNotEmpty()) {
                    // вывод — обычный markdown: человекочитаемый текст и картинки, не сырой JSON
                    ChatMarkdown(item.output)
                    Spacer(Modifier.height(12.dp))
                }
            }
        }
    }
}

/** Аргументы инструмента: для attach_file — ключ-значение по-русски, иначе сырой JSON. */
/** Иконка инструмента — тот же набор, что на ПК (см. ui/src/styles.css .ticon). */
private fun toolIcon(name: String): ImageVector = when (name) {
    "exec", "bg_exec" -> Icons.Filled.Terminal
    "read_file" -> Icons.Filled.Description
    "write_file", "edit_file" -> Icons.Filled.Edit
    "list_dir" -> Icons.Filled.FolderOpen
    "screenshot" -> Icons.Filled.Image
    "attach_file" -> Icons.Filled.AttachFile
    "ask_user" -> Icons.Filled.QuestionAnswer
    "bg_output", "bg_list", "bg_stop" -> Icons.Filled.List
    else -> Icons.Filled.Build
}

/** Аргументы инструмента: для attach_file — ключ-значение по-русски, иначе сырой JSON. */
@Composable
private fun ToolArguments(name: String, arguments: String) {
    val obj = try {
        Json.parseToJsonElement(arguments).let { el -> el as? kotlinx.serialization.json.JsonObject }
    } catch (e: Exception) {
        null
    }
    if (name == "attach_file" && obj != null) {
        val path = obj["path"]?.toString()?.trim('"')
        val caption = obj["caption"]?.toString()?.trim('"')
        Column(Modifier.padding(bottom = 6.dp)) {
            if (path != null) Text("📎 Путь: $path", style = MaterialTheme.typography.bodySmall)
            if (caption != null) Text("✍ $caption", style = MaterialTheme.typography.bodySmall)
        }
        return
    }
    Text(
        text = ChatFormat.short(arguments, 600),
        style = MaterialTheme.typography.bodySmall,
        fontFamily = FontFamily.Monospace,
        modifier = Modifier.padding(bottom = 6.dp),
    )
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
