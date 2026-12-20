package com.moh.companion.voice

import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class PcmAccumulatorTest {

    @Test
    fun truncatesAtCapacityAndReportsAcceptedBytes() {
        val acc = PcmAccumulator(capacityBytes = 10)
        val chunk = ByteArray(6) { it.toByte() }
        assertEquals(6, acc.append(chunk, 6))
        assertFalse(acc.isFull)
        assertEquals(4, acc.append(chunk, 6))
        assertTrue(acc.isFull)
        assertEquals(0, acc.append(chunk, 6))
        assertEquals(10, acc.size)
    }

    @Test
    fun keepsOnlyRequestedLengthInOrder() {
        val acc = PcmAccumulator(capacityBytes = 100)
        acc.append(byteArrayOf(1, 2, 3, 4), 2)
        acc.append(byteArrayOf(9, 8), 0)
        acc.append(byteArrayOf(5, 6), 2)
        assertArrayEquals(byteArrayOf(1, 2, 5, 6), acc.toByteArray())
    }

    @Test(expected = IllegalArgumentException::class)
    fun rejectsLengthBeyondBuffer() {
        PcmAccumulator(capacityBytes = 10).append(ByteArray(2), 3)
    }
}
