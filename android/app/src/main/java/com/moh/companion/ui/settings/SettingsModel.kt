package com.moh.companion.ui.settings

import com.moh.companion.net.MohException
import com.moh.companion.net.MohJson
import com.moh.companion.net.dto.GuiSettings
import com.moh.companion.net.dto.ModelInfo
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive

/** Протоколы API провайдера: значение на проводе и подпись (как в десктопе). */
internal val PROVIDER_PROTOCOLS: List<Pair<String, String>> = listOf(
    "openai" to "OpenAI Chat Completions",
    "anthropic" to "Anthropic Messages",
    "gemini" to "Gemini generateContent",
)

/** Картинки для провайдера: null означает «авто» по данным модели. */
internal val IMAGE_MODES: List<Pair<Boolean?, String>> = listOf(
    null to "Авто (по данным модели)",
    true to "Слать картинки",
    false to "Не слать картинки",
)

/** Режим размышлений по умолчанию (`reasoning_mode`): null означает «не слать». */
internal val REASONING_MODES: List<Pair<String?, String>> = listOf(
    null to "Не слать (решает модель)",
    "on" to "Высокий уровень",
    "off" to "Выключить",
)

/** Язык ответов (`language`): null — отвечать на языке обращения пользователя. */
internal val ANSWER_LANGUAGES: List<Pair<String?, String>> = listOf(
    null to "Отвечать на языке обращения",
    "program" to "Отвечать на языке программы (русский)",
)

/** Нормализация `language`: null и "user" — один и тот же вариант (десктоп пишет null). */
internal fun normalizeAnswerLanguage(language: String?): String? =
    language?.takeUnless { it == "user" || it.isBlank() }

/** Режим STT для записи голоса (`stt.mode`). */
internal val STT_MODES: List<Pair<String, String>> = listOf(
    "off" to "Не трогать: аудио уходит модели, если она его слышит",
    "tool" to "Файл в чат, агент расшифрует инструментом",
    "insert" to "В поле ввода: текст можно поправить перед отправкой",
)

/** Головка модели STT (`stt.text_mode`). */
internal val STT_TEXT_MODES: List<Pair<String, String>> = listOf(
    "e2e" to "С пунктуацией и заглавными",
    "raw" to "Без пунктуации",
)

/** Подписи режимов `secretary_stt_mode` из app_cfg (только для чтения). */
internal fun secretarySttModeLabel(mode: String): String = when (mode) {
    "auto" -> "Авто: модель слышит аудио, иначе расшифровка"
    "transcript" -> "Расшифровать и отправить текст и файл"
    "insert" -> "В поле ввода"
    "tool" -> "Через инструмент transcribe"
    "off" -> "Выключено"
    else -> mode
}

/** Шаблон провайдера (как в ui/src/components/Providers.tsx). */
data class ProviderPreset(
    val id: String,
    val name: String,
    val baseUrl: String,
    val protocol: String,
    val apiKeyEnv: String? = null,
    val apiKey: String? = null,
)

internal val PROVIDER_PRESETS: List<ProviderPreset> = listOf(
    ProviderPreset("llamacpp", "llama.cpp", "http://127.0.0.1:8080/v1", "openai", apiKey = "local"),
    ProviderPreset("ollama", "Ollama", "http://127.0.0.1:11434/v1", "openai", apiKey = "ollama"),
    ProviderPreset("deepseek", "DeepSeek", "https://api.deepseek.com/v1", "openai", apiKeyEnv = "DEEPSEEK_API_KEY"),
    ProviderPreset("openai", "OpenAI", "https://api.openai.com/v1", "openai", apiKeyEnv = "OPENAI_API_KEY"),
    ProviderPreset("openrouter", "OpenRouter", "https://openrouter.ai/api/v1", "openai", apiKeyEnv = "OPENROUTER_API_KEY"),
    ProviderPreset("anthropic", "Anthropic", "https://api.anthropic.com/v1", "anthropic"),
    ProviderPreset("gemini", "Google Gemini", "https://generativelanguage.googleapis.com/v1beta/openai", "gemini"),
)

/**
 * Редактируемая форма провайдера. Модели храним сырым JSON, чтобы не потерять поля,
 * которые экран не показывает (reasoning_levels и прочие).
 */
