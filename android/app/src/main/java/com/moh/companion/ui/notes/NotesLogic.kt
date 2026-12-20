package com.moh.companion.ui.notes

/** Чистая логика заметок: превью, теги, проверка сохранения. Без Android, покрыта JVM-тестами. */
object NotesLogic {
    const val SNIPPET_LIMIT = 90

    private val WHITESPACE = Regex("\\s+")

    /** Однострочный отрывок для списка: пробелы схлопнуты, длиннее [limit] — обрезка с многоточием. */
    fun snippet(content: String, limit: Int = SNIPPET_LIMIT): String {
        val oneLine = content.replace(WHITESPACE, " ").trim()
        return if (oneLine.length > limit) oneLine.take(limit) + "…" else oneLine
    }

    /** Тег без пробелов по краям и без ведущего «#». */
    fun normalizeTag(raw: String): String = raw.trim().removePrefix("#").trim()

    /** Добавляет теги к [current]: пустые пропускаются, повторы (без учёта регистра) не добавляются. */
    fun addTags(current: List<String>, raw: Iterable<String>): List<String> {
        val out = current.toMutableList()
        for (r in raw) {
            val tag = normalizeTag(r)
            if (tag.isNotEmpty() && out.none { it.equals(tag, ignoreCase = true) }) out += tag
        }
        return out
    }

    /**
     * Ввод тега: запятая завершает тег. Возвращает список с завершёнными тегами
     * и хвост, который ещё печатается в поле.
     */
    fun consumeTagInput(current: List<String>, input: String): Pair<List<String>, String> {
        if (!input.contains(',')) return current to input
        val parts = input.split(',')
        return addTags(current, parts.dropLast(1)) to parts.last()
    }

    fun removeTag(current: List<String>, tag: String): List<String> = current.filterNot { it == tag }

    /** Сохранять можно, если есть название или текст. Пустую заметку не создаём. */
    fun canSave(title: String, content: String): Boolean = title.isNotBlank() || content.isNotBlank()
}
