package com.moh.companion.net

import kotlinx.serialization.json.Json

/** Единые настройки JSON для моста. Неизвестные поля от ПК игнорируются. */
object MohJson {
    val instance: Json = Json {
        ignoreUnknownKeys = true
        explicitNulls = false
        encodeDefaults = true
    }
}
