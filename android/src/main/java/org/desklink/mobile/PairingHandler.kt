/*
 * SPDX-FileCopyrightText: 2023 Albert Vaca Cintora <albertvaka@gmail.com>
 *
 * SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only OR LicenseRef-KDE-Accepted-GPL
 */
package org.desklink.mobile

import android.util.Log
import androidx.annotation.VisibleForTesting
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancelChildren
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import org.bouncycastle.util.Arrays
import org.desklink.mobile.helpers.DeviceHelper
import org.desklink.mobile.protocol.desklinkv9.DeskLinkProtocol
import org.desklink.mobile.helpers.security.SslHelper
import org.desklink.mobile.R
import java.security.MessageDigest
import java.security.SecureRandom
import java.security.cert.Certificate
import java.nio.ByteBuffer
import java.util.Locale
import kotlin.math.abs
import kotlin.time.Duration.Companion.seconds

class PairingHandler(private val device: Device, private val callback: PairingCallback, var state: PairState) {
    enum class PairState {
        NotPaired,
        Requested,
        RequestedByPeer,
        Paired
    }

    interface PairingCallback {
        fun incomingPairRequest()

        /** This side asked and there is a code to compare now. */
        fun codeReady() = Unit

        fun pairingFailed(error: String)

        fun pairingSuccessful()

        fun unpaired(device: Device)
    }

    private val pairingJob = SupervisorJob()
    private val pairingScope = CoroutineScope(Dispatchers.IO + pairingJob + org.desklink.mobile.helpers.Guarded.handler("pairing"))
    private var pairingTimestamp = 0L

    /** The negotiation a pairing notification was shown for; see [acceptPairing]. */
    val negotiationTimestamp: Long
        get() = pairingTimestamp

    // Serialises the accept/reject/timeout race. The timeout coroutine and a
    // notification tap used to interleave so the phone sent pair:false, then
    // pair:true, and ended up Paired while the desktop had already given up.
    private val stateLock = Any()

    /**
     * The certificate this negotiation is for: the one on the link when the
     * user accepted, or the one whose fingerprint the scanned QR code vouched
     * for. Completion is refused if the link changed since, and it is exactly
     * this certificate that gets pinned — not whatever link happens to be
     * first when the confirmation lands.
     */
    @Volatile
    var negotiatedCertificate: Certificate? = null
        private set
    private var lastNotPairedNotice = 0L

    /**
     * The two random numbers behind the six digits, swapped so that neither side (nor anyone between them) can choose its own
     * after seeing the other's:
     *
     * 1. request `{pair, timestamp, commit}`: only the hash of the asker's number;
     * 2. answer `{pair, nonce}`: the asked side's number;
     * 3. `{pair, reveal}`: the asker's number, which must match its hash.
     *
     * Without the commitment the code could be searched: it hung on the keys and the asker's timestamp alone, so a man in the
     * middle tried keys until both screens agreed. Mirrored on the desktop (`pairing.rs`, `Exchange`). Null in a QR pairing.
     */
    private class Exchange(val commit: String = "") {
        val mine = ByteArray(NONCE_LENGTH).also(SecureRandom()::nextBytes)
        /** The peer's number: with it there is a code to compare. */
        var theirs: ByteArray? = null
        /** On the asking side: this person said the codes match. */
        var confirmed = false
        /** On the asking side: the peer accepted. */
        var accepted = false
    }

    @Volatile private var exchange: Exchange? = null

    /** The pending request came with the proof of the QR code this device shows: there is no code to compare. */
    @Volatile private var askedByQr = false

    /** This side asked, and its person has already said that the codes match. */
    val confirmed: Boolean get() = exchange?.confirmed == true

    // Whether this device takes the leading role against the peer.
    //
    // The same comparison the desktop makes in `device_links::local_goes_first`,
    // and the same one the WebRTC coordinator uses to pick an initiator. It
    // must stay identical on both sides: two role elections that can disagree
    // is a permanent flap, not a race that resolves.
    private fun localGoesFirst(): Boolean =
        DeviceHelper.getDeviceId(device.context) < device.deviceId

