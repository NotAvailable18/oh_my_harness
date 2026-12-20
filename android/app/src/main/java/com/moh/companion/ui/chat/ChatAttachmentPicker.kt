package com.moh.companion.ui.chat

import android.content.ContentResolver
import android.net.Uri
import android.provider.OpenableColumns
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.PickVisualMediaRequest
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.runtime.Composable
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.ui.platform.LocalContext
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import java.io.ByteArrayOutputStream
import java.io.IOException
import java.io.InputStream

/** Запуск выбора файлов: фото через Photo Picker, аудио и текст через системный OpenDocument. */
class AttachmentPickers(
    val photo: () -> Unit,
    val audio: () -> Unit,
    val text: () -> Unit,
)

/**
 * Регистрирует три выборщика. Результат читается на Dispatchers.IO и передаётся в [onResult]
 * уже как [AttachmentResult] (лимиты и тип проверяет [AttachmentRules.build]).
 */
@Composable
fun rememberAttachmentPickers(onResult: (AttachmentResult) -> Unit): AttachmentPickers {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    val handle: (Uri?) -> Unit = { uri ->
        if (uri != null) {
            scope.launch {
                val result = withContext(Dispatchers.IO) { readAttachment(context.contentResolver, uri) }
                onResult(result)
            }
        }
    }
    val photo = rememberLauncherForActivityResult(ActivityResultContracts.PickVisualMedia(), handle)
    val audio = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument(), handle)
    val text = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument(), handle)
    return AttachmentPickers(
        photo = {
            photo.launch(PickVisualMediaRequest(ActivityResultContracts.PickVisualMedia.ImageOnly))
        },
        audio = { audio.launch(arrayOf("audio/*")) },
        text = {
            text.launch(arrayOf("text/*", "application/json", "application/xml", "application/yaml", "application/x-yaml"))
        },
    )
}

/** Читает файл по URI с ограничением размера и отдаёт результат для [AttachmentRules.build]. */
fun readAttachment(resolver: ContentResolver, uri: Uri): AttachmentResult {
    val name = displayName(resolver, uri) ?: "файл"
    val mime = resolver.getType(uri)
    val opened: InputStream? = try {
        resolver.openInputStream(uri)
    } catch (e: IOException) {
        null
    } catch (e: SecurityException) {
        null
    }
    if (opened == null) return AttachmentResult.Failed("Не удалось открыть «$name».")
    val bytes: ByteArray? = try {
        opened.use { readBounded(it, AttachmentRules.MAX_READ_BYTES) }
    } catch (e: IOException) {
        return AttachmentResult.Failed("Не удалось прочитать «$name».")
    }
    if (bytes == null) {
        return AttachmentResult.Failed("«$name» больше ${AttachmentRules.MAX_AUDIO_BYTES / (1024 * 1024)} МБ.")
    }
    return AttachmentRules.build(name, mime, bytes)
}

/** Читает поток не больше [limit] байт. null, если данных больше. */
private fun readBounded(stream: InputStream, limit: Int): ByteArray? {
    val out = ByteArrayOutputStream()
    val buffer = ByteArray(64 * 1024)
    while (true) {
        val n = stream.read(buffer)
        if (n < 0) break
        if (out.size() + n > limit) return null
        out.write(buffer, 0, n)
    }
    return out.toByteArray()
}

private fun displayName(resolver: ContentResolver, uri: Uri): String? = try {
    resolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use { cursor ->
        if (cursor.moveToFirst()) cursor.getString(0) else null
    }
} catch (e: SecurityException) {
    null
}
