/*
 * SPDX-FileCopyrightText: 2026 DeskLink contributors
 *
 * SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only OR LicenseRef-KDE-Accepted-GPL
 */

package org.desklink.mobile.plugins.permissions

import android.util.Log
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.setValue
import org.desklink.mobile.DeskLinkApplication
import org.desklink.mobile.Device
import org.desklink.mobile.NetworkPacket
import org.desklink.mobile.R
import org.desklink.mobile.helpers.ThreadHelper
import org.desklink.mobile.plugins.Plugin
import org.desklink.mobile.plugins.PluginFactory.LoadablePlugin
import org.desklink.mobile.plugins.desksettings.AskBook
import org.desklink.mobile.plugins.desksettings.Asks
import org.desklink.mobile.protocol.desklinkv9.DeskLinkProtocol
import org.desklink.mobile.webrtc.SyncDigest

/**
 * `desklink.permissions` (docs/ANY-TO-ANY.md section 2): tells the peer what this device allows IT to do, on feature-ready and on
 * every change; and keeps what the peer says in [PeerPermissions]. A peer's packet is a report: the only thing it changes here is
 * that store.
 */
@LoadablePlugin
class PermissionsPlugin : Plugin() {
    override val displayName: String
        get() = context.getString(R.string.pref_plugin_permissions)

    override val description: String
        get() = context.getString(R.string.pref_plugin_permissions_desc)

    /** The rev the peer last heard from this link, so a resume that changed nothing sends nothing. */
    @Volatile private var lastRev: String? = null

    /** What this phone answered to fix requests it did not act on, by `f|id`, with when: told in every report for [ANSWER_KEEP_MS]. */
    private val answers = java.util.concurrent.ConcurrentHashMap<String, Pair<FixAnswer, Long>>()

    private fun liveAnswers(now: Long = System.currentTimeMillis()): List<FixAnswer> {
        answers.entries.removeIf { now - it.value.second >= ANSWER_KEEP_MS }
        return answers.values.sortedBy { it.second }.map { it.first }.takeLast(FixAnswer.MAX_ANS)
    }

    /** Tells the peer, in the next report, what became of its request (`declined` or `unsupported`); sent at once, never queued silently. */
    fun answer(a: FixAnswer) {
        answers["${a.feature}|${a.id}"] = a to System.currentTimeMillis()
        sendReport()
    }

    /** Where this phone's fix requests to the peer stand (one pending per `f|id`, docs/HEALTH.md section 5). */
    val fixBook = AskBook()

    /** Bumped on every change to [fixBook]: the screens read it to recompose. */
    var fixChanged by mutableIntStateOf(0)
        private set

    private val nonce = java.util.concurrent.atomic.AtomicLong(System.currentTimeMillis())

    private fun fixKey(feature: String?, id: String) = "${feature ?: "*"}|$id"

    /** Where the request for [id] of [feature] (null: the whole device) stands; null when there is none. */
    fun fixState(feature: String?, id: String): AskBook.State? = fixBook.state(fixKey(feature, id))

    /**
     * Whether the peer can be asked for [b] (a peer-side blocker of [feature]) by `desklink.fix.request`: its handover lists the
     * packet, and the fix is one it can show. Switch fixes keep their own ask (`settings.request`).
     */
    fun fixAskable(b: Health.Blocker): Boolean = b.side == Health.Side.PEER && b.action == Health.Action.ASK && b.fix != null &&
        !b.fix.wire.startsWith("switch:") && org.desklink.mobile.webrtc.WebRtcFeatureProfile.peerAccepts(device.deviceId, DeskLinkProtocol.PACKET_TYPE_FIX_REQUEST)

    /**
     * "Ask <computer>": one pending ask per `(f, id)`; an ask nobody pressed for ([manual] false) at most every 5 minutes and never
     * after Not now. A link not ready is said ("Couldn't reach") and sent once it is. Returns whether an ask was made.
     */
    fun askFix(feature: String?, b: Health.Blocker, manual: Boolean = true): Boolean {
        if (!fixAskable(b)) return false
        val key = fixKey(feature, b.id)
        if (!fixBook.mayAsk(key, manual)) return false
        val request = FixRequest(feature ?: "*", b.id, b.fix!!.wire, nonce.incrementAndGet())
        fixBook.asked(key, delivered = device.hasActiveWebRtcFeatureTransport)
        askNonce[key] = request.nonce
        // Kept: a request into a link that was already dead is sent again (retryFixAsks).
        pendingFix[key] = request to b.fix
        if (device.hasActiveWebRtcFeatureTransport) {
            sendFix(key, request)
            FixNotices.asked(context, device, request, b.fix)
        }
        redrawNowAndAfterTheWait()
        return true
    }

    private val pendingFix = java.util.concurrent.ConcurrentHashMap<String, Pair<FixRequest, Health.Fix>>()

    /** Nobody answering is a state change nothing else announces: the screens redraw when the wait ends. */
    private fun redrawNowAndAfterTheWait() {
        fixChanged++
        android.os.Handler(android.os.Looper.getMainLooper()).postDelayed({ fixChanged++ }, Asks.WAIT_MS + 50)
    }

    /** The nonce of each pending ask: an answer counts only for the request it names. */
    private val askNonce = java.util.concurrent.ConcurrentHashMap<String, Long>()

    private fun sendFix(key: String, r: FixRequest) {
        device.sendPacket(r.toPacket(), object : org.desklink.mobile.UserActionCallback() {
            override fun onSuccess() = Unit
            override fun onFailure(e: Throwable) {
                fixBook.failed(key)
                fixChanged++
            }
        })
    }