    // Starts, or restarts, the timeout for the negotiation in flight.
    //
    // One value for both roles — the desktop uses a single `PAIR_TIMEOUT_SECS`
    // for the same reason. Expiry now tells the peer, so the two ends no longer
    // need their timeouts ordered against each other to avoid both blaming the
    // other when they give up in the same second.
    private fun armTimer() {
        cancelTimer()
        pairingScope.launch {
            delay(pairTimeoutSeconds.seconds)
            val expired = synchronized(stateLock) {
                val negotiating = state == PairState.Requested || state == PairState.RequestedByPeer
                if (negotiating) this@PairingHandler.state = PairState.NotPaired
                negotiating
            }
            if (!expired) return@launch
            Log.w("PairingHandler", "Pairing timed out")
            // Tell the peer rather than failing silently, so its prompt is
            // withdrawn instead of being left on screen.
            sendPairFalse()
            callback.pairingFailed(device.context.getString(R.string.error_timed_out))
        }
    }

    // Sends `pair:false` over the bootstrap link, if there is one.
    //
    // Deliberately asks `hasBootstrapLink` rather than `isReachable`.
    // `isReachable` is also true when only the WebRTC feature transport is up,
    // but `desklink.pair` is a bootstrap-only packet: it skips the WebRTC
    // branch in `sendPacketBlocking` and falls through to an empty link list,
    // where the send is dropped and **no callback ever fires**. The guard read
    // as "the peer is there" while the packet went nowhere.
    private fun sendPairFalse(settlesDebtOf: String? = null) {
        if (!device.hasBootstrapLink) {
            Log.i("PairingHandler", "No bootstrap link for pair:false; the peer will be told when it next sends anything")
            return
        }
        val np = NetworkPacket(NetworkPacket.PACKET_TYPE_PAIR)
        np["pair"] = false
        if (settlesDebtOf == null) device.sendPacket(np) else device.sendPacket(np, settlesDebt(device.context, settlesDebtOf))
    }

    /**
     * A link to this computer exists: if this phone unpaired it while it could not tell it, tell it now (once per link; the debt is
     * cleared when the packet is sent). Never while a pairing is being negotiated.
     */
    fun sendOwedPairFalse() {
        val context = device.context
        val id = device.deviceId
        if (!org.desklink.mobile.helpers.OwedPairFalse.owes(context, id)) return
        // A QR scan for this very computer is in progress: its proof goes out next on this link, and a pair:false ahead of it would
        // end the session the scan is opening. The debt stays (a failed scan leaves it to the next link; a pairing clears it).
        if (QrPairing.pendingDesktopId == id) return
        // Only the computer that was unpaired is told: the link must show that certificate, not just claim the id.
        val linkFingerprint = runCatching { org.desklink.mobile.helpers.OwedPairFalse.fingerprint(device.certificate) }.getOrNull()
        if (!org.desklink.mobile.helpers.OwedPairFalse.mayTell(context, id, linkFingerprint)) return
        // The check and the enqueue are one step under the state lock: a pairing that starts meanwhile is not met by a pair:false.
        synchronized(stateLock) {
            if (state != PairState.NotPaired || !device.hasBootstrapLink) return
            Log.i("PairingHandler", "Telling $id we unpaired it while it was out of reach")
            val np = NetworkPacket(NetworkPacket.PACKET_TYPE_PAIR)
            np["pair"] = false
            device.sendPacket(np, settlesDebt(context, id))
        }
    }

    private fun settlesDebt(context: android.content.Context, id: String) = object : Device.SendPacketStatusCallback() {
        override fun onSuccess() = org.desklink.mobile.helpers.OwedPairFalse.clear(context, id)
        override fun onFailure(e: Throwable) = Unit // still owed: the next link tries again
    }

