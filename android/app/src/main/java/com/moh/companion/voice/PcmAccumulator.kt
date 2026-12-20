package com.moh.companion.voice

import java.io.ByteArrayOutputStream

/**
 * Накопитель PCM с жёстким лимитом. Лишние байты отбрасываются, а не растят буфер.
 * Используется из фонового потока записи; читать результат нужно после остановки потока.
 */
class PcmAccumulator(private val capacityBytes: Int) {
    private val out = ByteArrayOutputStream()

    init {
        require(capacityBytes > 0) { "capacity must be positive" }
    }

    val size: Int get() = out.size()

    val isFull: Boolean get() = out.size() >= capacityBytes

    /** Добавляет первые [length] байт из [buffer], но не больше оставшегося места. Возвращает принятое число байт. */
    fun append(buffer: ByteArray, length: Int): Int {
        require(length in 0..buffer.size) { "length out of range" }
        val take = minOf(length, capacityBytes - out.size())
        if (take <= 0) return 0
        out.write(buffer, 0, take)
        return take
    }

    fun toByteArray(): ByteArray = out.toByteArray()
}
