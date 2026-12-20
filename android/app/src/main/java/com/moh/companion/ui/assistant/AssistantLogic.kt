package com.moh.companion.ui.assistant

import com.moh.companion.net.dto.AppCfg
import com.moh.companion.net.dto.SttStatus
import com.moh.companion.voice.VoiceFormat
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.contentOrNull

/** Область мобильного секретаря: свой журнал и своя озвучка, отдельные от десктопа. */
const val SECRETARY_SCOPE = "mobile"

/** Кадр `secretary://event`: тип из поля `type`, область из `scope`. */
sealed interface SecretaryFrame {
    val scope: String?

    /** Эхо сообщения пользователя, уже записанного в журнал на ПК. */
    data class Message(override val scope: String?, val role: String, val text: String) : SecretaryFrame

    /** Кусок текста ответа. */
    data class Delta(override val scope: String?, val text: String) : SecretaryFrame

    /** Конец хода. [error] непуст при сбое. */
    data class Done(override val scope: String?, val error: String?) : SecretaryFrame

    /** Остальные типы (round, tool_start и т. п.) на телефоне не показываются. */
    data class Other(override val scope: String?, val type: String) : SecretaryFrame
}

/** Кадр `tts_audio`: либо base64 аудио, либо текст ошибки. */
data class TtsFrame(val scope: String?, val data: String?, val error: String?)

object AssistantFrames {

    /** Разбор payload. Нет поля `type` или payload не объект: кадр пропускается (null). */
    fun parseSecretary(payload: JsonElement): SecretaryFrame? {
        val obj = payload as? JsonObject ?: return null
        val type = obj.text("type") ?: return null
        val scope = obj.text("scope")
        return when (type) {
            "message" -> SecretaryFrame.Message(scope, obj.text("role").orEmpty(), obj.text("text").orEmpty())
            "delta" -> SecretaryFrame.Delta(scope, obj.text("text").orEmpty())
            "done" -> SecretaryFrame.Done(scope, obj.text("error")?.takeIf { it.isNotBlank() })
            else -> SecretaryFrame.Other(scope, type)
        }
    }

    fun parseTts(payload: JsonElement): TtsFrame? {
        val obj = payload as? JsonObject ?: return null
        return TtsFrame(
            scope = obj.text("scope"),
            data = obj.text("data")?.takeIf { it.isNotEmpty() },
            error = obj.text("error")?.takeIf { it.isNotBlank() },
        )
    }

    /** Строковое значение поля; JSON null и отсутствие дают null. */
    private fun JsonObject.text(key: String): String? = (this[key] as? JsonPrimitive)?.contentOrNull
}

/** Озвучка на телефоне: локальный тумблер и настройки ПК. tts_muted на ПК тоже глушит телефон. */
object VoiceGate {
    fun ttsEnabled(localOn: Boolean, cfg: AppCfg?): Boolean {
        if (!localOn) return false
        if (cfg == null) return true
        return cfg.ttsEnabled && !cfg.ttsMuted
    }
}

/** Тело сообщения: строки «[вложение: имя]» выносятся в чипы, остальное остаётся текстом. */
data class MessageBody(val text: String, val attachments: List<String>)

object MessageText {
    private val ATTACHMENT = Regex("""\[вложение: (.+)]""")

    fun split(content: String): MessageBody {
        val names = mutableListOf<String>()
        val kept = mutableListOf<String>()
        for (line in content.split('\n')) {
            val match = ATTACHMENT.matchEntire(line)
            if (match != null) names += match.groupValues[1] else kept += line
        }
        return MessageBody(text = kept.joinToString("\n").trimEnd(), attachments = names)
    }
}

/** Голосовой ввод: проверки длины записи и вставка распознанного текста в поле ввода. */
object VoiceInput {
    /** Короче четверти секунды — случайное касание, распознавать незачем. */
    fun isTooShort(pcmBytes: Int): Boolean = pcmBytes < VoiceFormat.BYTES_PER_SECOND / 4

    /** Текст через пробел к уже набранному; пустые части пропускаются. */
    fun appendTranscript(input: String, transcript: String): String =
        listOf(input.trim(), transcript.trim()).filter { it.isNotEmpty() }.joinToString(" ")
}

/** Доступность распознавания по `stt_status`. */
sealed interface SttAvailability {
    data object Checking : SttAvailability
    data class Available(val detail: String) : SttAvailability
    data class Unavailable(val reason: String) : SttAvailability

    companion object {
        fun from(status: SttStatus): SttAvailability =
            if (status.ok) Available(detail(status)) else Unavailable(status.error.ifBlank { "сервер распознавания не отвечает" })

        private fun detail(status: SttStatus): String {
            val parts = listOf(status.engine, status.model).filter { it.isNotBlank() }
            val base = parts.joinToString(" · ")
            return if (status.loaded || base.isEmpty()) base else "$base, модель ещё не загружена"
        }
    }
}
