package com.moh.companion.data

import com.moh.companion.net.MohJson
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.encodeToJsonElement
import kotlinx.serialization.json.jsonObject

/** Сериализация DTO в JSON-тело команды. */
internal inline fun <reified T> toJsonElement(value: T): JsonElement =
    MohJson.instance.encodeToJsonElement(value)

internal inline fun <reified T> toJsonObject(value: T): JsonObject =
    toJsonElement(value).jsonObject
