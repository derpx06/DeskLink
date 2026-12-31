/*
 * SPDX-License-Identifier: GPL-3.0-or-later
 */
package org.desklink.mobile.webrtc

import org.bouncycastle.asn1.x500.X500Name
import org.bouncycastle.cert.jcajce.JcaX509v3CertificateBuilder
import org.bouncycastle.jce.ECNamedCurveTable
import org.bouncycastle.operator.jcajce.JcaContentSignerBuilder
import org.desklink.mobile.NetworkPacket
import org.desklink.mobile.backends.relay.RelayLinkCrypto
import org.desklink.mobile.backends.relay.RelayLinkCrypto.Ephemeral
import org.desklink.mobile.backends.relay.RelayLinkCrypto.LinkKeys
import org.desklink.mobile.backends.relay.RelayLinkCrypto.Role
import org.desklink.mobile.helpers.security.SslHelper
import org.desklink.mobile.protocol.desklinkv9.DeskLinkProtocol
import org.json.JSONObject
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Test
import java.math.BigInteger
import java.security.KeyFactory
import java.security.KeyPairGenerator
import java.security.spec.ECGenParameterSpec
import java.security.spec.ECPrivateKeySpec
import java.util.Date

/** The phone's half of docs/FULL-CONTROL.md, against a helper as `control/src/link.rs` has it. */
class ControlLinkTest {
    private class Someone {
        val keys = KeyPairGenerator.getInstance("EC").apply { initialize(ECGenParameterSpec("secp256r1")) }.generateKeyPair()
        val certificate: ByteArray = X500Name("CN=test").let { name ->
            val now = System.currentTimeMillis()
            JcaX509v3CertificateBuilder(name, BigInteger.ONE, Date(now - 86_400_000), Date(now + 86_400_000), name, keys.public)
                .build(JcaContentSignerBuilder("SHA256withECDSA").build(keys.private)).encoded
        }
    }

    /** The helper's side of one handshake. */
    private class Helper(val own: Someone, val phone: Someone) {
        private lateinit var transcript: ByteArray
        lateinit var keys: LinkKeys

        fun h2(h1: NetworkPacket, signer: Someone = own): NetworkPacket {
            val ours = Ephemeral.generate()
            val theirs = RelayLinkCrypto.unb64(h1.getString("eph"))
            val nonce = RelayLinkCrypto.unb64(h1.getString("nonce"))
            val fpPhone = RelayLinkCrypto.fingerprint(phone.certificate)
            val fpOwn = RelayLinkCrypto.fingerprint(own.certificate)
            transcript = RelayLinkCrypto.transcript(fpPhone, fpOwn, theirs, ours.public, nonce, ours.nonce, ControlLink.PURPOSE, ControlLink.PURPOSE)
            keys = RelayLinkCrypto.deriveKeys(ours, theirs, Role.RESPONDER, fpPhone, fpOwn, nonce, ours.nonce)
            return body(
                "k" to "h2",
                "eph" to RelayLinkCrypto.b64(ours.public),
                "nonce" to RelayLinkCrypto.b64(ours.nonce),
                "cert" to RelayLinkCrypto.b64(own.certificate),
                "sig" to RelayLinkCrypto.sign(signer.keys.private, Role.RESPONDER, transcript),
            )
        }

        fun on(fin: NetworkPacket): NetworkPacket {
            assertEquals("fin", fin.getString("k"))
            val key = SslHelper.parseCertificate(phone.certificate).publicKey
            assertTrue(RelayLinkCrypto.verify(key, Role.INITIATOR, transcript, fin.getString("sig")))
            return body("k" to "on", "ct" to RelayLinkCrypto.seal(keys.send, 1, "on".toByteArray()))
        }

        fun open(sealed: NetworkPacket) =
            JSONObject(String(RelayLinkCrypto.open(keys.receive, sealed.getLong("sealed"), sealed.getString("ct"))))
    }

    private val phone = Someone()
    private val helper = Helper(Someone(), phone)
    private var clock = 5_000L

    private fun link() = ControlLink(phone.certificate, phone.keys.private, { clock })

    private fun opened() = link().also { it.turnOn(helper.on(it.answer(helper.h2(it.hello()), null)!!)) }

    private fun input(vararg fields: Pair<String, Any>) = NetworkPacket(DeskLinkProtocol.PACKET_TYPE_MOUSEPAD_REQUEST).apply {
        fields.forEach { (key, value) ->
            when (value) {
                is Boolean -> set(key, value)
                else -> set(key, value as Int)
            }
        }
    }

