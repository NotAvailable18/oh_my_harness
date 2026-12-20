package com.moh.companion.voice

import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import java.io.File

class TtsTempFilesTest {

    @get:Rule
    val tmp = TemporaryFolder()

    @Test
    fun writeKeepsOnlyTheNewestFile() {
        val dir = File(tmp.root, "tts")
        val files = TtsTempFiles(dir)
        val first = files.write(byteArrayOf(1, 2, 3), AudioContainer.MP3, nowMs = 1_000)
        val second = files.write(byteArrayOf(4, 5), AudioContainer.WAV, nowMs = 2_000)
        assertFalse(first.exists())
        assertTrue(second.exists())
        assertEquals("tts-2000.wav", second.name)
        assertArrayEquals(byteArrayOf(4, 5), second.readBytes())
        assertEquals(1, dir.listFiles()!!.size)
    }

    @Test
    fun purgeRemovesOnlyFilesOlderThanTheLimit() {
        val dir = File(tmp.root, "tts").apply { mkdirs() }
        val old = File(dir, "old.bin").apply {
            writeBytes(byteArrayOf(1))
            setLastModified(1_000)
        }
        val fresh = File(dir, "fresh.bin").apply {
            writeBytes(byteArrayOf(1))
            setLastModified(9_500)
        }
        val deleted = TtsTempFiles(dir).purgeOlderThan(maxAgeMs = 5_000, nowMs = 10_000)
        assertEquals(1, deleted)
        assertFalse(old.exists())
        assertTrue(fresh.exists())
    }

    @Test
    fun clearAllOnMissingDirectoryReturnsZero() {
        assertEquals(0, TtsTempFiles(File(tmp.root, "missing")).clearAll())
    }
}
