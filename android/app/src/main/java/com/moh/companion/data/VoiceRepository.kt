package com.moh.companion.data

import com.moh.companion.net.MohHttp
import com.moh.companion.net.dto.AppCfg
import com.moh.companion.net.dto.SttStatus
import com.moh.companion.net.dto.SttTranscription
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.put

/** Голос: распознавание речи (STT), озвучка (TTS) и конфиг приложения ПК (только чтение). */
class VoiceRepository(private val http: MohHttp) {

    /** Состояние STT-сервера ПК. */
    suspend fun sttStatus(): SttStatus = http.call("stt_status")

    /** WAV (base64) → текст. Требует включённого STT на ПК. */
    suspend fun transcribe(wavBase64: String): SttTranscription = http.call("stt_transcribe", buildJsonObject {
        put("wav_b64", wavBase64)
    })

    /**
     * Озвучка текста. Возвращает base64 аудио или null, если озвучка выключена на ПК.
     * Тот же звук приходит событием `tts_audio`; вызывающий код не должен играть его дважды.
     */
    suspend fun speak(text: String, scope: String = AssistantRepository.SCOPE_MOBILE): String? =
        http.call("tts_speak", buildJsonObject {
            put("text", text)
            put("scope", scope)
        })

    /** Настройки data/config.json. На сервере нет команды записи, поэтому значения только для показа. */
    suspend fun appConfig(): AppCfg = http.call("app_cfg_get")
}
