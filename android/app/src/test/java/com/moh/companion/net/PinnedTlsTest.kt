package com.moh.companion.net

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Assert.fail
import org.junit.Test
import java.security.cert.CertificateException
import java.security.cert.CertificateFactory
import java.security.cert.X509Certificate

class PinnedTlsTest {

    private fun resource(name: String): String =
        javaClass.classLoader!!.getResourceAsStream(name)!!.bufferedReader().use { it.readText() }

    private fun testCert(): X509Certificate {
        val bytes = javaClass.classLoader!!.getResourceAsStream("pinned-test-cert.pem")!!.use { it.readBytes() }
        return CertificateFactory.getInstance("X.509").generateCertificate(bytes.inputStream()) as X509Certificate
    }

    /** Отпечаток, посчитанный вне Kotlin: `Get-FileHash -Algorithm SHA256` по DER-файлу сертификата. */
    private val expected: String get() = resource("pinned-test-cert.fingerprint").trim()

    @Test
    fun fingerprintMatchesIndependentDigestOfDer() {
        assertEquals(expected, PinnedTls.fingerprintOf(testCert()))
    }

    @Test
    fun fingerprintIsLowercaseHex64() {
        val fp = PinnedTls.fingerprintOf(testCert())
        assertEquals(64, fp.length)
        assertTrue(fp.all { it in '0'..'9' || it in 'a'..'f' })
    }

    @Test
    fun fullPinMatchesCaseInsensitively() {
        assertTrue(PinnedTls.matches(expected, expected))
        assertTrue(PinnedTls.matches(expected, expected.uppercase()))
    }

    @Test
    fun differentFullPinIsRejected() {
        val other = (if (expected.first() == 'a') 'b' else 'a') + expected.drop(1)
        assertFalse(PinnedTls.matches(expected, other))
    }

    @Test
    fun shortPinMatchesPrefixOnly() {
        assertTrue(PinnedTls.matches(expected, expected.take(16).uppercase()))
        assertFalse(PinnedTls.matches(expected, expected.take(15)))
        assertFalse(PinnedTls.matches(expected, "0".repeat(16)))
    }

    @Test
    fun otherLengthsAreRejected() {
        assertFalse(PinnedTls.matches(expected, expected.take(63)))
        assertFalse(PinnedTls.matches(expected.take(63), expected))
    }

    @Test
    fun validPinAcceptsSixteenOrSixtyFourHex() {
        assertTrue(PinnedTls.isValidPin(expected))
        assertTrue(PinnedTls.isValidPin(expected.take(16)))
        assertFalse(PinnedTls.isValidPin(expected.take(15)))
        assertFalse(PinnedTls.isValidPin(expected + "0"))
        assertFalse(PinnedTls.isValidPin(expected.replaceRange(0, 1, "z")))
    }

    @Test
    fun trustManagerAcceptsPinnedLeafAndRecordsIt() {
        val trust = PinnedTrustManager(expected)
        trust.checkServerTrusted(arrayOf(testCert()), "ECDHE_ECDSA")
        assertEquals(expected, trust.observedFingerprint)
    }

    @Test
    fun trustManagerRejectsOtherCertificate() {
        val trust = PinnedTrustManager("1".repeat(64))
        try {
            trust.checkServerTrusted(arrayOf(testCert()), "ECDHE_ECDSA")
            fail("expected CertificateException")
        } catch (e: CertificateException) {
            assertNull(trust.observedFingerprint)
        }
    }

    @Test
    fun trustManagerRejectsEmptyChainAndClientCerts() {
        val trust = PinnedTrustManager(expected)
        try {
            trust.checkServerTrusted(emptyArray<X509Certificate>(), "ECDHE_ECDSA")
            fail("expected CertificateException")
        } catch (e: CertificateException) {
            // ожидаемо
        }
        try {
            trust.checkClientTrusted(arrayOf(testCert()), "ECDHE_ECDSA")
            fail("expected CertificateException")
        } catch (e: CertificateException) {
            // ожидаемо
        }
    }

    @Test
    fun endpointIsHttpsOnlyAndValidated() {
        val endpoint = MohEndpoint("10.0.2.2", 8787, expected)
        assertEquals("https", endpoint.apiUrl("health").scheme)
        assertEquals("https", endpoint.wsUrl("t").scheme)
        assertEquals("/ws", endpoint.wsUrl("t").encodedPath)
        try {
            MohEndpoint("10.0.2.2", 8787, "abc")
            fail("expected IllegalArgumentException")
        } catch (e: IllegalArgumentException) {
            // ожидаемо
        }
    }
}
