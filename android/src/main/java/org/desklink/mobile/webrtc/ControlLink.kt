/*
 * SPDX-License-Identifier: GPL-3.0-or-later
 */
package org.desklink.mobile.webrtc

import org.desklink.mobile.NetworkPacket
import org.desklink.mobile.backends.relay.RelayLinkCrypto
import org.desklink.mobile.backends.relay.RelayLinkCrypto.Ephemeral
import org.desklink.mobile.backends.relay.RelayLinkCrypto.LinkKeys
import org.desklink.mobile.backends.relay.RelayLinkCrypto.Role
import org.desklink.mobile.helpers.security.SslHelper
import org.desklink.mobile.protocol.desklinkv9.DeskLinkProtocol
import org.json.JSONObject
import java.security.PrivateKey
import java.util.concurrent.atomic.AtomicLong

/**
 * This phone's end of the sealed link to a computer's full-control helper (docs/FULL-CONTROL.md; the other end is
 * `control/src/link.rs`). The desktop app in between only carries it: it cannot make input the helper accepts.
 *
 * One object is one handshake: [hello], [answer], [turnOn], then [seal]. Pure: packets in, packets out.
 */
class ControlLink(
    phoneCertificate: ByteArray,
    private val key: PrivateKey,
    /** Milliseconds that never go back. */
    private val now: () -> Long,
    private val ours: Ephemeral = Ephemeral.generate(),
) {
    private val fingerprint = RelayLinkCrypto.fingerprint(phoneCertificate)
    private val number = AtomicLong()

    @Volatile
    private var keys: LinkKeys? = null

    @Volatile
    private var onSince: Long? = null

    /** The number of the helper's last word; `on` was the first. */
    private var heard = 1L

    /** Which of Windows' own screens is in front (they are counted), or null: then it is the person's own. */
    @Volatile
    private var windowsScreen: Long? = null

    /** The certificate (DER) of the helper that answered, once it proved it holds its key. */
    @Volatile
    var helper: ByteArray? = null
        private set

    val isOn: Boolean get() = onSince != null

    fun hello(): NetworkPacket = step("h1").apply {
        this["eph"] = RelayLinkCrypto.b64(ours.public)
        this["nonce"] = RelayLinkCrypto.b64(ours.nonce)
    }

    /**
     * The `fin` for the helper's `h2`; null when it is not the [known] helper, and then the handshake goes no further: the person
     * decides about [helper]. Throws for an answer that is damaged, not signed by its own certificate, or to another `h1`.
     */
    @Synchronized
    fun answer(h2: NetworkPacket, known: ByteArray?): NetworkPacket? {
        // The same answer again would make the same keys, and a number may be sealed only once under a key.
        check(keys == null) { "The helper answered already" }
        val theirs = RelayLinkCrypto.unb64(h2.getString("eph"))
        val nonce = RelayLinkCrypto.unb64(h2.getString("nonce"))
        require(nonce.size == 32) { "The helper's nonce has the wrong length" }
        val certificate = SslHelper.parseCertificate(RelayLinkCrypto.unb64(h2.getString("cert")))
        val der = certificate.encoded
        val theirFingerprint = RelayLinkCrypto.fingerprint(der)
        val transcript = RelayLinkCrypto.transcript(
            fingerprint, theirFingerprint, ours.public, theirs, ours.nonce, nonce, PURPOSE, PURPOSE,
        )
        require(RelayLinkCrypto.verify(certificate.publicKey, Role.RESPONDER, transcript, h2.getString("sig"))) {
            "The helper did not prove who it is"
        }
        helper = der
        if (known != null && !known.contentEquals(der)) return null
        keys = RelayLinkCrypto.deriveKeys(ours, theirs, Role.INITIATOR, fingerprint, theirFingerprint, ours.nonce, nonce)
        return step("fin").apply { this["sig"] = RelayLinkCrypto.sign(key, Role.INITIATOR, transcript) }
    }

    /** The helper's `on`: input is sealed from here. Throws, and the link stays off, unless it opens as exactly that. */
    @Synchronized
    fun turnOn(on: NetworkPacket) {
        val keys = checkNotNull(keys) { "The helper has not answered yet" }
        check(!isOn) { "The link is on already" }
        require(RelayLinkCrypto.open(keys.receive, 1, on.getString("ct")).contentEquals("on".toByteArray())) {
            "The helper's on is not one"
        }
        onSince = now()
    }

    /**
     * The helper's word for what is in front; true for one of Windows' own screens. Only the helper can say it, so a lock screen or
     * a permission prompt that came without it is somebody's drawing of one. Throws for a word that is not the helper's, or an old one.
     */
    @Synchronized
    fun sees(front: NetworkPacket): Boolean {
        check(isOn) { "Full control is not on" }
        val n = front.getLong("n")
        require(n > heard) { "An old word" }
        val words = JSONObject(String(RelayLinkCrypto.open(checkNotNull(keys).receive, n, front.getString("ct")), Charsets.UTF_8))
        heard = n
        windowsScreen = words.getLong("front").takeIf { words.getBoolean("secure") }
        return windowsScreen != null
    }

    /** [input] as only the helper can read it. Throws rather than let it go unsealed. Lease fields are the caller's, on the result. */
    fun seal(input: NetworkPacket): NetworkPacket {
        val since = checkNotNull(onSince) { "Full control is not on" }
        val keys = checkNotNull(keys)
        val n = number.incrementAndGet()
        // Read before sealing: nobody on the way can tell a move from a click afterwards.
        val motion = WebRtcPacketBridge.channelFor(input) == WebRtcChannel.INPUT_REALTIME
        input["at"] = now() - since
        // The helper presses on a screen of Windows only what was meant for that one.
        windowsScreen?.let { input["front"] = it }
        return NetworkPacket(input.type).apply {
            this["sealed"] = n
            this["ct"] = RelayLinkCrypto.seal(keys.send, n, input.bodyJson().toByteArray(Charsets.UTF_8))
            if (motion) this["motion"] = true
        }
    }

    private fun step(k: String) = NetworkPacket(DeskLinkProtocol.PACKET_TYPE_CONTROL).apply { this["k"] = k }

    companion object {
        /** Stands where the relay link has its identities, so that neither's signatures are any good for the other. */
        internal const val PURPOSE = "desklink-control-v1"
    }
}
