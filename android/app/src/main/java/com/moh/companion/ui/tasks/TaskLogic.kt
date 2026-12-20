package com.moh.companion.ui.tasks

import com.moh.companion.net.dto.Task
import com.moh.companion.net.dto.TaskNew
import com.moh.companion.net.dto.TaskStatus
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.booleanOrNull
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.contentOrNull
import kotlinx.serialization.json.longOrNull
import kotlinx.serialization.json.put
import java.time.OffsetDateTime
import java.time.ZoneId
import java.time.format.DateTimeFormatter

/** Вкладки раздела «Задачи». */
enum class TaskTab(val label: String) {
    TODO("К работе"),
    DOING("В работе"),
    DONE("Завершённые"),
}

/** Приоритеты задачи: строки, как на ПК. */
object TaskPriority {
    const val LOW = "low"
    const val NORMAL = "normal"
    const val HIGH = "high"

    val all: List<String> = listOf(LOW, NORMAL, HIGH)

    fun label(priority: String?): String = when (priority) {
        LOW -> "Низкий"
        HIGH -> "Высокий"
        else -> "Обычный"
    }
}

fun statusLabel(status: String): String = when (status) {
    TaskStatus.TODO -> "К работе"
    TaskStatus.DOING -> "В работе"
    TaskStatus.DONE -> "Завершена"
    else -> status
}

/** Задачи, разложенные по секциям экрана. [queue] идёт в порядке очереди. */
data class TaskSections(
    val queue: List<Task>,
    val todo: List<Task>,
    val doing: List<Task>,
    val done: List<Task>,
) {
    /** Счётчик вкладки. На вкладке «К работе» учитываются и очередь, и остальные. */
    fun count(tab: TaskTab): Int = when (tab) {
        TaskTab.TODO -> queue.size + todo.size
        TaskTab.DOING -> doing.size
        TaskTab.DONE -> done.size
    }
}

/** Путь проекта для сравнения: разделители, хвостовые слэши и регистр не важны. */
fun normalizeProjectPath(path: String?): String? =
    path?.trim()?.replace('/', '\\')?.trimEnd('\\')?.lowercase()?.takeIf { it.isNotEmpty() }

/** Последний сегмент пути: для «D:\AI\proj\» получится «proj». */
fun pathBaseName(path: String): String {
    val trimmed = path.trim().trimEnd('\\', '/')
    return trimmed.substringAfterLast('\\').substringAfterLast('/').ifEmpty { path.trim() }
}

/**
 * Раскладка задач по секциям. Фильтр по проекту применяется к каждой секции.
 * Очередь берётся из `status = todo` с позицией. Остальные «к работе»: закреплённые сверху, затем новые.
 */
fun buildSections(tasks: List<Task>, projectPath: String?): TaskSections {
    val project = normalizeProjectPath(projectPath)
    val visible = if (project == null) tasks else tasks.filter { normalizeProjectPath(it.workspacePath) == project }
    val queue = visible
        .filter { it.status == TaskStatus.TODO && it.queuePosition != null }
        .sortedBy { it.queuePosition }
    val todo = visible
        .filter { it.status == TaskStatus.TODO && it.queuePosition == null }
        .sortedWith(
            compareByDescending<Task> { it.pinned }
                .thenByDescending { it.pinnedAt.orEmpty() }
                .thenByDescending { it.id },
        )
    val doing = visible.filter { it.status == TaskStatus.DOING }.sortedByDescending { it.id }
    val done = visible.filter { it.status == TaskStatus.DONE }.sortedByDescending { it.id }
    return TaskSections(queue = queue, todo = todo, doing = doing, done = done)
}

/** Очередь на весь список, без фильтра по проекту. Позиции на ПК глобальные. */
fun globalQueue(tasks: List<Task>): List<Task> = tasks
    .filter { it.status == TaskStatus.TODO && it.queuePosition != null }
    .sortedBy { it.queuePosition }

/** Перенос элемента с позиции [from] на [to]. Неверные индексы возвращают исходный список. */
fun <T> moveItem(list: List<T>, from: Int, to: Int): List<T> {
    if (from !in list.indices || to !in list.indices || from == to) return list
    val copy = list.toMutableList()
    val item = copy.removeAt(from)
    copy.add(to, item)
    return copy
}

