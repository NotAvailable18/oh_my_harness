package com.moh.companion.pairing

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Test

class PairingUriTest {

    private val fp = "4cee5ccc925ac62e1b6df443dffa48eb5c9cb6b98ac7443d7df19a894582f11a"

    private fun uri(
        h: String = "192.168.1.10",
        p: String = "8787",
        c: String = "123456",
        fp: String = this.fp,
        v: String = "1",
    ) = "moh://pair?v=$v&h=$h&p=$p&c=$c&fp=$fp"

    @Test
    fun parsesValidUri() {
        assertEquals(PairingPayload("192.168.1.10", 8787, "123456", fp), parsePairingUri(uri()))
    }

    @Test
    fun lowercasesFingerprint() {
        assertEquals(fp, parsePairingUri(uri(fp = fp.uppercase()))?.fingerprint)
    }

    @Test
    fun trimsSurroundingWhitespace() {
        assertNotNull(parsePairingUri("  ${uri()}\n"))
    }

    @Test
    fun acceptsHostname() {
        assertEquals("pc.local", parsePairingUri(uri(h = "pc.local"))?.host)
    }

    @Test
    fun acceptsBoundaryPorts() {
        assertEquals(1, parsePairingUri(uri(p = "1"))?.port)
        assertEquals(65535, parsePairingUri(uri(p = "65535"))?.port)
    }

    @Test
    fun rejectsInvalidUris() {
        val invalid = listOf(
            "http://pair?v=1&h=1.2.3.4&p=8787&c=123456&fp=$fp",
            "moh://other?v=1&h=1.2.3.4&p=8787&c=123456&fp=$fp",
            uri(v = "2"),
            "moh://pair?h=1.2.3.4&p=8787&c=123456&fp=$fp",
            uri(h = ""),
            uri(p = "0"),
            uri(p = "65536"),
            uri(p = "abc"),
            uri(c = "12345"),
            uri(c = "1234567"),
            uri(c = "12a456"),
            uri(fp = fp.take(63)),
            uri(fp = fp + "0"),
            uri(fp = fp.replaceRange(0, 1, "g")),
            "moh://pair?v=1&h=1.2.3.4&p=8787&c=123456&fp=$fp&fp=$fp",
            "moh://pair",
            "not a uri ::",
            "moh://pair?v=1&h=bad host&p=8787&c=123456&fp=$fp",
        )
        for (raw in invalid) {
            assertNull("must reject: $raw", parsePairingUri(raw))
        }
    }
}
