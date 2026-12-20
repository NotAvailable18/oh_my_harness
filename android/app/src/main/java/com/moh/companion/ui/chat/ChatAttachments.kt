package com.moh.companion.ui.chat

import com.moh.companion.net.dto.Attachment
import java.nio.ByteBuffer
import java.nio.charset.CharacterCodingException
import java.nio.charset.CodingErrorAction
import java.nio.charset.StandardCharsets
import java.util.Base64

/** Результат подготовки вложения: готово к отправке или текст ошибки для пользователя. */
sealed interface AttachmentResult {
    data class Ok(val attachment: Attachment) : AttachmentResult
    data class Failed(val message: String) : AttachmentResult
}

/**
 * Правила вложений: тип по mime или расширению, лимиты размера, base64 для фото и аудио.
 * Формат совпадает с `harness::attachments::Attachment` (kind text | image | audio).
 */
object AttachmentRules {
    const val MAX_ATTACHMENTS = 6
    const val MAX_IMAGE_BYTES = 8 * 1024 * 1024
    const val MAX_AUDIO_BYTES = 16 * 1024 * 1024
    const val MAX_TEXT_BYTES = 1024 * 1024

    /** Сколько байт читать с диска. Больший файл не подходит ни под один тип. */
    const val MAX_READ_BYTES = MAX_AUDIO_BYTES

    private const val OCTET_STREAM = "application/octet-stream"

    private val imageExt = setOf("png", "jpg", "jpeg", "webp", "gif", "bmp")
    private val audioExt = setOf("wav", "mp3", "ogg", "flac", "m4a", "aac", "opus")
    private val textExt = setOf(
        "txt", "md", "markdown", "json", "csv", "log", "xml", "yaml", "yml", "toml", "ini", "conf",
        "kt", "java", "py", "js", "ts", "tsx", "rs", "html", "css", "sql", "sh", "ps1",
    )
    private val textMime = setOf(
        "application/json", "application/xml", "application/yaml", "application/x-yaml",
        "application/javascript", "application/x-sh",
    )
    private val mimeByExt = mapOf(
        "png" to "image/png", "jpg" to "image/jpeg", "jpeg" to "image/jpeg", "webp" to "image/webp",
        "gif" to "image/gif", "bmp" to "image/bmp",
        "wav" to "audio/wav", "mp3" to "audio/mpeg", "ogg" to "audio/ogg", "flac" to "audio/flac",
        "m4a" to "audio/mp4", "aac" to "audio/aac", "opus" to "audio/opus",
        "txt" to "text/plain", "md" to "text/markdown", "json" to "application/json",
    )

    fun extension(name: String): String = name.substringAfterLast('.', "").lowercase()

    /** Вид вложения по mime, а при неизвестном mime — по расширению. null, если не распознано. */
    fun kindOf(name: String, mime: String?): String? {
        val m = mime.orEmpty().lowercase()
        val byMime = when {
            m.startsWith("image/") -> "image"
            m.startsWith("audio/") -> "audio"
            m.startsWith("text/") || m in textMime -> "text"
            else -> null
        }
        if (byMime != null) return byMime
        return when (extension(name)) {
            in imageExt -> "image"
            in audioExt -> "audio"
            in textExt -> "text"
            else -> null
        }
    }

    /** Декодирует байты как UTF-8. null, если это не текст (есть NUL или битые последовательности). */
    fun decodeUtf8(bytes: ByteArray): String? {
        if (bytes.any { it == 0.toByte() }) return null
        return try {
            StandardCharsets.UTF_8.newDecoder()
                .onMalformedInput(CodingErrorAction.REPORT)
                .onUnmappableCharacter(CodingErrorAction.REPORT)
                .decode(ByteBuffer.wrap(bytes))
                .toString()
        } catch (e: CharacterCodingException) {
            null
        }
    }

    /** Готовит вложение из имени, mime и содержимого файла. Проверяет тип и лимиты. */
    fun build(name: String, mime: String?, bytes: ByteArray): AttachmentResult {
        val safeName = name.ifBlank { "файл" }
        if (bytes.isEmpty()) return AttachmentResult.Failed("«$safeName» пустой.")
        val kind = kindOf(safeName, mime)
            ?: (if (decodeUtf8(bytes) != null) "text" else null)
            ?: return AttachmentResult.Failed("«$safeName»: формат не поддерживается. Нужны фото, аудио или текстовый файл.")
        return when (kind) {
            "image" -> {
                if (bytes.size > MAX_IMAGE_BYTES) return tooBig(safeName, MAX_IMAGE_BYTES)
                AttachmentResult.Ok(
                    Attachment(
                        kind = "image",
                        name = safeName,
                        mime = resolveMime(safeName, mime, "image"),
                        size = bytes.size.toLong(),
                        data = encode(bytes),
                    ),
                )
            }
            "audio" -> {
                if (bytes.size > MAX_AUDIO_BYTES) return tooBig(safeName, MAX_AUDIO_BYTES)
                AttachmentResult.Ok(
                    Attachment(
                        kind = "audio",
                        name = safeName,
                        mime = resolveMime(safeName, mime, "audio"),
                        size = bytes.size.toLong(),
                        data = encode(bytes),
                    ),
                )
            }
            else -> {
                if (bytes.size > MAX_TEXT_BYTES) return tooBig(safeName, MAX_TEXT_BYTES)
                val text = decodeUtf8(bytes)
                    ?: return AttachmentResult.Failed("«$safeName» похож на двоичный файл, а не на текст.")
                AttachmentResult.Ok(
                    Attachment(
                        kind = "text",
                        name = safeName,
                        mime = resolveMime(safeName, mime, "text"),
                        size = bytes.size.toLong(),
                        text = text,
                    ),
                )
            }
        }
    }

    private fun tooBig(name: String, limit: Int): AttachmentResult.Failed =
        AttachmentResult.Failed("«$name» больше ${limit / (1024 * 1024)} МБ.")

    private fun resolveMime(name: String, mime: String?, kind: String): String {
        val given = mime.orEmpty().trim()
        if (given.isNotEmpty() && given != OCTET_STREAM) return given
        mimeByExt[extension(name)]?.let { return it }
        return when (kind) {
            "image" -> "image/png"
            "audio" -> "audio/wav"
            else -> "text/plain"
        }
    }

    private fun encode(bytes: ByteArray): String = Base64.getEncoder().encodeToString(bytes)
}