data class ProviderForm(
    val id: String = "",
    val name: String = "",
    val baseUrl: String = "",
    val apiKey: String = "",
    val apiKeyEnv: String = "",
    val protocol: String = "openai",
    val sendImages: Boolean? = null,
    val selectedModel: String? = null,
    val models: JsonArray = JsonArray(emptyList()),
    val kind: String? = null,
    val isNew: Boolean = true,
) {
    fun applyPreset(preset: ProviderPreset): ProviderForm = copy(
        name = preset.name,
        baseUrl = preset.baseUrl,
        protocol = preset.protocol,
        apiKeyEnv = preset.apiKeyEnv.orEmpty(),
        apiKey = preset.apiKey ?: apiKey,
    )

    /** JSON провайдера для save_settings. Поля вне формы берутся из [base] без изменений. */
    fun toJson(base: JsonObject?): JsonObject {
        val b = base ?: JsonObject(emptyMap())
        return b
            .withValue("id", JsonPrimitive(id))
            .withValue("name", JsonPrimitive(name.trim()))
            .withValue("base_url", JsonPrimitive(baseUrl.trim()))
            .withValue("api_key", jsonOrNull(apiKey.trim().takeIf { it.isNotEmpty() }))
            .withValue("api_key_env", jsonOrNull(apiKeyEnv.trim().takeIf { it.isNotEmpty() }))
            .withValue("protocol", JsonPrimitive(protocol))
            .withValue("send_images", jsonBoolOrNull(sendImages))
            .withValue("selected_model", jsonOrNull(selectedModel?.takeIf { it.isNotBlank() }))
            .withValue("models", models)
            .withValue("kind", jsonOrNull(if (isNew) "custom" else kind))
    }
}

/** Провайдер из сырого JSON в форму редактора. */
internal fun providerFormOf(p: JsonObject): ProviderForm = ProviderForm(
    id = p.str("id").orEmpty(),
    name = p.str("name").orEmpty(),
    baseUrl = p.str("base_url").orEmpty(),
    apiKey = p.str("api_key").orEmpty(),
    apiKeyEnv = p.str("api_key_env").orEmpty(),
    protocol = p.str("protocol") ?: "openai",
    sendImages = p.bool("send_images"),
    selectedModel = p.str("selected_model"),
    models = p.arrOf("models"),
    kind = p.str("kind"),
    isNew = false,
)

/** Строка модели для списков: из сырого JSON или из DTO. */
internal data class ModelRow(
    val id: String,
    val display: String?,
    val context: Long?,
    val images: Boolean?,
    val audio: Boolean?,
    val missing: Boolean,
) {
    /** Имя для показа: display, а если пусто — сам id. */
    val label: String get() = display?.takeIf { it.isNotBlank() } ?: id

    /** Контекст, картинки, аудио и признак «нет на сервере» одной строкой. */
    val meta: String
        get() = buildList<String> {
            context?.let { add("контекст ${formatContextSize(it)}") }
            if (images == true) add("картинки")
            if (audio == true) add("аудио")
            if (missing) add("нет на сервере")
        }.joinToString(" · ")
}

internal fun ModelInfo.toRow(): ModelRow = ModelRow(
    id = id,
    display = display,
    context = context,
    images = images,
    audio = audio,
    missing = missing,
)

/** Модели из сырого JSON (fetch_models или поле models провайдера). Неверные записи пропускаются. */
internal fun JsonArray.modelRows(): List<ModelRow> = mapNotNull { element ->
    val o = element as? JsonObject ?: return@mapNotNull null
    val id = o.str("id") ?: return@mapNotNull null
    ModelRow(
        id = id,
        display = o.str("display"),
        context = o.long("context"),
        images = o.bool("images"),
        audio = o.bool("audio"),
        missing = o.bool("missing") == true,
    )
}

/** Выбранная модель провайдера после обновления списка: сохраняем текущую, если она есть, иначе первую живую. */
internal fun fixProviderSelection(models: JsonArray, selected: String?): String? {
    val rows = models.modelRows()
    if (selected != null && rows.any { it.id == selected }) return selected
    return rows.firstOrNull { !it.missing }?.id ?: rows.firstOrNull()?.id
}