    fun packetReceived(np: NetworkPacket) {
        val wantsPair = np.getBoolean("pair")
        // Steps 2 and 3 of the [Exchange]: neither a request nor an acceptance, and the timer runs on.
        if (wantsPair && np.has("nonce")) return receiveNonce(np.getString("nonce"))
        if (wantsPair && np.has("reveal")) return receiveReveal(np.getString("reveal"))
        // A crossing request this side would follow but whose stamp is far from this clock (a replay, or a skewed
        // clock) is ignored *before* the timer is touched: re-arming here would let such packets keep our own
        // request alive forever. The desktop makes the same check before it adopts one.
        if (wantsPair && state == PairState.Requested) {
            val crossing = np.getLong("timestamp", -1L)
            if (crossing != -1L && !localGoesFirst() && !timestampIsPlausible(crossing)) {
                Log.w("PairingHandler", "Ignoring a crossing pair request with an implausible timestamp")
                return
            }
        }
        cancelTimer()
        if (wantsPair) {
            // A *request* carries a timestamp; a plain acceptance does not.
            // That distinction already breaks the acknowledgement loop below,
            // and it is what makes a crossing request recognisable.
            val incomingTimestamp = np.getLong("timestamp", -1L)
            when (state) {
                PairState.Requested -> {
                    if (incomingTimestamp == -1L) {
                        // The peer answered us: the ordinary happy path. A scanned QR code vouched for its certificate; without
                        // one it counts together with this person's own yes to the code, and never before there is one:
                        // anyone between the two devices can send an acceptance.
                        val pending = exchange
                        if (proofSent) {
                            pairingDone()
                        } else if (pending?.theirs == null) {
                            refuse(R.string.error_no_safe_code)
                        } else {
                            pending.accepted = true
                            armTimer()
                            finishRequest()
                        }
                    } else if (localGoesFirst()) {
                        // Both sides asked at once and this one leads. Its
                        // request stands; the peer will prompt when it arrives.
                        Log.i("PairingHandler", "Ignoring a crossing pair request; this device leads")
                        armTimer()
                    } else {
                        // This side follows: abandon our own request and adopt
                        // the leader's negotiation, timestamp included.
                        //
                        // Treating a crossing request as an acceptance — which
                        // is what this did — completed the pairing with neither
                        // user ever shown a verification key, throwing away the
                        // only defence against a man in the middle while TLS
                        // still trusts anything. It also left each side keyed
                        // off its own timestamp, so the two screens showed
                        // different codes.
                        Log.i("PairingHandler", "Adopting the peer's crossing pair request; this device follows")
                        answerRequest(np, incomingTimestamp)
                    }
                }
                PairState.RequestedByPeer -> {
                    // Rearm. `cancelTimer()` runs at the top of this method,
                    // before the state is even examined, so returning here left
                    // the 25s prompt with **no timer at all** — a peer that
                    // merely resent its request made the prompt hang forever.
                    Log.w(
                        "PairingHandler",
                        "Ignoring second pairing request before the first one timed out"
                    )
                    armTimer()
                }

                PairState.Paired -> {
                    // A request from a device this side already trusts is a
                    // re-confirmation, not a new negotiation.
                    //
                    // This used to unpair — dropping the trusted-device record
                    // and certificate — and then re-enter as a fresh incoming
                    // request. The desktop client keeps its trust in the same
                    // situation, so the two ends ended up permanently
                    // disagreeing about whether they were paired: the phone had
                    // forgotten the desktop while the desktop still trusted the
                    // phone.
                    //
                    // Only a *request* is answered. From protocol v8 onwards a
                    // request carries a `timestamp` and a plain acceptance does
                    // not, so the two are distinguishable — and testing for it
                    // is what makes this terminate. Replying to every
                    // `pair: true` would reply to the peer's acknowledgement and
                    // ping-pong forever, which is the acknowledgement loop the
                    // pre-v8 protocol could not avoid and the original reason
                    // this case unpaired instead of replying.
                    if (incomingTimestamp == -1L) {
                        Log.i("PairingHandler", "Ignoring a pair acknowledgement; already paired")
                    } else {
                        Log.i(
                            "PairingHandler",
                            "Re-confirming an existing pairing instead of unpairing",
                        )
                        val acknowledgement = NetworkPacket(NetworkPacket.PACKET_TYPE_PAIR)
                        acknowledgement["pair"] = true
                        device.sendPacket(acknowledgement)
                    }
                }

                PairState.NotPaired -> {
                    if (incomingTimestamp == -1L) {
                        // Drop it, and **do not tear anything down**. This
                        // used to call `unpaired(device)`, whose teardown
                        // does `edit { clear() }` on the whole per-device
                        // preferences file — so a single malformed packet,
                        // from an unauthenticated peer before any pairing
                        // existed, wiped this device's stored state.
                        Log.w("PairingHandler", "Ignoring a pair request with no timestamp")
                        return
                    }
                    if (!timestampIsPlausible(incomingTimestamp)) {
                        Log.w("PairingHandler", "Refusing a pair request with an implausible timestamp")
                        refuse(R.string.error_clocks_not_match)
                        return
                    }
                    answerRequest(np, incomingTimestamp)
                }
            }
        } else {
            Log.i("PairingHandler", "Unpair request received")
            when (state) {
                PairState.NotPaired -> Log.i("PairingHandler", "Ignoring unpair request for already unpaired device")
                // Requested: We started pairing and got rejected
                // RequestedByPeer: They stared pairing, then cancelled
                PairState.Requested, PairState.RequestedByPeer -> {
                    // A refused QR proof is, in practice, a code that was replaced (it rotates after a few minutes).
                    val refusedProof = proofSent && state == PairState.Requested
                    state = PairState.NotPaired
                    proofSent = false
                    callback.pairingFailed(device.context.getString(if (refusedProof) R.string.qr_error_expired else R.string.error_canceled_by_other_peer))
                }

                PairState.Paired -> {
                    state = PairState.NotPaired
                    callback.unpaired(device)
                    // Said once: otherwise the computer is simply gone from here.
                    val said = device.context.getString(R.string.pairing_ended_there, device.name)
                    android.os.Handler(android.os.Looper.getMainLooper()).post {
                        org.desklink.mobile.ui.compose.components.DeskToast.show(device.context, said, true)
                    }
                }
            }
        }
    }

