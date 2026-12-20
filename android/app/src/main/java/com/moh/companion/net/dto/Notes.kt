package com.moh.companion.net.dto

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable

/** Заметка (`harness::notes::Note`). */
@Serializable
data class Note(
    val id: String,
    val title: String = "",
    val content: String = "",
    val tags: List<String> = emptyList(),
    @SerialName("created_at") val createdAt: String = "",
    @SerialName("updated_at") val updatedAt: String = "",
)