/** Видимая строка очереди с границами по вертикали (в пикселях экрана). */
data class DragRow(val index: Int, val top: Float, val bottom: Float)

/**
 * Индекс строки, под центром перетаскиваемого элемента. Если центр попал в зазор,
 * берётся ближайшая строка. Возвращает null, если строк нет.
 */
fun dropTargetIndex(centerY: Float, rows: List<DragRow>): Int? {
    rows.firstOrNull { centerY >= it.top && centerY < it.bottom }?.let { return it.index }
    return rows.minByOrNull { row ->
        if (centerY < row.top) row.top - centerY else centerY - row.bottom
    }?.index
}

/** Черновик задачи для карточки и редактора. Пустые строки означают «не задано». */
data class TaskDraft(
    val title: String = "",
    val description: String = "",
    val prompt: String = "",
    val workspacePath: String? = null,
    val taskType: String = "",
    val modelId: String = "",
    val priority: String = TaskPriority.NORMAL,
) {
    val canSave: Boolean get() = title.isNotBlank()
}

fun Task.toDraft(): TaskDraft = TaskDraft(
    title = title,
    description = description.orEmpty(),
    prompt = prompt.orEmpty(),
    workspacePath = workspacePath?.takeIf { it.isNotBlank() },
    taskType = taskTypeName.orEmpty(),
    modelId = modelId.orEmpty(),
    priority = priority ?: TaskPriority.NORMAL,
)

private fun String.trimToNull(): String? = trim().ifEmpty { null }

/** Тело `todo_add`. Пустые поля не отправляются. */
fun TaskDraft.toNew(): TaskNew = TaskNew(
    title = title.trim(),
    description = description.trimToNull(),
    prompt = prompt.trimToNull(),
    workspacePath = workspacePath?.trimToNull(),
    taskType = taskType.trimToNull(),
    modelId = modelId.trimToNull(),
    priority = priority,
)

/**
 * Патч для `todo_update`. На ПК null очищает поле, поэтому пустые поля отправляем явно.
 * Пустой `task_type` снимает тип, как в TaskPatch.
 */
fun TaskDraft.toPatch(): JsonObject = buildJsonObject {
    put("title", title.trim())
    put("description", description.trimToNull())
    put("prompt", prompt.trimToNull())
    put("workspace_path", workspacePath?.trimToNull())
    put("task_type", taskType.trim())
    put("model_id", modelId.trimToNull())
    put("priority", priority)
}

/** Сообщение по ответу `todo_start`: started, queued или already. */
fun startMessage(result: JsonObject): String = when {
    result.flag("already") -> "Задача уже в работе"
    result.flag("queued") -> "Слоты заняты: задача в очереди, позиция ${result.number("position") ?: "—"}"
    else -> "Задача запущена"
}

/** Сообщение по ответу `todo_complete`: учитывает автозапуск следующей задачи. */
fun completeMessage(result: JsonObject): String {
    val auto = result["auto_started"] as? JsonObject ?: return "Задача завершена"
    val error = auto.text("error")
    return if (error != null) {
        "Задача завершена. Следующая не запущена: $error"
    } else {
        "Задача завершена, запущена следующая"
    }
}

/** Сообщение по ответу `todo_start_next`: ошибка или запуск. */
fun startNextMessage(result: JsonObject): String {
    result.text("error")?.let { return it }
    return if (result["task_id"] != null) "Запущена следующая задача" else "Задача запущена"
}

private fun JsonObject.flag(key: String): Boolean = (this[key] as? JsonPrimitive)?.booleanOrNull == true

private fun JsonObject.number(key: String): Long? = (this[key] as? JsonPrimitive)?.longOrNull

private fun JsonObject.text(key: String): String? =
    (this[key] as? JsonPrimitive)?.contentOrNull?.takeIf { it.isNotBlank() }

private val DATE_FORMAT: DateTimeFormatter = DateTimeFormatter.ofPattern("dd.MM.yyyy HH:mm")

/** Дата из RFC 3339 (так её отдаёт ПК) в местном формате. Непонятный текст возвращается как есть. */
fun formatTaskDate(iso: String?): String {
    if (iso.isNullOrBlank()) return "—"
    return runCatching {
        OffsetDateTime.parse(iso).atZoneSameInstant(ZoneId.systemDefault()).format(DATE_FORMAT)
    }.getOrDefault(iso)
}