    /** The peer's request becomes the negotiation; the answer is our number. The person is asked once there is a code. */
    private fun answerRequest(np: NetworkPacket, timestamp: Long) {
        val commit = np.getString("commit")
        if (!answeringAllowed(System.currentTimeMillis())) return refuse(R.string.error_too_many_requests)
        if (commit.length != NONCE_LENGTH * 2) {
            refuse(R.string.error_no_safe_code)
            // Its request came by itself, so no screen here waits for the answer.
            val said = device.context.getString(R.string.error_no_safe_code)
            android.os.Handler(android.os.Looper.getMainLooper()).post {
                org.desklink.mobile.ui.compose.components.DeskToast.show(device.context, said, true)
            }
            return
        }
        val fresh = Exchange(commit)
        synchronized(stateLock) {
            proofSent = false
            askedByQr = false
            exchange = fresh
            pairingTimestamp = timestamp
            state = PairState.RequestedByPeer
        }
        armTimer()
        device.sendPacket(pairPacket(true).apply { this["nonce"] = hex(fresh.mine) })
    }

    /** Each of these two is taken once, and only by the side and in the state it belongs to. */
    private fun receiveNonce(nonce: String) {
        val mine = synchronized(stateLock) {
            val pending = exchange
            if (state != PairState.Requested || pending == null || pending.theirs != null) return
            pending.theirs = unhex(nonce) ?: return
            pending.mine
        }
        device.sendPacket(pairPacket(true).apply { this["reveal"] = hex(mine) })
        callback.codeReady()
        // An introduction this person said yes to, for this very certificate: no code to compare (docs/ANY-TO-ANY.md 5.2).
        if (runCatching { org.desklink.mobile.plugins.introduce.Introductions.vouchedFor(device) }.getOrDefault(false)) confirmPairing()
    }

    private fun receiveReveal(reveal: String) {
        val honest = synchronized(stateLock) {
            val pending = exchange
            if (state != PairState.RequestedByPeer || pending == null || pending.theirs != null) return
            val nonce = unhex(reveal)?.takeIf { commitment(it) == pending.commit }
            pending.theirs = nonce
            nonce != null
        }
        if (!honest) return refuse(R.string.error_no_safe_code)
        callback.incomingPairRequest()
        if (runCatching { org.desklink.mobile.plugins.introduce.Introductions.autoAccept(device) }.getOrDefault(false)) acceptPairing()
    }

