package org.desklink.mobile.plugins.introduce

import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import java.security.KeyPair
import java.security.KeyPairGenerator
import java.security.cert.CertificateFactory

/** Three in-process peers (A, B the introducer, C) plus the shared vector `shared/introduce.json`. */
class IntroductionBookTest {
    private val fixture = JSONObject(javaClass.getResourceAsStream("/shared/introduce.json")!!.bufferedReader().readText())
    private val now = 1_790_000_100_000L
    private var clock = now

    private fun keys(): KeyPair = KeyPairGenerator.getInstance("EC").apply { initialize(256) }.generateKeyPair()
    private val b = keys()
    private val fpC = "c".repeat(64)

    private fun bookOf(id: String) = IntroductionBook(id) { clock }

    /** B's packet to [recipient] about C. */
    private fun fromB(recipient: String, to: String = "c", name: String = "Pixel", fp: String = fpC, at: Long = clock) =
        Introduce.body(b.private, "b", recipient, to, name, fp, at)

    private fun IntroductionBook.get(body: Map<String, String>, paired: Set<String> = emptySet(), from: String = "b", key: java.security.PublicKey? = b.public) =
        receive(from, key, body) { it in paired }

    @Test
    fun theFixtureVectorVerifiesAndItsInputIsTheDocumentedOne() {
        val body = fixture.getJSONObject("packet").getJSONObject("body")
        val input = Introduce.signInput("bridge-1", "desk-2", body.getString("to"), body.getString("name"), body.getString("fingerprint"), body.getString("nonce"))
        assertEquals(fixture.getString("signInput"), String(input, Charsets.UTF_8))
        val cert = CertificateFactory.getInstance("X.509").generateCertificate(fixture.getString("introducerCertPem").byteInputStream())
        assertTrue(Introduce.verify(cert.publicKey, input, body.getString("sig")))
        assertEquals(body.getString("fingerprint"), Introduce.fingerprintHex(cert.encoded))
        assertFalse(Introduce.verify(cert.publicKey, Introduce.signInput("bridge-1", "desk-3", body.getString("to"), body.getString("name"), body.getString("fingerprint"), body.getString("nonce")), body.getString("sig")))
    }

    @Test
    fun theFixtureFreshnessWindow() {
        val f = fixture.getJSONObject("freshness")
        val at = f.getLong("now") * 1000
        assertEquals(1790000000L, Introduce.freshSeconds(f.getString("fresh"), at))
        assertEquals(null, Introduce.freshSeconds(f.getString("stale"), at))
        assertEquals(null, Introduce.freshSeconds(f.getString("future"), at))
        assertEquals(null, Introduce.freshSeconds("1790000000.zz", at))
        val limits = fixture.getJSONObject("limits")
        assertEquals(limits.getInt("maxNameChars"), Introduce.MAX_NAME)
        assertEquals(limits.getLong("offerWaitSeconds") * 1000, Introduce.OFFER_WAIT_MS)
        assertEquals(limits.getLong("acceptedValiditySeconds") * 1000, Introduce.YES_VALID_MS)
    }

    @Test
    fun bothSayYesAndTheLowerIdSendsTheRequest() {
        val a = bookOf("a"); val c = bookOf("c")
        val offerA = (a.get(fromB("a")) as IntroductionBook.Result.Accepted).offer
        assertEquals("c", offerA.to)
        assertTrue(a.answer(offerA, true))
        assertTrue(a.yesFor("c", fpC))
        assertTrue(a.initiates("c")); assertFalse(c.initiates("a"))
        // C is offered A (fingerprint of A, whatever it is): it answers yes too.
        val offerC = (c.get(Introduce.body(b.private, "b", "c", "a", "Laptop", "a".repeat(64), clock)) as IntroductionBook.Result.Accepted).offer
        c.answer(offerC, true)
        assertTrue(c.yesFor("a", "a".repeat(64)))
    }

    @Test
    fun declineLeavesNoYesAndTheNonceCannotComeBack() {
        val a = bookOf("a")
        val body = fromB("a")
        val offer = (a.get(body) as IntroductionBook.Result.Accepted).offer
        a.answer(offer, false)
        assertFalse(a.hasYes("c")); assertTrue(a.offers().isEmpty())
        assertEquals(IntroductionBook.Result.Refused(Refusal.REPLAY), a.get(body))
    }

