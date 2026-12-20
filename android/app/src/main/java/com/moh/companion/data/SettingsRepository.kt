package com.moh.companion.data

import com.moh.companion.net.MohHttp
import com.moh.companion.net.MohJson
import com.moh.companion.net.dto.AppCfg
import com.moh.companion.net.dto.GuiSettings
import com.moh.companion.net.dto.ModelInfo
import kotlinx.serialization.builtins.ListSerializer
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.put

/** Настройки GUI, конфиг приложения и список моделей провайдера. */
class SettingsRepository(private val http: MohHttp) {

    /**
     * Сырой объект настроек (`get_settings`). Это основной способ работы с настройками:
     * меняйте нужные ключи и отдавайте весь объект в [saveSettings].
     * Типизированный GuiSettings не годится для записи: неизвестные серверу поля
     * (web, genui, http2, reasoning_levels и др.) пропадут и сбросятся на значения по умолчанию.
     */
    suspend fun getSettingsRaw(): JsonObject = http.call("get_settings")

    /** Типизированное представление для чтения. Для записи не использовать (см. [getSettingsRaw]). */
    suspend fun getSettings(): GuiSettings = http.call("get_settings")

    /** `save_settings` принимает полный объект GuiSettings. Передавайте объект из [getSettingsRaw]. */
    suspend fun saveSettings(settings: JsonObject): JsonElement = http.call("save_settings", buildJsonObject {
        put("settings", settings)
    })

    /**
     * `fetch_models`: сервер запрашивает GET /models у провайдера, сливает результат в настройки
     * и сохраняет их. Возвращает список моделей как сырой JSON, чтобы не потерять поля сервера
     * (reasoning_levels, reasoning_selected) при последующей записи настроек.
     */
    suspend fun fetchModelsRaw(providerId: String): JsonArray = http.call("fetch_models", buildJsonObject {
        put("provider_id", providerId)
    })

    /** Типизированный список моделей для чтения. Для записи настроек используйте [fetchModelsRaw]. */
    suspend fun fetchModels(providerId: String): List<ModelInfo> =
        MohJson.instance.decodeFromJsonElement(ListSerializer(ModelInfo.serializer()), fetchModelsRaw(providerId))

    /** Конфиг приложения (`app_cfg_get`), только чтение: на бридже нет команды записи. */
    suspend fun appCfg(): AppCfg = http.call("app_cfg_get")
}