    /** The asking side's person says the codes match. Paired once the peer has accepted too. */
    fun confirmPairing() {
        synchronized(stateLock) {
            val pending = exchange
            if (state != PairState.Requested || pending?.theirs == null) {
                Log.w("PairingHandler", "Ignoring a confirmation: there is no code to compare")
                return
            }
            negotiatedCertificate = device.certificate
            pending.confirmed = true
        }
        finishRequest()
    }

    private fun finishRequest() {
        val done = synchronized(stateLock) {
            (state == PairState.Requested && exchange?.let { it.confirmed && it.accepted } == true).also { if (it) exchange = null }
        }
        if (!done) return
        cancelTimer()
        pairingDone()
    }

    /** Ends a negotiation that cannot be made safe: the peer hears it at once and the person why. */
    private fun refuse(why: Int) {
        cancelTimer()
        state = PairState.NotPaired
        sendPairFalse()
        callback.pairingFailed(device.context.getString(why))
    }

    private fun pairPacket(pair: Boolean) = NetworkPacket(NetworkPacket.PACKET_TYPE_PAIR).apply { this["pair"] = pair }

    /** Whether a peer's request stamp is within 5 minutes of this clock; the desktop's `timestamp_is_plausible`. */
    @VisibleForTesting
    internal fun timestampIsPlausible(timestamp: Long): Boolean =
        abs(timestamp - System.currentTimeMillis() / 1000L) <= allowedTimestampDifferenceSeconds

    /** The six digits both screens show, once both numbers are here. */
    fun verificationKey(): String? = synchronized(stateLock) {
        val pending = exchange ?: return null
        val theirs = pending.theirs ?: return null
        val (asker, asked) = when (state) {
            PairState.Requested -> pending.mine to theirs
            PairState.RequestedByPeer -> theirs to pending.mine
            else -> return null
        }
        verificationCode(SslHelper.certificate.publicKey.encoded, device.certificate.publicKey.encoded, asker, asked, pairingTimestamp)
    }

    /** The peer asked and there is something to answer: its code to compare, or the proof of the code it scanned. */
    val answerable: Boolean
        get() = synchronized(stateLock) { state == PairState.RequestedByPeer && (askedByQr || exchange?.theirs != null) }

    fun requestPairing() {
        if (state == PairState.RequestedByPeer) {
            // Asking back is not an answer: nobody here has said the codes match. Its question comes up again.
            if (answerable) callback.incomingPairRequest()
            return
        }

        cancelTimer()

        if (state == PairState.Paired) {
            Log.w("PairingHandler", "requestPairing was called on an already paired device")
            callback.pairingFailed(device.context.getString(R.string.error_already_paired))
            return
        }

        if (!device.isReachable) {
            callback.pairingFailed(device.context.getString(R.string.error_not_reachable))
            return
        }

        // Re-sending a request must not restamp the negotiation. A peer already
        // sitting in RequestedByPeer ignores the duplicate and keeps the
        // original timestamp, so a fresh one here leaves the two users comparing
        // different codes for the same pairing.
        val asking = synchronized(stateLock) {
            proofSent = false
            val pending = exchange.takeIf { state == PairState.Requested }
                ?: Exchange().also { pairingTimestamp = System.currentTimeMillis() / 1000L }
            exchange = pending
            state = PairState.Requested
            pending
        }
        armTimer()

        val statusCallback: Device.SendPacketStatusCallback = object : Device.SendPacketStatusCallback() {
            override fun onSuccess() {}

            override fun onFailure(e: Throwable) {
                cancelTimer()
                Log.e("PairingHandler", "Exception sending pairing request", e)
                this@PairingHandler.state = PairState.NotPaired
                callback.pairingFailed(device.context.getString(R.string.device_not_reachable))
            }
        }
        val np = NetworkPacket(NetworkPacket.PACKET_TYPE_PAIR)
        np["pair"] = true
        np["timestamp"] = pairingTimestamp
        np["commit"] = commitment(asking.mine)
        device.sendPacket(np, statusCallback)
    }