internal fun JsonArray.withoutModel(id: String): JsonArray = JsonArray(filter { it.idOrNull() != id })

internal fun JsonArray.withManualModel(id: String): JsonArray =
    if (modelRows().any { it.id == id }) this else JsonArray(this + manualModelJson(id))

/** Валидация формы провайдера. Возвращает текст ошибки для пользователя или null. */
internal fun validateProviderForm(form: ProviderForm, existingIds: Set<String>): String? {
    val idRegex = Regex("^[a-z][a-z0-9_-]*$")
    val url = form.baseUrl.trim()
    return when {
        !idRegex.matches(form.id) ->
            "ID: строчные латинские буквы, цифры, «-» и «_», начинается с буквы (например, acme-gateway)"
        form.isNew && form.id in existingIds -> "Провайдер «${form.id}» уже есть"
        form.name.isBlank() -> "Укажите отображаемое имя"
        !Regex("^https?://[^\\s/]+.*$", RegexOption.IGNORE_CASE).matches(url) ->
            "Адрес должен начинаться с http:// или https://"
        else -> null
    }
}

/** Черновой ID из имени: латиница и цифры, остальное заменяется на «-». Пусто, если латиницы нет. */
internal fun slugifyProviderId(name: String): String {
    val mapped = name.lowercase().map { c -> if (c in 'a'..'z' || c in '0'..'9') c else '-' }.joinToString("")
    val collapsed = mapped.replace(Regex("-+"), "-").trim('-')
    return when {
        collapsed.isEmpty() -> ""
        collapsed.first() !in 'a'..'z' -> "p-$collapsed"
        else -> collapsed
    }
}

/** Свободный ID: base, а если занят, то base-2, base-3 и так далее. */
internal fun uniqueProviderId(base: String, taken: Set<String>): String {
    val root = base.ifEmpty { "provider" }
    if (root !in taken) return root
    var n = 2
    while ("$root-$n" in taken) n++
    return "$root-$n"
}

/** Модель по умолчанию из общих настроек или активного провайдера (как в десктопе). */
internal fun effectiveModelId(settings: GuiSettings): String? {
    settings.selectedModel?.takeIf { it.isNotBlank() }?.let { return it }
    val active = settings.providers.firstOrNull { it.id == settings.activeProvider } ?: return null
    return active.selectedModel ?: active.models.firstOrNull()?.id
}

/** Понятное имя модели по id: ищем в провайдерах, иначе возвращаем сам id. */
internal fun modelLabelOf(settings: GuiSettings, id: String): String {
    settings.providers.forEach { p ->
        p.models.firstOrNull { it.id == id }?.let { m ->
            return m.display?.takeIf { it.isNotBlank() } ?: m.id
        }
    }
    return id
}

/** Размер контекста в коротком виде: 128k, 1M. */
internal fun formatContextSize(tokens: Long): String = when {
    tokens >= 1_000_000L -> "${tokens / 1_000_000L}M"
    tokens >= 1_000L -> "${tokens / 1_000L}k"
    else -> tokens.toString()
}

/** Разбор ответа get_settings для типизированного представления. Null, если форма не совпала. */
internal fun decodeSettingsOrNull(raw: JsonObject): GuiSettings? =
    runCatching { MohJson.instance.decodeFromJsonElement(GuiSettings.serializer(), raw) }.getOrNull()

/** Текст ошибки для пользователя. */
internal fun settingsErrorText(e: Throwable): String = when (e) {
    is MohException.Offline -> "Нет связи с ПК. Проверьте сеть и то, что Moh запущен."
    is MohException.Untrusted -> "Сертификат ПК не совпадает с сохранённым. Пересопрягите устройство."
    is MohException.Unauthorized -> "Доступ этого устройства отозван на ПК."
    is MohException.NotPaired -> "Устройство не сопряжено с ПК."
    is MohException.Server -> e.serverError
    is MohException.Protocol -> "ПК вернул ответ, которого приложение не понимает."
    else -> e.message?.takeIf { it.isNotBlank() } ?: "Неизвестная ошибка"
}
