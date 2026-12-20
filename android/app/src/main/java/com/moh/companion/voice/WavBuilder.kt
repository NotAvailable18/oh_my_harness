package com.moh.companion.voice

import java.nio.ByteBuffer
import java.nio.ByteOrder

/** Формат записи голоса для распознавания: 16 кГц, моно, PCM16 little-endian. */
object VoiceFormat {
    const val SAMPLE_RATE = 16_000
    const val CHANNELS = 1
    const val BITS_PER_SAMPLE = 16
    const val BYTES_PER_SAMPLE = BITS_PER_SAMPLE / 8

    /** Верхняя граница записи: без неё буфер и base64 растут без предела. */
    const val MAX_SECONDS = 120

    const val BYTES_PER_SECOND = SAMPLE_RATE * CHANNELS * BYTES_PER_SAMPLE
}

/** Сборка WAV (RIFF, PCM) из сырых PCM16 без внешних библиотек. Заголовок — ровно 44 байта. */
object WavBuilder {
    const val HEADER_BYTES = 44

    /**
     * Оборачивает [pcm] в WAV. Неполный последний кадр (нечётное число байт или не целое число кадров)
     * отбрасывается, поэтому функция не бросает исключений на данных с микрофона.
     */
    fun build(
        pcm: ByteArray,
        sampleRate: Int = VoiceFormat.SAMPLE_RATE,
        channels: Int = VoiceFormat.CHANNELS,
    ): ByteArray {
        require(sampleRate > 0) { "sampleRate must be positive" }
        require(channels in 1..2) { "channels must be 1 or 2" }
        val bytesPerFrame = channels * VoiceFormat.BYTES_PER_SAMPLE
        val dataSize = pcm.size - pcm.size % bytesPerFrame
        val byteRate = sampleRate * bytesPerFrame
        val buffer = ByteBuffer.allocate(HEADER_BYTES + dataSize).order(ByteOrder.LITTLE_ENDIAN)
        buffer.put(ascii("RIFF"))
        buffer.putInt(36 + dataSize)
        buffer.put(ascii("WAVE"))
        buffer.put(ascii("fmt "))
        buffer.putInt(16) // размер блока fmt для PCM
        buffer.putShort(1) // формат: PCM
        buffer.putShort(channels.toShort())
        buffer.putInt(sampleRate)
        buffer.putInt(byteRate)
        buffer.putShort(bytesPerFrame.toShort()) // block align
        buffer.putShort(VoiceFormat.BITS_PER_SAMPLE.toShort())
        buffer.put(ascii("data"))
        buffer.putInt(dataSize)
        buffer.put(pcm, 0, dataSize)
        return buffer.array()
    }

    private fun ascii(text: String): ByteArray = text.toByteArray(Charsets.US_ASCII)
}