    /**
     * Accepts the peer's pending request — only that, and only the negotiation
     * the user was shown when [expectedTimestamp] is given. Without the guard a
     * tap (or any app firing the old exported intent) paired a device in any
     * state, including one that had never asked.
     */
    fun acceptPairing(expectedTimestamp: Long? = null) {
        synchronized(stateLock) {
            if (state != PairState.RequestedByPeer) {
                Log.w("PairingHandler", "Ignoring accept: no pairing request is pending")
                return
            }
            if (!askedByQr && exchange?.theirs == null) {
                Log.w("PairingHandler", "Ignoring accept: there is no code to compare yet")
                return
            }
            if (expectedTimestamp != null && expectedTimestamp != pairingTimestamp) {
                Log.w("PairingHandler", "Ignoring accept for a superseded pairing request")
                return
            }
            negotiatedCertificate = device.certificate
            cancelTimer()
        }
        val stateCallback = object : Device.SendPacketStatusCallback() {
            override fun onSuccess() {
                pairingDone()
            }

            override fun onFailure(e: Throwable) {
                Log.e("PairingHandler", "Exception sending accept pairing packet", e)
                this@PairingHandler.state = PairState.NotPaired
                callback.pairingFailed(device.context.getString(R.string.error_not_reachable))
            }
        }
        val np = NetworkPacket(NetworkPacket.PACKET_TYPE_PAIR)
        np["pair"] = true
        device.sendPacket(np, stateCallback)
    }

    /**
     * QR pairing: send the scanned code's proof instead of a prompt request.
     * The desktop answers with a plain `pair:true` (handled by the Requested
     * branch of [packetReceived], completing via [pairingDone]) or `pair:false`.
     */
    /** A QR proof was sent and has not been answered yet: a refusal then means the code is no good any more. */
    @Volatile private var proofSent = false

    fun requestPairingWithProof(mac: String, verifiedCertificate: Certificate) {
        proofSent = true
        val repairs = synchronized(stateLock) {
            // Already paired with this very desktop: still send the proof, so a
            // desktop that lost its record is repaired, but leave our state.
            if (state != PairState.Paired) {
                negotiatedCertificate = verifiedCertificate
                exchange = null
                state = PairState.Requested
                armTimer()
                false
            } else true
        }
        val np = NetworkPacket(DeskLinkProtocol.PACKET_TYPE_PAIR_QR)
        np["mac"] = mac
        device.sendPacket(np, object : Device.SendPacketStatusCallback() {
            override fun onSuccess() = Unit
            override fun onFailure(e: Throwable) {
                // A computer already paired stays paired: the proof was only to repair its side.
                val asked = synchronized(stateLock) {
                    (state == PairState.Requested).also { if (it) state = PairState.NotPaired }
                }
                if (asked) cancelTimer()
                // Accepted before the send was reported as failed: it arrived, and there is nothing to say.
                if (asked || repairs) callback.pairingFailed(device.context.getString(R.string.error_not_reachable))
            }
        })
    }

    /**
     * The shower of a pairing code got a valid proof: the scanner's request stands as if it had asked, for the certificate on its
     * link, and the person is asked through the existing consent ([PairingCallback.incomingPairRequest]). False when a negotiation
     * is already running.
     */
    fun beginQrApproval(certificate: Certificate): Boolean {
        synchronized(stateLock) {
            if (state != PairState.NotPaired) return false
            pairingTimestamp = System.currentTimeMillis() / 1000L
            negotiatedCertificate = certificate
            exchange = null
            askedByQr = true
            state = PairState.RequestedByPeer
            armTimer()
        }
        callback.incomingPairRequest()
        return true
    }