    /** The peer's report settled asks: a requirement gone is done, an answer is Not now (or "can't"); each tells the person. */
    private fun settleFixAsks(report: PermissionReport) {
        if (report.health < 1) return
        for (key in fixBook.keys()) {
            if (fixBook.state(key) == AskBook.State.DECLINED) continue
            val (feature, id) = key.split("|", limit = 2).let { it[0] to it.getOrElse(1) { "" } }
            val answer = report.ans.firstOrNull { it.feature == feature && it.id == id && it.nonce == askNonce[key] }
            val unmet = report.req.any { (it.feature ?: "*") == feature && it.id == id }
            when {
                answer != null -> {
                    fixBook.declined(key)
                    FixNotices.answered(context, device, feature, id, allowed = false, answer = answer.answer)
                }
                !unmet -> {
                    fixBook.remove(key)
                    askNonce.remove(key)
                    FixNotices.answered(context, device, feature, id, allowed = true, answer = null)
                }
            }
        }
        fixChanged++
    }

    /** The link is up again: each ask never sent, or still waiting, goes once. */
    private fun retryFixAsks() {
        val again = fixBook.toRetry()
        again.forEach { key ->
            pendingFix[key]?.let { (request, fix) ->
                sendFix(key, request)
                FixNotices.asked(context, device, request, fix)
            }
        }
        if (again.isNotEmpty()) redrawNowAndAfterTheWait()
    }

    /** Feature-ready: the whole report, through delta resync (skipped when the peer's `have` holds this very rev). */
    @Synchronized
    override fun onFeatureReady() {
        retryFixAsks()
        val report = LocalPermissions.report(context, device, liveAnswers())
        lastRev = report.rev
        device.sendSnapshot(SyncDigest.PERMISSIONS, report.rev, listOf(report.toPacket()))
    }

    /**
     * Something this device allows changed: the report goes if its content differs from the last one sent. Never through the delta
     * check: a `have` belongs to the start of the link, and the peer may hold a rev this device has since left and come back to.
     */
    @Synchronized // two at once could send the older state last
    fun sendReport() {
        if (!device.hasActiveWebRtcFeatureTransport) return
        val report = LocalPermissions.report(context, device, liveAnswers())
        FixNotices.reconcile(context, device, LocalHealth.req(LocalPermissions.facts(context, device)))
        if (report.rev == lastRev) return
        lastRev = report.rev
        device.sendPacket(report.toPacket(), object : Device.SendPacketStatusCallback() {
            override fun onSuccess() = Unit
            // Not heard: the next look sends it again. (No lock: called from the sender's thread.)
            override fun onFailure(e: Throwable) {
                if (lastRev == report.rev) lastRev = null
            }
        })
    }

    /** A peer's `desklink.fix.request`: a prompt for the person (never a change), or `unsupported` in the next report. */
    private fun onFixRequest(np: NetworkPacket): Boolean {
        val request = FixRequest.parse(np)
        if (request == null) {
            Log.w(TAG, "${device.deviceId}: dropped a malformed fix request")
            return false
        }
        val facts = LocalPermissions.facts(context, device)
        val handled = FixPrompts.onRequest(
            context, device, request, LocalHealth.req(facts).map { it.id }.toSet(),
            switchOn = { Asks.isOn(context, device, it) },
        )
        when (handled) {
            // Never silent: the asker is told it cannot be shown here, or hears the requirement is already met.
            FixPrompts.Handled.UNSUPPORTED -> answer(FixAnswer(request.feature, request.id, FixAnswer.Answer.UNSUPPORTED, request.nonce))
            // Too many asks: told, never dropped silently.
            FixPrompts.Handled.CAPPED -> answer(FixAnswer(request.feature, request.id, FixAnswer.Answer.LIMITED, request.nonce))
            FixPrompts.Handled.ALREADY_FINE -> sendReport()
            else -> Unit
        }
        return true
    }

    override fun onPacketReceived(np: NetworkPacket): Boolean {
        if (np.type == DeskLinkProtocol.PACKET_TYPE_FIX_REQUEST) return onFixRequest(np)
        if (np.type != DeskLinkProtocol.PACKET_TYPE_PERMISSIONS) return false
        val report = PermissionReport.parse(np) ?: return false
        PeerPermissions.put(device.deviceId, report)
        settleFixAsks(report)
        return true
    }

    override fun onDestroy() {
        FixPrompts.forgetAll(context, device.deviceId)
        FixNotices.forgetAll(context, device.deviceId)
    }

    override val supportedPacketTypes: Array<String> = arrayOf(DeskLinkProtocol.PACKET_TYPE_PERMISSIONS, DeskLinkProtocol.PACKET_TYPE_FIX_REQUEST)

    override val outgoingPacketTypes: Array<String> = arrayOf(DeskLinkProtocol.PACKET_TYPE_PERMISSIONS, DeskLinkProtocol.PACKET_TYPE_FIX_REQUEST)

    companion object {
        private const val TAG = "DeskLink/Permissions"
        private const val ANSWER_KEEP_MS = 600_000L
    }
}

/** The places that know something this device allows changed call these; each is cheap and sends only when the report differs. */
object PermissionsReporter {
    fun changed(device: Device) {
        ThreadHelper.execute { runCatching { device.getPlugin(PermissionsPlugin::class.java)?.sendReport() } }
    }

    fun changed(context: android.content.Context, deviceId: String) {
        runCatching { DeskLinkApplication.getInstance().getDevice(deviceId) }.getOrNull()?.let(::changed)
    }

    /** Every paired peer: the app came to the front, accessibility or a permission changed, the screen locked or unlocked. */
    fun reportAll() {
        val devices = runCatching { DeskLinkApplication.getInstance().devices.values.filter { it.isPaired } }.getOrDefault(emptyList())
        devices.forEach(::changed)
    }
}
