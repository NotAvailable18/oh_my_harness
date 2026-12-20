package com.moh.companion.voice

/**
 * Контейнер аудио, определённый по первым байтам. Расширение нужно только для временного файла,
 * [mimeType] — подсказка плееру; UNKNOWN отдаём плееру без подсказки, пусть сам определит содержимое.
 */
enum class AudioContainer(val extension: String, val mimeType: String?) {
    WAV("wav", "audio/wav"),
    MP3("mp3", "audio/mpeg"),
    OGG("ogg", "audio/ogg"),
    UNKNOWN("bin", null);

    companion object {
        /**
         * RIFF → WAV, ID3 или кадр MPEG Layer III → MP3, OggS → OGG. ADTS (AAC) сюда не попадает.
         * Короткие или пустые массивы дают UNKNOWN.
         */
        fun sniff(bytes: ByteArray): AudioContainer = when {
            bytes.startsWithAscii("RIFF") -> WAV
            bytes.startsWithAscii("ID3") -> MP3
            isMpegLayer3Frame(bytes) -> MP3
            bytes.startsWithAscii("OggS") -> OGG
            else -> UNKNOWN
        }

        /**
         * Синхронизация кадра: 0xFF и три старших бита второго байта. Биты 2–1 второго байта
         * задают слой; значение 01 означает Layer III. 0xFFFB — частый случай, но не единственный.
         */
        private fun isMpegLayer3Frame(bytes: ByteArray): Boolean {
            if (bytes.size < 2) return false
            val b0 = bytes[0].toInt() and 0xFF
            val b1 = bytes[1].toInt() and 0xFF
            val syncOk = b0 == 0xFF && (b1 and 0xE0) == 0xE0
            val layerIII = ((b1 shr 1) and 0x03) == 0x01
            return syncOk && layerIII
        }

        private fun ByteArray.startsWithAscii(prefix: String): Boolean {
            if (size < prefix.length) return false
            return prefix.indices.all { i -> this[i] == prefix[i].code.toByte() }
        }
    }
}