    /** A link with a different certificate replaced the one being negotiated on. */
    fun abandonNegotiation() {
        val abandoned = synchronized(stateLock) {
            val negotiating = state == PairState.Requested || state == PairState.RequestedByPeer
            if (negotiating) {
                cancelTimer()
                state = PairState.NotPaired
            }
            negotiating
        }
        if (abandoned) {
            device.hidePairingNotification()
            callback.pairingFailed(device.context.getString(R.string.error_canceled_by_other_peer))
        }
    }

    /** Rejects the pending request the notification was shown for, if still pending. */
    fun rejectPairingRequest(expectedTimestamp: Long) {
        synchronized(stateLock) {
            if (state != PairState.RequestedByPeer || expectedTimestamp != pairingTimestamp) return
        }
        cancelPairing()
    }

    fun cancelPairing() {
        cancelTimer()
        val wasPaired = state == PairState.Paired
        state = PairState.NotPaired
        sendPairFalse()
        // Rejecting a device this side already trusted must drop the persisted
        // record too, or it comes back paired on the next reconnect and the
        // user's "no" is silently undone. Reject and unpair differ in wording,
        // not in effect — the desktop's `reject_pair` was fixed the same way.
        if (wasPaired) {
            callback.unpaired(device)
        }
        callback.pairingFailed(device.context.getString(R.string.error_canceled_by_user))
    }

    @VisibleForTesting
    fun pairingDone() {
        proofSent = false
        val linkUnchanged = synchronized(stateLock) {
            val expected = negotiatedCertificate
            val unchanged = expected == null ||
                runCatching { device.certificate == expected }.getOrDefault(false)
            if (!unchanged) {
                state = PairState.NotPaired
                negotiatedCertificate = null
            }
            unchanged
        }
        if (!linkUnchanged) {
            // The link was replaced between the approval and its confirmation:
            // pinning now could pin someone else (CVE-2020-26164's pattern).
            Log.w("PairingHandler", "Refusing to complete pairing: the link changed")
            callback.pairingFailed(device.context.getString(R.string.error_canceled_by_other_peer))
            return
        }
        Log.i("PairingHandler", "Pairing done")
        state = PairState.Paired
        kotlin.runCatching {
            org.desklink.mobile.helpers.AppLog.event("pairing", "paired ${org.desklink.mobile.helpers.AppLog.id(device.deviceId)}")
            callback.pairingSuccessful()
        }.onFailure { e ->
            Log.e("PairingHandler", "Exception in pairingSuccessful callback, unpairing", e)
            state = PairState.NotPaired
        }
    }

    /**
     * Tells a peer that still believes it is paired that this side is not.
     *
     * This is the self-heal for the case where one device unpaired while the
     * other was unreachable. It cannot be expressed with [unpair]: that returns
     * early when already `NotPaired` — which is what makes it idempotent — so it
     * never transmits in exactly the situation this exists for. It also must not
     * be confused with cancelling a pairing that is genuinely in progress, so
     * the caller is responsible for only invoking it in `NotPaired`.
     */
    fun notifyPeerNotPaired() {
        if (state != PairState.NotPaired || !device.isReachable) return
        // Damped. This is driven by inbound feature packets, and a peer that
        // still believes it is paired can deliver a burst of them before it
        // processes the first reply — without this, one burst queues one
        // `pair:false` per packet.
        val now = System.currentTimeMillis()
        if (now - lastNotPairedNotice < notPairedNoticeIntervalMillis) return
        lastNotPairedNotice = now

        Log.i("PairingHandler", "Telling a peer that we are no longer paired")
        val np = NetworkPacket(NetworkPacket.PACKET_TYPE_PAIR)
        np["pair"] = false
        device.sendPacket(np)
    }

    fun unpair() {
        if (state == PairState.NotPaired) {
            cancelTimer()
            Log.i("PairingHandler", "Ignoring duplicate local unpair request")
            return
        }
        // The certificate being unpaired, read while it is still the pairing's.
        val fingerprint = runCatching { org.desklink.mobile.helpers.OwedPairFalse.fingerprint(device.certificate) }.getOrNull()
        state = PairState.NotPaired
        cancelTimer()
        // Always owed until the packet is on its way: a pair:false lost in the queue, or never sendable, is paid by the next link.
        runCatching { org.desklink.mobile.helpers.OwedPairFalse.owe(device.context, device.deviceId, fingerprint) }
        sendPairFalse(settlesDebtOf = device.deviceId)
        // The local revocation commits regardless of whether the peer heard.
        // If it did not, it keeps behaving as paired until it next sends a
        // feature packet, which `notifyPeerNotPaired` answers with `pair:false`.
        // Beside that self-heal, a `pair:false` that could not be sent is owed (OwedPairFalse).
        callback.unpaired(device)
    }

