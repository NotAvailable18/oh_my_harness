package com.moh.companion.net

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class DiscoveryMatchTest {
    private val fp = "a1b2c3d4e5f60718293a4b5c6d7e8f90".repeat(2)
    private val upper = fp.uppercase()
    private val other = (if (fp[0] == 'f') "0" else "f") + fp.drop(1)

    private fun txt(vararg pairs: Pair<String, String>): Map<String, ByteArray?> =
        pairs.associate { it.first to it.second.toByteArray(Charsets.UTF_8) }

    // ---- нормализация отпечатка ----

    @Test
    fun fixtureIsFullLengthLowercaseHex() {
        assertEquals(64, fp.length)
        assertTrue(fp.all { it in '0'..'9' || it in 'a'..'f' })
    }

    @Test
    fun normalizeLowercasesAndTrims() {
        assertEquals(fp, DiscoveryMatch.normalizeFingerprint("  $upper  "))
    }

    @Test
    fun normalizeRejectsNullEmptyAndShortPin() {
        assertNull(DiscoveryMatch.normalizeFingerprint(null))
        assertNull(DiscoveryMatch.normalizeFingerprint(""))
        assertNull(DiscoveryMatch.normalizeFingerprint(fp.take(16)))
    }

    @Test
    fun normalizeRejectsWrongLength() {
        assertNull(DiscoveryMatch.normalizeFingerprint(fp.dropLast(1)))
        assertNull(DiscoveryMatch.normalizeFingerprint(fp + "0"))
    }

    @Test
    fun normalizeRejectsNonHexAndDecoratedValues() {
        assertNull(DiscoveryMatch.normalizeFingerprint("g" + fp.drop(1)))
        assertNull(DiscoveryMatch.normalizeFingerprint(fp.substring(0, 10) + " " + fp.substring(11)))
        assertNull(DiscoveryMatch.normalizeFingerprint("sha256:$fp"))
    }

    // ---- сравнение отпечатков ----

    @Test
    fun isMatchIgnoresCase() {
        assertTrue(DiscoveryMatch.isMatch(upper, fp))
        assertTrue(DiscoveryMatch.isMatch(fp, upper))
    }

    @Test
    fun isMatchRejectsDifferentFingerprint() {
        assertFalse(DiscoveryMatch.isMatch(other, fp))
    }

    @Test
    fun isMatchRejectsMissingOrMalformedTxtFingerprint() {
        assertFalse(DiscoveryMatch.isMatch(null, fp))
        assertFalse(DiscoveryMatch.isMatch("", fp))
        assertFalse(DiscoveryMatch.isMatch("xyz", fp))
        assertFalse(DiscoveryMatch.isMatch(fp.take(16), fp))
    }

    @Test
    fun isMatchRejectsShortPinEvenWhenPrefixMatches() {
        assertFalse(DiscoveryMatch.isMatch(fp, fp.take(16)))
    }

    @Test
    fun isMatchRejectsMalformedPinnedFingerprint() {
        assertFalse(DiscoveryMatch.isMatch(fp, ""))
        assertFalse(DiscoveryMatch.isMatch(fp, null))
    }

    // ---- выбор хоста ----

    @Test
    fun chooseHostPicksIpv4AndSkipsIpv6() {
        assertEquals("192.168.1.20", DiscoveryMatch.chooseHost(listOf("fe80::1", "2001:db8::5", "192.168.1.20")))
    }

    @Test
    fun chooseHostReturnsNullWhenOnlyIpv6() {
        assertNull(DiscoveryMatch.chooseHost(listOf("fe80::1", "2001:db8::5")))
    }

    @Test
    fun chooseHostReturnsNullForEmptyList() {
        assertNull(DiscoveryMatch.chooseHost(emptyList()))
    }

    @Test
    fun chooseHostSkipsLinkLocalAndLoopback() {
        assertEquals("10.0.0.7", DiscoveryMatch.chooseHost(listOf("169.254.10.5", "127.0.0.1", "10.0.0.7")))
    }

    @Test
    fun chooseHostReturnsNullWhenOnlyLinkLocalAndLoopback() {
        assertNull(DiscoveryMatch.chooseHost(listOf("169.254.1.1", "127.0.0.1")))
    }

    @Test
    fun chooseHostKeepsOrderOfUsableAddresses() {
        assertEquals("10.0.0.5", DiscoveryMatch.chooseHost(listOf("10.0.0.5", "192.168.1.7")))
    }

    @Test
    fun chooseHostSkipsIpv4MappedIpv6() {
        assertNull(DiscoveryMatch.chooseHost(listOf("::ffff:192.168.1.5")))
    }

    @Test
    fun chooseHostRejectsUnspecifiedMulticastAndBroadcast() {
        assertNull(DiscoveryMatch.chooseHost(listOf("0.0.0.0", "224.0.0.251", "255.255.255.255")))
    }

    @Test
    fun chooseHostRejectsMalformedIpv4() {
        val malformed = listOf("192.168.1", "192.168.1.256", "192.168.01.1", "192.168.1.1.1", "", "a.b.c.d", "-1.2.3.4")
        assertNull(DiscoveryMatch.chooseHost(malformed))
    }

    @Test
    fun chooseHostTrimsWhitespace() {
        assertEquals("10.1.2.3", DiscoveryMatch.chooseHost(listOf(" 10.1.2.3 ")))
    }

    @Test
    fun ipv4BoundariesAroundExcludedRanges() {
        assertTrue(DiscoveryMatch.isUsableIpv4("169.253.255.255"))
        assertFalse(DiscoveryMatch.isUsableIpv4("169.254.0.0"))
        assertFalse(DiscoveryMatch.isUsableIpv4("169.254.255.255"))
        assertTrue(DiscoveryMatch.isUsableIpv4("169.255.0.1"))
        assertTrue(DiscoveryMatch.isUsableIpv4("126.255.255.255"))
        assertFalse(DiscoveryMatch.isUsableIpv4("127.255.255.255"))
        assertTrue(DiscoveryMatch.isUsableIpv4("128.0.0.1"))
        assertTrue(DiscoveryMatch.isUsableIpv4("223.255.255.255"))
        assertFalse(DiscoveryMatch.isUsableIpv4("224.0.0.0"))
    }

    // ---- решение по объявлению ----

    @Test
    fun matchReturnsPcWhenFingerprintMatches() {
        val pc = DiscoveryMatch.match(upper, txt("fp" to fp, "name" to "Мой ПК"), 8787, listOf("192.168.0.9"))
        assertEquals(DiscoveredPc("192.168.0.9", 8787, fp, "Мой ПК"), pc)
    }

    @Test
    fun matchIgnoresOtherPcWithDifferentFingerprint() {
        assertNull(DiscoveryMatch.match(fp, txt("fp" to other, "name" to "Чужой"), 8787, listOf("192.168.0.9")))
    }

    @Test
    fun matchRejectsMissingFingerprintTxt() {
        assertNull(DiscoveryMatch.match(fp, txt("name" to "PC"), 8787, listOf("192.168.0.9")))
    }

    @Test
    fun matchTxtKeysAreCaseInsensitive() {
        assertNotNull(DiscoveryMatch.match(fp, txt("FP" to fp), 8787, listOf("192.168.0.9")))
    }

    @Test
    fun matchRejectsInvalidPort() {
        val attrs = txt("fp" to fp)
        assertNull(DiscoveryMatch.match(fp, attrs, 0, listOf("192.168.0.9")))
        assertNull(DiscoveryMatch.match(fp, attrs, -1, listOf("192.168.0.9")))
        assertNull(DiscoveryMatch.match(fp, attrs, 65536, listOf("192.168.0.9")))
        assertNotNull(DiscoveryMatch.match(fp, attrs, 65535, listOf("192.168.0.9")))
    }

    @Test
    fun matchRejectsWhenNoUsableIpv4() {
        assertNull(DiscoveryMatch.match(fp, txt("fp" to fp), 8787, listOf("fe80::1")))
        assertNull(DiscoveryMatch.match(fp, txt("fp" to fp), 8787, emptyList()))
    }

    @Test
    fun matchRejectsMalformedPinnedFingerprint() {
        assertNull(DiscoveryMatch.match("short", txt("fp" to fp), 8787, listOf("192.168.0.9")))
    }

    @Test
    fun matchNameIsNullWhenMissingOrBlankAndTrimmedOtherwise() {
        assertNull(DiscoveryMatch.match(fp, txt("fp" to fp), 8787, listOf("192.168.0.9"))?.name)
        assertNull(DiscoveryMatch.match(fp, txt("fp" to fp, "name" to "   "), 8787, listOf("192.168.0.9"))?.name)
        assertEquals("PC", DiscoveryMatch.match(fp, txt("fp" to fp, "name" to "  PC  "), 8787, listOf("192.168.0.9"))?.name)
    }

    // ---- TXT-значения ----

    @Test
    fun txtValueDecodesUtf8AndTreatsEmptyAsNull() {
        assertNull(DiscoveryMatch.txtValue(null))
        assertNull(DiscoveryMatch.txtValue(ByteArray(0)))
        assertEquals("ПК", DiscoveryMatch.txtValue("ПК".toByteArray(Charsets.UTF_8)))
    }
}