    /** Bytes both sides must agree on; the same numbers are in `control/src/link.rs`. */
    @Test
    fun theTranscriptAndKeysAreThoseOfTheHelper() {
        val phone = fromScalar(1, ByteArray(32) { 3 })
        val helper = fromScalar(2, ByteArray(32) { 4 })
        val transcript = RelayLinkCrypto.transcript(
            "phone", "helper", phone.public, helper.public, phone.nonce, helper.nonce, ControlLink.PURPOSE, ControlLink.PURPOSE,
        )
        val keys = RelayLinkCrypto.deriveKeys(phone, helper.public, Role.INITIATOR, "phone", "helper", phone.nonce, helper.nonce)
        assertEquals("ba3f31385b9db845d022316f00b09235aa57b3500b266bc5cd5fb4c74213c5db", RelayLinkCrypto.hex(RelayLinkCrypto.sha256(transcript)))
        assertEquals("1d30ed2981ed4b7bfaf8d752da53b4c550abfba5e73e1576ebe0edad402eed73", RelayLinkCrypto.hex(keys.send))
        assertEquals(
            "E+q4+wdqZlsU+aJxq7OZcU6RKer7LwRUI72FvDnBQZhVNSWzNFCMRYKZyp8=",
            RelayLinkCrypto.seal(keys.send, 7, """{"singleclick":true,"at":12}""".toByteArray()),
        )
    }

    @Test
    fun afterTheHandshakeOnlyTheHelperReadsTheInputAndItsNumbersRise() {
        val link = opened()
        assertArrayEquals(helper.own.certificate, link.helper)
        clock += 40
        val move = link.seal(input("dx" to 3, "dy" to 4))
        val click = link.seal(input("x" to 1, "y" to 2, "singleclick" to true))
        assertEquals(listOf(1L, 2L), listOf(move, click).map { it.getLong("sealed") })
        assertEquals(setOf("sealed", "ct", "motion"), JSONObject(move.bodyJson()).keys().asSequence().toSet())
        assertEquals(setOf("sealed", "ct"), JSONObject(click.bodyJson()).keys().asSequence().toSet())
        assertEquals(WebRtcChannel.INPUT_REALTIME, WebRtcPacketBridge.channelFor(move))
        assertEquals(WebRtcChannel.INPUT_RELIABLE, WebRtcPacketBridge.channelFor(click))
        val body = helper.open(move)
        assertEquals(listOf(3, 4, 40), listOf("dx", "dy", "at").map(body::getInt))
        assertTrue(helper.open(click).getBoolean("singleclick"))
    }

    @Test
    fun numbersAreNeverUsedTwiceWhenThreadsSendAtOnce() {
        val link = opened()
        val numbers = java.util.concurrent.ConcurrentLinkedQueue<Long>()
        List(4) { Thread { repeat(200) { numbers += link.seal(input("dx" to 1)).getLong("sealed") } } }
            .onEach { it.start() }.forEach { it.join() }
        assertEquals((1L..800L).toList(), numbers.sorted())
    }

    @Test
    fun onlyTheHelperSaysThatAWindowsScreenIsShownAndPressesNameIt() {
        val link = opened()
        fun front(n: Long, front: Int, secure: Boolean, key: ByteArray = helper.keys.send) = body(
            "k" to "front", "ct" to RelayLinkCrypto.seal(key, n, """{"front":$front,"secure":$secure}""".toByteArray()),
        ).apply { this["n"] = n }
        assertFalse(helper.open(link.seal(input("dx" to 1))).has("front"))
        val first = front(2, 7, true)
        assertTrue(link.sees(first))
        assertEquals(7, helper.open(link.seal(input("dx" to 1))).getInt("front"))
        // The app's own try, and an old word again.
        assertThrows(Exception::class.java) { link.sees(front(3, 8, true, key = helper.keys.receive)) }
        assertThrows(IllegalArgumentException::class.java) { link.sees(first) }
        assertEquals(7, helper.open(link.seal(input("dx" to 1))).getInt("front"))
        assertFalse(link.sees(front(3, 8, false)))
        assertFalse(helper.open(link.seal(input("dx" to 1))).has("front"))
    }

