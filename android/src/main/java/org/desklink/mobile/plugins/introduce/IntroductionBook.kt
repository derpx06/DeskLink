/*
 * SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only OR LicenseRef-KDE-Accepted-GPL
 */
package org.desklink.mobile.plugins.introduce

import java.security.PrivateKey
import java.security.PublicKey
import java.security.Signature
import java.util.Base64

/**
 * `desklink.introduce` (docs/ANY-TO-ANY.md section 5.2): the signing, the checks and the waiting offers, with no Android in it so
 * three in-process peers can run the whole exchange. The wire shape and the vector are `shared/introduce.json`.
 */
object Introduce {
    const val SIGN_LABEL = "desklink-introduce-v1"
    const val MAX_NAME = 64
    const val MAX_AGE_S = 600L
    const val MAX_FUTURE_S = 120L
    const val OFFER_WAIT_MS = 120_000L
    const val YES_VALID_MS = 300_000L
    const val MAX_WAITING = 8
    const val RETRY_PAIR_MS = 35_000L

    /** How long until the first of [offers] is due to expire (just past its [OFFER_WAIT_MS]); null when none waits. */
    fun nextExpiryInMs(offers: List<Offer>, nowMs: Long): Long? =
        offers.minOfOrNull { it.receivedAtMs + OFFER_WAIT_MS - nowMs }?.let { it.coerceAtLeast(0) + 1 }

    private val NONCE = Regex("""(\d{1,12})\.[0-9a-f]{32}""")
    private val FINGERPRINT = Regex("[0-9a-f]{64}")

    fun signInput(introducerId: String, recipientId: String, to: String, name: String, fingerprint: String, nonce: String): ByteArray =
        "$SIGN_LABEL\n$introducerId\n$recipientId\n$to\n$name\n$fingerprint\n$nonce".toByteArray(Charsets.UTF_8)

    private fun signature(keyAlgorithm: String) =
        Signature.getInstance(if (keyAlgorithm.equals("RSA", ignoreCase = true)) "SHA256withRSA" else "SHA256withECDSA")

    fun sign(key: PrivateKey, input: ByteArray): String = Base64.getEncoder().encodeToString(
        signature(key.algorithm).run { initSign(key); update(input); sign() },
    )

    fun verify(key: PublicKey, input: ByteArray, sig: String): Boolean = runCatching {
        signature(key.algorithm).run { initVerify(key); update(input); verify(Base64.getDecoder().decode(sig)) }
    }.getOrDefault(false)

    fun nonce(nowMs: Long, random: java.security.SecureRandom = java.security.SecureRandom()): String =
        "${nowMs / 1000}." + ByteArray(16).also(random::nextBytes).joinToString("") { "%02x".format(it) }

    /** The nonce's seconds when it is well formed and neither stale nor from the future, else null. */
    fun freshSeconds(nonce: String, nowMs: Long): Long? {
        val seconds = NONCE.matchEntire(nonce)?.groupValues?.get(1)?.toLongOrNull() ?: return null
        val now = nowMs / 1000
        return seconds.takeIf { now - it <= MAX_AGE_S && it - now <= MAX_FUTURE_S }
    }

    fun fingerprintHex(certificateDer: ByteArray): String =
        java.security.MessageDigest.getInstance("SHA-256").digest(certificateDer).joinToString("") { "%02x".format(it) }

    fun validFingerprint(text: String) = FINGERPRINT.matches(text)

    /** The body of one packet for [recipientId]: it names [to], the device the recipient is invited to connect to. */
    fun body(key: PrivateKey, introducerId: String, recipientId: String, to: String, name: String, fingerprint: String, nowMs: Long): Map<String, String> {
        val n = nonce(nowMs)
        val sig = sign(key, signInput(introducerId, recipientId, to, name.take(MAX_NAME), fingerprint, n))
        return mapOf("to" to to, "name" to name.take(MAX_NAME), "fingerprint" to fingerprint, "nonce" to n, "sig" to sig)
    }
}

enum class Refusal { NOT_PAIRED, BAD_SIGNATURE, BAD_TARGET, ALREADY_PAIRED, BAD_FINGERPRINT, BAD_NAME, STALE_NONCE, REPLAY }