    @Test
    fun anUnansweredOfferVanishesAfter120sAndAYesLasts300s() {
        val a = bookOf("a")
        val offer = (a.get(fromB("a")) as IntroductionBook.Result.Accepted).offer
        clock += 119_000; assertEquals(1, a.offers().size)
        clock += 2_000; assertTrue(a.offers().isEmpty())
        assertFalse("a vanished offer cannot be answered", a.answer(offer, true))
        val second = (a.get(fromB("a", name = "Other", at = clock)) as IntroductionBook.Result.Accepted).offer
        a.answer(second, true)
        clock += 299_000; assertTrue(a.hasYes("c"))
        clock += 2_000; assertFalse(a.hasYes("c"))
    }

    @Test
    fun aBadSignatureOrAnUnpairedSenderIsRefused() {
        val a = bookOf("a")
        assertEquals(IntroductionBook.Result.Refused(Refusal.BAD_SIGNATURE), a.get(fromB("a") + ("name" to "Evil")))
        assertEquals(IntroductionBook.Result.Refused(Refusal.BAD_SIGNATURE), a.get(fromB("a"), key = keys().public))
        assertEquals(IntroductionBook.Result.Refused(Refusal.NOT_PAIRED), a.get(fromB("a"), key = null))
    }

    @Test
    fun aCopyForwardedToAnotherRecipientIsRefused() {
        val forCopy = fromB("a")
        assertEquals(IntroductionBook.Result.Refused(Refusal.BAD_SIGNATURE), bookOf("c").get(forCopy))
        assertEquals(IntroductionBook.Result.Refused(Refusal.BAD_SIGNATURE), bookOf("a").get(forCopy, from = "c")) // and not under another sender
    }

    @Test
    fun staleFutureAndMalformedNoncesAreRefused() {
        val a = bookOf("a")
        assertEquals(IntroductionBook.Result.Refused(Refusal.STALE_NONCE), a.get(fromB("a", at = now - 601_000)))
        assertEquals(IntroductionBook.Result.Refused(Refusal.STALE_NONCE), a.get(fromB("a", at = now + 121_000)))
        val bad = Introduce.sign(b.private, Introduce.signInput("b", "a", "c", "Pixel", fpC, "nope"))
        assertEquals(IntroductionBook.Result.Refused(Refusal.STALE_NONCE), a.get(mapOf("to" to "c", "name" to "Pixel", "fingerprint" to fpC, "nonce" to "nope", "sig" to bad)))
    }

    @Test
    fun aWrongFingerprintShapeTargetOrNameIsRefusedAndAYesBindsToTheFingerprint() {
        val a = bookOf("a")
        assertEquals(IntroductionBook.Result.Refused(Refusal.BAD_FINGERPRINT), a.get(fromB("a", fp = "C".repeat(64))))
        assertEquals(IntroductionBook.Result.Refused(Refusal.BAD_TARGET), a.get(fromB("a", to = "a")))
        assertEquals(IntroductionBook.Result.Refused(Refusal.BAD_TARGET), a.get(fromB("a", to = "b")))
        assertEquals(IntroductionBook.Result.Refused(Refusal.ALREADY_PAIRED), a.get(fromB("a"), paired = setOf("c")))
        assertEquals(IntroductionBook.Result.Refused(Refusal.BAD_NAME), a.get(Introduce.body(b.private, "b", "a", "c", "", fpC, clock) + ("name" to "")))
        val offer = (a.get(fromB("a")) as IntroductionBook.Result.Accepted).offer
        a.answer(offer, true)
        assertFalse("another certificate drops the yes", a.yesFor("c", "d".repeat(64)))
        assertFalse(a.yesFor("c", fpC))
    }

    @Test
    fun atMostEightWaitAndANewerOfferAboutTheSameDeviceReplacesTheOlder() {
        val a = bookOf("a")
        repeat(10) { i -> a.get(fromB("a", to = "dev$i")) }
        assertEquals(8, a.offers().size)
        assertEquals(setOf("dev2", "dev3", "dev4", "dev5", "dev6", "dev7", "dev8", "dev9"), a.offers().map { it.to }.toSet())
        a.get(fromB("a", to = "dev5", name = "Renamed"))
        assertEquals(8, a.offers().size)
        assertEquals("Renamed", a.offers().single { it.to == "dev5" }.name)
    }
}
