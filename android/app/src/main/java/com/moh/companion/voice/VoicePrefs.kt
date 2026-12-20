package com.moh.companion.voice

import android.content.Context

/** Локальные настройки голоса телефона: озвучка ответов ассистента (по умолчанию включена). */
class VoicePrefs(context: Context) {
    private val prefs = context.applicationContext.getSharedPreferences(FILE, Context.MODE_PRIVATE)

    var ttsOn: Boolean
        get() = prefs.getBoolean(KEY_TTS_ON, true)
        set(value) {
            prefs.edit().putBoolean(KEY_TTS_ON, value).apply()
        }

    private companion object {
        const val FILE = "moh_voice"
        const val KEY_TTS_ON = "tts_on"
    }
}
