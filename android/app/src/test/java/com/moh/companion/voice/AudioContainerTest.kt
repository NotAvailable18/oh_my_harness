package com.moh.companion.voice

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class AudioContainerTest {

    private fun bytes(vararg values: Int): ByteArray = ByteArray(values.size) { values[it].toByte() }

    private fun ascii(text: String): ByteArray = text.toByteArray(Charsets.US_ASCII)

    @Test
    fun riffIsWav() {
        assertEquals(AudioContainer.WAV, AudioContainer.sniff(ascii("RIFF0000WAVEfmt ")))
    }

    @Test
    fun id3TagIsMp3() {
        assertEquals(AudioContainer.MP3, AudioContainer.sniff(ascii("ID3\u0004\u0000")))
    }

    @Test
    fun mpegLayerIIIFrameSyncIsMp3() {
        assertEquals(AudioContainer.MP3, AudioContainer.sniff(bytes(0xFF, 0xFB, 0x90, 0x00)))
        assertEquals(AudioContainer.MP3, AudioContainer.sniff(bytes(0xFF, 0xF3)))
    }

    @Test
    fun adtsAacIsNotMistakenForMp3() {
        assertEquals(AudioContainer.UNKNOWN, AudioContainer.sniff(bytes(0xFF, 0xF1, 0x50, 0x80)))
    }

    @Test
    fun oggIsOgg() {
        assertEquals(AudioContainer.OGG, AudioContainer.sniff(ascii("OggS\u0000\u0002")))
    }

    @Test
    fun shortOrEmptyInputIsUnknown() {
        assertEquals(AudioContainer.UNKNOWN, AudioContainer.sniff(ByteArray(0)))
        assertEquals(AudioContainer.UNKNOWN, AudioContainer.sniff(bytes(0xFF)))
        assertEquals(AudioContainer.UNKNOWN, AudioContainer.sniff(ascii("RIF")))
    }

    @Test
    fun extensionsAndMimeTypes() {
        assertEquals("wav", AudioContainer.WAV.extension)
        assertEquals("audio/mpeg", AudioContainer.MP3.mimeType)
        assertNull(AudioContainer.UNKNOWN.mimeType)
    }
}