    private fun cancelTimer() {
        pairingJob.cancelChildren()
    }

    companion object {
        /** The person's own cancel comes back through [PairingCallback.pairingFailed] like a failure; it is not one and must not be shown as one. */
        @JvmStatic
        fun isUserCancel(context: android.content.Context, error: String) = error == context.getString(R.string.error_canceled_by_user)
        /**
         * How long a pairing negotiation waits, in either direction.
         *
         * One value for both roles, matching the desktop's `PAIR_TIMEOUT_SECS`
         * and the 60 s the protocol documents (two people compare and confirm). The old 25s-incoming / 30s-outgoing
         * split existed only because expiry was silent: if both sides gave up in
         * the same second, each reported that the other had failed. `armTimer`
         * now sends `pair:false`, so the ordering trick is no longer load-bearing.
         */
        private const val pairTimeoutSeconds = 60

        private const val allowedTimestampDifferenceSeconds = 300 // 5 minutes: the signaling's window (MAX_AGE_MILLIS), and the desktop's
        private const val notPairedNoticeIntervalMillis = 5_000L

        private const val NONCE_LENGTH = 32

        /**
         * How many pair requests this app answers in a minute. Whoever asks learns the code the asked side *would* show before
         * revealing its own number, so unlimited silent retries would be guesses at a chosen code. The same on the desktop.
         */
        private const val ANSWERS_PER_MINUTE = 10
        private val answered = ArrayDeque<Long>()

        @VisibleForTesting
        internal fun answeringAllowed(now: Long): Boolean = synchronized(answered) {
            answered.removeAll { abs(now - it) >= 60_000L }
            (answered.size < ANSWERS_PER_MINUTE).also { if (it) answered.addLast(now) }
        }

        @VisibleForTesting
        internal fun forgetAnswered() = synchronized(answered) { answered.clear() }

        private fun hex(bytes: ByteArray) = bytes.joinToString("") { "%02x".format(Locale.ROOT, it) }

        private fun unhex(text: String): ByteArray? {
            if (text.length != NONCE_LENGTH * 2 || !text.all { it in '0'..'9' || it in 'a'..'f' }) return null
            return ByteArray(NONCE_LENGTH) { text.substring(it * 2, it * 2 + 2).toInt(16).toByte() }
        }

        private fun sha256(vararg parts: ByteArray): ByteArray =
            MessageDigest.getInstance("SHA-256").apply { parts.forEach(::update) }.digest()

        @VisibleForTesting
        internal fun commitment(nonce: ByteArray): String = hex(sha256("desklink-pair-commit-v1".toByteArray(Charsets.US_ASCII), nonce))

        /**
         * Six digits both screens show: SHA-256 over a label, the two keys (larger first), the asker's and the asked side's
         * numbers and the timestamp in decimal ASCII; the first four digest bytes, big-endian, mod 10^6, zero-padded. Pinned on
         * the desktop too (`pairing.rs`, `verification_code`).
         */
        internal fun verificationCode(a: ByteArray, b: ByteArray, asker: ByteArray, asked: ByteArray, timestamp: Long): String {
            val (larger, smaller) = if (Arrays.compareUnsigned(a, b) < 0) b to a else a to b
            val hash = sha256(
                "desklink-pair-code-v1".toByteArray(Charsets.US_ASCII), larger, smaller, asker, asked,
                timestamp.toString().toByteArray(Charsets.US_ASCII),
            )
            val value = ByteBuffer.wrap(hash, 0, 4).int.toLong() and 0xFFFFFFFFL
            return String.format(Locale.ROOT, "%06d", value % 1_000_000)
        }
    }

}
