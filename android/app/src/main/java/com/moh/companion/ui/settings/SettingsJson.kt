package com.moh.companion.ui.settings

import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonNull
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.booleanOrNull
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.contentOrNull
import kotlinx.serialization.json.longOrNull
import kotlinx.serialization.json.put

// Чистые правки сырого JSON из get_settings. Неизвестные серверу поля (web, genui, http2, reasoning_levels…)
// остаются нетронутыми: меняются только ключи, которые редактирует экран.

internal fun jsonOrNull(value: String?): JsonElement = if (value == null) JsonNull else JsonPrimitive(value)

internal fun jsonBoolOrNull(value: Boolean?): JsonElement = if (value == null) JsonNull else JsonPrimitive(value)

internal fun JsonObject.withValue(key: String, value: JsonElement): JsonObject = JsonObject(this + (key to value))

internal fun JsonObject.str(key: String): String? = (this[key] as? JsonPrimitive)?.contentOrNull

internal fun JsonObject.bool(key: String): Boolean? = (this[key] as? JsonPrimitive)?.booleanOrNull

internal fun JsonObject.long(key: String): Long? = (this[key] as? JsonPrimitive)?.longOrNull

internal fun JsonObject.obj(key: String): JsonObject? = this[key] as? JsonObject

internal fun JsonObject.arrOf(key: String): JsonArray = this[key] as? JsonArray ?: JsonArray(emptyList())

internal fun JsonElement.idOrNull(): String? = (this as? JsonObject)?.str("id")

internal fun JsonObject.providerObjects(): List<JsonObject> = arrOf("providers").mapNotNull { it as? JsonObject }

internal fun JsonObject.providerIds(): Set<String> = providerObjects().mapNotNull { it.str("id") }.toSet()

internal fun JsonObject.withProviders(list: List<JsonObject>): JsonObject = withValue("providers", JsonArray(list))

/** Добавляет провайдера или заменяет существующего с тем же id. Первый провайдер становится активным. */
internal fun JsonObject.upsertProvider(form: ProviderForm): JsonObject {
    val current = providerObjects()
    val existing = current.firstOrNull { it.str("id") == form.id }
    val entry = form.toJson(existing)
    val list = if (existing != null) {
        current.map { if (it.str("id") == form.id) entry else it }
    } else {
        current + entry
    }
    var out = withProviders(list)
    if (out.str("active_provider").isNullOrEmpty()) {
        out = out.withValue("active_provider", JsonPrimitive(form.id))
    }
    return out.fixDefaultModel()
}

/** Удаляет провайдера. Если он был активным, активным становится первый оставшийся (или пусто). */
internal fun JsonObject.removeProvider(id: String): JsonObject {
    val remaining = providerObjects().filter { it.str("id") != id }
    var out = withProviders(remaining)
    if (str("active_provider") == id) {
        out = out.withValue("active_provider", JsonPrimitive(remaining.firstOrNull()?.str("id").orEmpty()))
    }
    return out.fixDefaultModel()
}

/**
 * Результат fetch_models: сервер уже записал список моделей и выбранную модель провайдера.
 * Зеркалим то же самое в черновик, чтобы он совпадал с диском.
 */
internal fun JsonObject.mirrorFetchedModels(providerId: String, models: JsonArray): JsonObject {
    val updated = providerObjects().map { p ->
        if (p.str("id") != providerId) {
            p
        } else {
            p.withValue("models", models)
                .withValue("selected_model", jsonOrNull(fixProviderSelection(models, p.str("selected_model"))))
        }
    }
    return withProviders(updated)
}

/** Общая модель по умолчанию должна существовать хотя бы у одного провайдера, иначе её сбрасываем. */
internal fun JsonObject.fixDefaultModel(): JsonObject {
    val top = str("selected_model") ?: return this
    val known = providerObjects().any { p -> p.arrOf("models").any { it.idOrNull() == top } }
    return if (known) this else withValue("selected_model", JsonNull)
}

/** Правит вложенный объект stt, сохраняя его неизвестные поля. */
internal fun JsonObject.setSttValue(key: String, value: JsonElement): JsonObject {
    val stt = obj("stt") ?: JsonObject(emptyMap())
    return withValue("stt", stt.withValue(key, value))
}

/**
 * Приводит значения к допустимым перед записью: пороги, лимиты и обязательные строки.
 * Вызывается только при сохранении, чтобы поля ввода не сбрасывали пользователя на каждом символе.
 */
internal fun normalizeForSave(raw: JsonObject): JsonObject {
    val trigger = (raw.long("compact_trigger_percent") ?: 80L).coerceIn(5L, 95L)
    val stt = raw.obj("stt") ?: JsonObject(emptyMap())
    val language = stt.str("language")?.trim().orEmpty().ifEmpty { "ru" }
    val timeout = (stt.long("timeout_s") ?: 60L).coerceAtLeast(1L)
    return raw
        .withValue("context_budget_tokens", JsonPrimitive((raw.long("context_budget_tokens") ?: 16_000L).coerceAtLeast(1L)))
        .withValue("compact_trigger_percent", JsonPrimitive(trigger))
        .withValue("max_tool_rounds", JsonPrimitive((raw.long("max_tool_rounds") ?: 999L).coerceAtLeast(1L)))
        .withValue("loop_repeats", JsonPrimitive((raw.long("loop_repeats") ?: 3L).coerceAtLeast(1L)))
        .withValue(
            "stt",
            stt.withValue("language", JsonPrimitive(language)).withValue("timeout_s", JsonPrimitive(timeout)),
        )
}

/** Модель, добавленная вручную, в той же форме, что и ответ fetch_models (значения по умолчанию сервера). */
internal fun manualModelJson(id: String): JsonObject = buildJsonObject {
    put("id", id)
    put("display", JsonNull)
    put("context", JsonNull)
    put("max_output", JsonNull)
    put("images", JsonNull)
    put("audio", JsonNull)
    put("reasoning_enabled", true)
    put(
        "reasoning_levels",
        JsonArray(
            listOf("off", "low", "medium", "high").map { level ->
                buildJsonObject {
                    put("level", level)
                    put("api_value", level)
                }
            },
        ),
    )
}
