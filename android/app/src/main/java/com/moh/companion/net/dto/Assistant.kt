package com.moh.companion.net.dto

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable

/** Сообщение журнала секретаря (`harness::db::SecretaryMessage`). */
@Serializable
data class SecretaryMessage(
    val id: Long,
    val role: String = "",
    val content: String = "",
    @SerialName("created_at") val createdAt: String = "",
    val scope: String? = null,
)

/** Вложение (`harness::attachments::Attachment`): text | image | audio. */
@Serializable
data class Attachment(
    val kind: String,
    val name: String,
    val mime: String = "",
    val size: Long = 0,
    val data: String? = null,
    val text: String? = null,
)

/** Ответ `stt_status`. */
@Serializable
data class SttStatus(
    val ok: Boolean = false,
    val engine: String = "",
    val provider: String = "",
    val model: String = "",
    val loaded: Boolean = false,
    val error: String = "",
)

@Serializable
data class SttSegment(
    val start: Double = 0.0,
    val end: Double = 0.0,
    val text: String = "",
)

/** Ответ `stt_transcribe`. */
@Serializable
data class SttTranscription(
    val text: String = "",
    val ms: Long = 0,
    val device: String = "",
    val engine: String = "",
    val segments: List<SttSegment> = emptyList(),
)
