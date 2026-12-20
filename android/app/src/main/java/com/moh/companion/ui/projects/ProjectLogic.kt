package com.moh.companion.ui.projects

import com.moh.companion.net.dto.ArchivedWorkspace
import com.moh.companion.net.dto.Workspace
import com.moh.companion.ui.tasks.pathBaseName

private val ABSOLUTE_PATH = Regex("""^([A-Za-z]:[\\/]|\\\\|/).+""")

/** Полный путь на ПК: диск, UNC или корень. Существование папки проверяет ПК. */
fun isAbsolutePcPath(path: String): Boolean = ABSOLUTE_PATH.matches(path.trim())

/** Текст ошибки ввода пути или null, если путь годится. */
fun validateProjectPath(path: String): String? = when {
    path.isBlank() -> "Укажите путь к папке проекта"
    !isAbsolutePcPath(path) -> "Нужен полный путь на ПК, например D:\\AI\\my-project"
    else -> null
}

/** Название проекта: из поля, а если пусто, то последний сегмент пути. */
fun projectTitle(ws: Workspace): String = ws.name.ifBlank { pathBaseName(ws.path) }

fun archiveTitle(archive: ArchivedWorkspace): String = archive.name.ifBlank { pathBaseName(archive.path) }

/** Архив: свежие сверху. Время — RFC 3339 одного формата, поэтому строковая сортировка верна. */
fun sortArchives(list: List<ArchivedWorkspace>): List<ArchivedWorkspace> =
    list.sortedByDescending { it.archivedAt }

/** Необязательное название из поля ввода: пустое значение не отправляем. */
fun cleanProjectName(input: String): String? = input.trim().ifEmpty { null }
