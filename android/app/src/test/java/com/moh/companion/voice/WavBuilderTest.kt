package com.moh.companion.voice

import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Test
import java.nio.ByteBuffer
import java.nio.ByteOrder

class WavBuilderTest {

    private fun le(bytes: ByteArray): ByteBuffer = ByteBuffer.wrap(bytes).order(ByteOrder.LITTLE_ENDIAN)

    private fun ascii(bytes: ByteArray, from: Int, length: Int): String =
        String(bytes, from, length, Charsets.US_ASCII)

    @Test
    fun headerIsFortyFourBytesPlusData() {
        assertEquals(44, WavBuilder.HEADER_BYTES)
        assertEquals(54, WavBuilder.build(ByteArray(10)).size)
    }

    @Test
    fun riffFieldsDescribePcm16MonoAt16kHz() {
        val pcm = ByteArray(10) { (it + 1).toByte() }
        val wav = WavBuilder.build(pcm)
        val b = le(wav)
        assertEquals("RIFF", ascii(wav, 0, 4))
        assertEquals(46, b.getInt(4)) // 36 + размер данных
        assertEquals("WAVE", ascii(wav, 8, 4))
        assertEquals("fmt ", ascii(wav, 12, 4))
        assertEquals(16, b.getInt(16))
        assertEquals(1, b.getShort(20).toInt()) // PCM
        assertEquals(1, b.getShort(22).toInt()) // моно
        assertEquals(16_000, b.getInt(24))
        assertEquals(32_000, b.getInt(28)) // byte rate
        assertEquals(2, b.getShort(32).toInt()) // block align
        assertEquals(16, b.getShort(34).toInt())
        assertEquals("data", ascii(wav, 36, 4))
        assertEquals(10, b.getInt(40))
        assertArrayEquals(pcm, wav.copyOfRange(44, 54))
    }

    @Test
    fun emptyPcmGivesHeaderOnly() {
        val wav = WavBuilder.build(ByteArray(0))
        assertEquals(44, wav.size)
        assertEquals(36, le(wav).getInt(4))
        assertEquals(0, le(wav).getInt(40))
    }

    @Test
    fun trailingPartialFrameIsDropped() {
        val wav = WavBuilder.build(ByteArray(5))
        assertEquals(44 + 4, wav.size)
        assertEquals(4, le(wav).getInt(40))
    }

    @Test(expected = IllegalArgumentException::class)
    fun rejectsNonPositiveSampleRate() {
        WavBuilder.build(ByteArray(2), sampleRate = 0)
    }
}