/** One introduction waiting for the person's answer. */
data class Offer(val introducerId: String, val to: String, val name: String, val fingerprint: String, val nonce: String, val receivedAtMs: Long)

/**
 * What this device has been offered and answered. A yes means only "when a link to [Offer.to] whose certificate hashes to
 * [Offer.fingerprint] is up, pair with it without comparing a PIN"; nothing is trusted before the pinned handshake.
 */
class IntroductionBook(private val ownId: String, private val clock: () -> Long = System::currentTimeMillis) {
    private val seen = LinkedHashSet<String>()
    private val waiting = ArrayList<Offer>()
    private val yes = HashMap<String, Pair<Offer, Long>>() // by `to`, with when the yes was given

    @Synchronized fun offers(): List<Offer> { expire(); return waiting.toList() }

    sealed interface Result {
        data class Accepted(val offer: Offer) : Result
        data class Refused(val why: Refusal) : Result
    }

    /**
     * A packet from [senderId]. [senderKey]: the key in the *stored* pairing certificate of that sender (null: not paired). Checks
     * in the order of the doc; a nonce is remembered from the moment it passed its freshness check, whatever happens next.
     */
    @Synchronized
    fun receive(senderId: String, senderKey: PublicKey?, body: Map<String, String>, isPaired: (String) -> Boolean): Result {
        expire()
        senderKey ?: return Result.Refused(Refusal.NOT_PAIRED)
        val to = body["to"].orEmpty(); val name = body["name"].orEmpty(); val fp = body["fingerprint"].orEmpty()
        val nonce = body["nonce"].orEmpty(); val sig = body["sig"].orEmpty()
        if (!Introduce.verify(senderKey, Introduce.signInput(senderId, ownId, to, name, fp, nonce), sig)) return Result.Refused(Refusal.BAD_SIGNATURE)
        if (to.isEmpty() || to == ownId || to == senderId) return Result.Refused(Refusal.BAD_TARGET)
        if (isPaired(to)) return Result.Refused(Refusal.ALREADY_PAIRED)
        if (!Introduce.validFingerprint(fp)) return Result.Refused(Refusal.BAD_FINGERPRINT)
        if (name.isEmpty() || name.length > Introduce.MAX_NAME) return Result.Refused(Refusal.BAD_NAME)
        Introduce.freshSeconds(nonce, clock()) ?: return Result.Refused(Refusal.STALE_NONCE)
        if (!seen.add(nonce)) return Result.Refused(Refusal.REPLAY)
        while (seen.size > 512) seen.remove(seen.first())
        val offer = Offer(senderId, to, name, fp, nonce, clock())
        waiting.removeAll { it.introducerId == senderId && it.to == to }
        waiting.add(offer)
        while (waiting.size > Introduce.MAX_WAITING) waiting.removeAt(0)
        return Result.Accepted(offer)
    }

    /** The person's answer. No is the default and leaves nothing but the nonce. */
    @Synchronized
    fun answer(offer: Offer, accept: Boolean): Boolean {
        expire()
        if (!waiting.remove(offer)) return false
        if (accept) yes[offer.to] = offer to clock()
        return true
    }

    /** Whether a yes stands for [to] and the certificate that hashes to [fingerprintHex] (the link's own, never a claimed one). */
    @Synchronized
    fun yesFor(to: String, fingerprintHex: String): Boolean {
        expire()
        val held = yes[to]?.first ?: return false
        if (held.fingerprint == fingerprintHex) return true
        yes.remove(to) // a link presenting any other certificate drops the yes
        return false
    }

    @Synchronized fun hasYes(to: String): Boolean { expire(); return to in yes }

    @Synchronized fun clearYes(to: String) { yes.remove(to) }

    /** Which side sends the ordinary pair request: the lower device id. */
    fun initiates(peerId: String) = ownId < peerId

    @Synchronized
    private fun expire() {
        val now = clock()
        waiting.removeAll { now - it.receivedAtMs > Introduce.OFFER_WAIT_MS }
        yes.values.removeAll { now - it.second > Introduce.YES_VALID_MS }
    }
}
