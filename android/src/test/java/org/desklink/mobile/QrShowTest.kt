package org.desklink.mobile

import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import java.util.Base64

/** Shared `qr_payload.json` (both shapes), the code this device shows, and the shower verifying the scanner's proof. */
@RunWith(RobolectricTestRunner::class)
class QrShowTest {
    private val fixture = JSONObject(javaClass.getResourceAsStream("/shared/qr_payload.json")!!.bufferedReader().readText())
    private val showerFp = ByteArray(32) { 0x11 }
    private val certA = ByteArray(40) { 7 }
    private val fpA = java.security.MessageDigest.getInstance("SHA-256").digest(certA)

    private fun mac(code: QrShow, scanner: String, fp: ByteArray = fpA) =
        Base64.getUrlEncoder().withoutPadding().encodeToString(QrPairing.proofBytes(code.secret, code.showerId, scanner, showerFp, fp))

    @Test
    fun theSharedPayloadsParseAsDocumented() {
        val valid = fixture.getJSONArray("valid")
        for (i in 0 until valid.length()) {
            val v = valid.getJSONObject(i)
            assertNotNull(v.getString("name"), QrPairing.parse(v.getString("uri")))
            val code = QrPairing.parse(v.getString("uri"))!!
            assertEquals(v.getString("name"), v.getString("showerId"), code.showerId)
            assertEquals(v.getString("name"), if (v.isNull("scannerId")) null else v.getString("scannerId"), code.scannerId)
            assertEquals(v.getString("name"), if (v.isNull("port")) null else v.getInt("port"), code.port)
            assertEquals(v.getString("name"), (0 until v.getJSONArray("addresses").length()).map { v.getJSONArray("addresses").getString(it) }, code.addresses.map { it.hostAddress })
            assertEquals(v.getString("name"), if (v.isNull("host")) null else v.getString("host").substringBefore(':'), code.host?.hostAddress)
            assertTrue(code.fingerprint.all { it.toInt() == fixture.getInt("fpByte") })
            assertTrue(code.secret.all { it.toInt() == fixture.getInt("secretByte") })
        }
        val refused = fixture.getJSONArray("refused")
        for (i in 0 until refused.length()) assertNull(refused.getJSONObject(i).getString("name"), QrPairing.parse(refused.getJSONObject(i).getString("uri")))
    }

    @Test
    fun theCodeThisDeviceShowsParsesBackAsV2() {
        val code = QrShow("phone-9", showerFp, scannerId = "desk-1")
        val parsed = QrPairing.parse(code.uri(listOf("192.168.1.9"), 1716))!!
        assertEquals("phone-9", parsed.showerId); assertEquals("desk-1", parsed.scannerId)
        assertEquals(1716, parsed.port); assertTrue(parsed.secret.contentEquals(code.secret))
        assertNull(QrPairing.parse(QrShow("phone-9", showerFp).uri())!!.scannerId)
        assertTrue(QrShow("phone-9", showerFp).uri().startsWith("desklink://pair?v=2&showerId=phone-9&fp="))
    }

    @Test
    fun theShowerVerifiesTheScannersProofOnceAndTheSharedVectorStillHolds() {
        val code = QrShow("shower", showerFp)
        assertEquals(QrShow.Verdict.OK, code.verify("scanner", certA, mac(code, "scanner")))
        assertEquals("a spent code is gone", QrShow.Verdict.NO_CODE, code.verify("scanner", certA, mac(code, "scanner")))
        // The label and message are the QR v1 ones: the shared vector in QrPairingTest pins the bytes.
        assertEquals(32, QrPairing.proofBytes(ByteArray(32), "a", "b", showerFp, fpA).size)
    }

    @Test
    fun aCodeNamingAScannerRefusesAnyOtherWithoutCountingItAsAWrongProof() {
        val code = QrShow("shower", showerFp, scannerId = "wanted")
        repeat(5) { assertEquals(QrShow.Verdict.OTHER_DEVICE, code.verify("stranger", certA, mac(code, "stranger"))) }
        assertEquals(QrShow.Verdict.OK, code.verify("wanted", certA, mac(code, "wanted")))
    }

    @Test
    fun wrongProofsAreCountedPerScannerAndAnExpiredCodeIsToldApart() {
        val code = QrShow("shower", showerFp)
        val bad = mac(code, "scanner").reversed()
        repeat(3) { assertEquals(QrShow.Verdict.WRONG, code.verify("scanner", certA, bad)) }
        assertEquals(QrShow.Verdict.TOO_MANY, code.verify("scanner", certA, mac(code, "scanner")))
        val other = ByteArray(40) { 9 }
        assertEquals("another device is not locked out", QrShow.Verdict.OK, code.verify("other", other, mac(code, "other", java.security.MessageDigest.getInstance("SHA-256").digest(other))))
        val old = QrShow("shower", showerFp, createdMs = 0)
        assertEquals(QrShow.Verdict.EXPIRED, old.verify("scanner", certA, mac(old, "scanner"), nowMs = QrShow.LIFETIME_MS))
        assertEquals(QrShow.Verdict.MALFORMED, QrShow("s", showerFp).verify("x", certA, "!!!"))
    }

    @Test
    fun aScannerCanBeToldApartFromTheShowersCertificate() {
        val code = QrShow("shower", showerFp)
        // The proof binds the scanner's certificate: one from another certificate is wrong.
        assertEquals(QrShow.Verdict.WRONG, code.verify("scanner", ByteArray(40) { 1 }, mac(code, "scanner")))
    }
}