    @Test
    fun aWrongSignatureOrAnAnswerToAnotherHelloIsRefused() {
        val link = link()
        assertThrows(IllegalArgumentException::class.java) { link.answer(helper.h2(link.hello(), signer = Someone()), null) }
        val old = helper.h2(link().hello())
        assertThrows(IllegalArgumentException::class.java) { link.answer(old, null) }
        assertNull(link.helper)
        assertThrows(IllegalStateException::class.java) { link.turnOn(body("k" to "on", "ct" to "")) }
        // The right answer still counts, once.
        val right = helper.h2(link.hello())
        assertNotNull(link.answer(right, helper.own.certificate))
        assertThrows(IllegalStateException::class.java) { link.answer(right, helper.own.certificate) }
    }

    @Test
    fun aWrongOnLeavesTheLinkOff() {
        val link = link()
        val on = helper.on(link.answer(helper.h2(link.hello()), null)!!)
        for (ct in listOf(
            RelayLinkCrypto.seal(helper.keys.send, 2, "on".toByteArray()),
            RelayLinkCrypto.seal(helper.keys.send, 1, "off".toByteArray()),
            RelayLinkCrypto.seal(helper.keys.receive, 1, "on".toByteArray()),
            "",
        )) assertThrows(IllegalArgumentException::class.java) { link.turnOn(body("k" to "on", "ct" to ct)) }
        assertFalse(link.isOn)
        assertThrows(IllegalStateException::class.java) { link.seal(input("dx" to 1)) }
        link.turnOn(on)
        assertTrue(link.isOn)
    }

    @Test
    fun anotherHelperThanTheRememberedOneIsNotAnswered() {
        val link = link()
        assertNull(link.answer(helper.h2(link.hello()), known = Someone().certificate))
        // Whom the person is asked about.
        assertArrayEquals(helper.own.certificate, link.helper)
        assertThrows(IllegalStateException::class.java) { link.turnOn(body("k" to "on", "ct" to "")) }
        assertFalse(link.isOn)
    }

    @Test
    fun theRemoteSessionSealsWhatItLeasesUntilTheViewEnds() {
        val attempt = "01234567-89ab-cdef-0123-456789abcdef"
        val wire = WebRtcWireBinding.fromAttempt("phone", "desktop", attempt)
        val session = WebRtcRemoteSessionController { "phone" }
        val link = opened()
        assertFalse("no view", session.setControlLink(link))
        fun control(): String {
            val id = session.beginView(WebRtcScreenDirection.DESKTOP_TO_PHONE)
            session.markScreenReady(WebRtcScreenDirection.DESKTOP_TO_PHONE)
            val grant = session.makeMessage(
                WebRtcRemoteSessionControlKind.CONTROL_GRANTED, attempt, wire, leaseId = "lease", ownerDeviceId = "phone",
                leaseExpiresAt = System.currentTimeMillis() + 30_000,
            ).copy(deviceId = "desktop")
            assertTrue(session.accept(grant, wire, attempt))
            return id
        }
        val id = control()
        assertTrue(session.setControlLink(link()))
        assertTrue("not on yet: ordinary input", session.prepareOutboundInput(input("dx" to 1), wire.generation).has("dx"))
        assertTrue(session.setControlLink(link))
        val sent = session.prepareOutboundInput(input("dx" to 1), wire.generation)
        assertFalse(sent.has("dx"))
        assertEquals(1, helper.open(sent).getInt("dx"))
        assertEquals(id, sent.getString(WebRtcRemoteSessionController.REMOTE_SESSION_ID_FIELD))
        assertEquals("lease", sent.getString(WebRtcRemoteSessionController.LEASE_ID_FIELD))
        assertTrue(sent.has(WebRtcRemoteSessionController.INPUT_SEQUENCE_FIELD))

        session.stop()
        assertNull(session.controlLink())
        control()
        assertTrue(session.prepareOutboundInput(input("dx" to 1), wire.generation).has("dx"))
    }

    private fun fromScalar(byte: Int, nonce: ByteArray): Ephemeral {
        val scalar = BigInteger(1, ByteArray(32) { byte.toByte() })
        val private = KeyFactory.getInstance("EC").generatePrivate(ECPrivateKeySpec(scalar, RelayLinkCrypto.p256))
        val public = ECNamedCurveTable.getParameterSpec("secp256r1").g.multiply(scalar).normalize().getEncoded(false)
        return Ephemeral(private, public, nonce)
    }

    private companion object {
        fun body(vararg fields: Pair<String, String>) =
            NetworkPacket(DeskLinkProtocol.PACKET_TYPE_CONTROL).apply { fields.forEach { (key, value) -> this[key] = value } }
    }
}
