package com.moh.companion.ui.profiles

import com.moh.companion.net.dto.Profile

/** id профиля на ПК: строчная буква, затем строчные буквы, цифры, «-» или «_»; не короче двух символов. */
private val PROFILE_ID = Regex("^[a-z][a-z0-9_-]+$")

fun isValidProfileId(id: String): Boolean = PROFILE_ID.matches(id)

/** Новый id пользовательского профиля: префикс «u» и время в base36. Проходит проверку ПК. */
fun newProfileId(nowMillis: Long): String = "u" + nowMillis.toString(36)

/** Список из поля ввода: запятые, точки с запятой или переводы строк. Пустые строки и повторы убираются. */
fun parseNameList(text: String): List<String> =
    text.split(',', ';', '\n').map { it.trim() }.filter { it.isNotEmpty() }.distinct()

fun joinNameList(items: List<String>): String = items.joinToString(", ")

/** Черновик профиля для формы. Списки инструментов и MCP редактируются как текст. */
data class ProfileDraft(
    val name: String = "",
    val description: String = "",
    val prompt: String = "",
    val tools: String = "",
    val mcp: String = "",
) {
    val canSave: Boolean get() = name.isNotBlank()
}

fun Profile.toDraft(): ProfileDraft = ProfileDraft(
    name = name,
    description = description,
    prompt = prompt.orEmpty(),
    tools = joinNameList(tools),
    mcp = joinNameList(mcp),
)

/** Профиль для save_profile. Пустой промпт означает базовый промпт ядра (null). */
fun ProfileDraft.toProfile(id: String): Profile = Profile(
    id = id,
    name = name.trim(),
    description = description.trim(),
    prompt = prompt.trim().ifEmpty { null },
    tools = parseNameList(tools),
    mcp = parseNameList(mcp),
    builtin = false,
)

/** Встроенный профиль нельзя удалить. Пользовательский можно. */
fun canDelete(profile: Profile): Boolean = !profile.builtin
