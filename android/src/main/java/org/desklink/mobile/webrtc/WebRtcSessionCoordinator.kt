/*
 * SPDX-License-Identifier: GPL-3.0-or-later
 */
package org.desklink.mobile.webrtc

import android.content.Context
import android.content.Intent
import android.preference.PreferenceManager
import android.os.SystemClock
import android.util.Log
import android.view.WindowManager
import org.desklink.mobile.Device
import org.desklink.mobile.NetworkPacket
import org.desklink.mobile.R
import org.desklink.mobile.backends.relay.RelayLinkProvider
import org.desklink.mobile.backends.relay.RelaySettings
import org.desklink.mobile.helpers.DeviceHelper
import org.desklink.mobile.helpers.security.RsaHelper
import org.desklink.mobile.plugins.screen.ScreenControlPlugin
import org.desklink.mobile.plugins.screen.PhoneScreenCaptureService
import org.desklink.mobile.plugins.screen.SessionLiveNotification
import org.desklink.mobile.plugins.mousereceiver.MouseReceiverService
import org.desklink.mobile.protocol.desklinkv9.DeskLinkProtocol
import org.desklink.mobile.session.DeviceManager
import org.desklink.mobile.session.SessionBinding
import org.desklink.mobile.transport.TransportCallback
import org.desklink.mobile.transport.TransportError
import org.desklink.mobile.transport.TransportErrorCode
import org.desklink.mobile.webrtc.terminal.TerminalClient
import org.desklink.mobile.webrtc.terminal.TerminalProtocol
import org.json.JSONObject
import org.webrtc.IceCandidate
import org.webrtc.SessionDescription
import java.security.MessageDigest
import java.net.URI
import java.util.Base64
import java.util.LinkedHashSet
import java.util.UUID
import java.util.concurrent.CompletableFuture
import java.util.concurrent.Executors
import java.util.concurrent.RejectedExecutionException
import java.util.concurrent.ScheduledFuture
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicBoolean
import java.util.concurrent.atomic.AtomicReference
import org.webrtc.PeerConnection

/**
 * Paired-session WebRTC signaling coordinator. The existing LAN TLS link is
 * retained only for discovery, pairing, identity, and signed signaling.
 */
class WebRtcSessionCoordinator(
    private val context: Context,
    private val device: Device,
    private val sessions: DeviceManager,
    /**
     * The desktop's session password ([SessionPassword]) for this device, once the person gave it.
     * Memory only, shared by the screen and [terminal]. Owned by the application so it outlives
     * this coordinator: a reconnect offers it again instead of asking. Cleared when the desktop
     * refuses it, and on unpair.
     */
    val sessionPassword: AtomicReference<String?> = AtomicReference(),
    /**
     * Set when this peer goes away while the person is viewing the desktop, so the next peer
     * asks for the view again once it is feature-ready (docs/RELAY.md §6). Application-owned,
     * like [sessionPassword]; cleared by an explicit stop.
     */
    private val resumeScreen: AtomicBoolean = AtomicBoolean(),
    /**
     * Terminal sessions on `desklink-terminal-v1`, owned by the application per device: a
     * replaced coordinator hands the same client to the next, so open terminals and their
     * wanted attachments survive a reconnect. Not a packet type: routed by
     * [handleTerminalEnvelope] before the packet bridge.
     */
    val terminal: TerminalClient,
    private val onStateChanged: (String, String?) -> Unit,
) : Device.ControlPacketHandler {
    private val lock = Any()
    private val seenRequestIds = LinkedHashSet<String>()
    private val seenEnvelopeIds = LinkedHashSet<String>()
    private var activeAttemptId: String? = null
    /** The desktop's last offered attempt, named in a restart request so it is not taken for stale. */
    private var lastPeerAttemptId: String? = null
    /** When a responder phone may ask a silent desktop to offer (see [DeskAskGate]); guarded by [lock]. */
    private val deskAsk = DeskAskGate(SystemClock.elapsedRealtime())
    private var activeBinding: SessionBinding? = null
    /** Written under [lock]; volatile so [wireForCallback] can read it without the lock. */
    @Volatile
    private var activeWireBinding: WebRtcWireBinding? = null
    private var transport: WebRtcTransport? = null
    private var handover = HandoverRuntime()
    private var closed = false
    private var recoveryInProgress = false
    private var offerWatchdog: ScheduledFuture<*>? = null
    private var answerWatchdog: ScheduledFuture<*>? = null
    private var featureReadyWatchdog: ScheduledFuture<*>? = null
    private var disconnectedGrace: ScheduledFuture<*>? = null
    private var disconnectedGraceAttemptId: String? = null
    private var remoteHeartbeat: ScheduledFuture<*>? = null
    // Data-channel liveness (mirrors the desktop's PEER_PROBE_AFTER /
    // PEER_DEAD_AFTER). Only armed while feature-ready; see startLivenessLocked.
    private val peerLiveness = PeerLiveness(PEER_PROBE_AFTER_MS, PEER_DEAD_AFTER_MS)
    // When the current initiator attempt began; a heartbeat may only replace
    // an attempt that has visibly stalled (see onBootstrapReconnected).
    private var attemptStartedAt = 0L
    private var liveness: ScheduledFuture<*>? = null
    /** Increments whenever a control lease is replaced, paused, or released.
     * A queued timer from an older lease must never cancel or extend a newer
     * one. */
    private var remoteHeartbeatEpoch = 0L
    private val recovery = WebRtcRecoveryPolicy { SystemClock.elapsedRealtime() } // counts the doze too (AV7)
    private val recoveryExecutor = org.desklink.mobile.helpers.Guarded.Scheduled("DeskLink-WebRTC-Recovery-${device.deviceId}")
    private val pendingInitiation = ExpeditableTask(recoveryExecutor)

    init {
        // Heartbeat and liveness tasks that keep failing: the peer is rebuilt (also what "Tap to restart" runs for this device).
        recoveryExecutor.owner = ::restartAfterFailures
    }

    /** The liveness or heartbeat task failed repeatedly: rebuild the peer, since a dead peer would otherwise never be noticed. */
    internal fun restartAfterFailures() {
        val (binding, attempt) = synchronized(lock) { activeBinding to activeAttemptId }
        if (binding != null && attempt != null) {
            scheduleRecovery(binding, attempt, "periodic task failing repeatedly", notifyPeer = false)
        }
    }
    private val transportCleanup = DeferredTaskExecutor(
        "DeskLink-WebRTC-Cleanup-${device.deviceId}",
    ) { error -> Log.w(TAG, "Failed to dispose the previous WebRTC transport", error) }
    /** libwebrtc callbacks run here, never on its shared signaling thread. */
    private val peerEvents = DeferredTaskExecutor(
        "DeskLink-WebRTC-Events-${device.deviceId}",
    ) { error -> Log.w(TAG, "WebRTC peer callback failed", error) }
    /** The input channels' envelopes (Glide's pointer, the desk's clicks and keys): never queued behind [peerEvents]. */
    private val peerInput = DeferredTaskExecutor(
        "DeskLink-WebRTC-Input-${device.deviceId}",
    ) { error -> Log.w(TAG, "WebRTC input callback failed", error) }
    private val remoteActionExecutor = DeferredTaskExecutor(
        "DeskLink-WebRTC-RemoteAction-${device.deviceId}",
    ) { error ->
        Log.w(TAG, "Remote session action failed", error)
        publish("RemoteSessionFailed", error.message)
    }
    private val fileRunner = ThreadFileRunner()
    private val fileTransfers = WebRtcFileTransferManager(context, device, CoordinatorFileLink(), fileRunner)

    /** Link up/down events for [terminal], queued here so they are never delivered under [lock]. */
    private val terminalLink = DeferredTaskExecutor(
        "DeskLink-WebRTC-TerminalLink-${device.deviceId}",
    ) { error -> Log.w(TAG, "Terminal link event failed", error) }
    /** Sole authority for WebRTC remote-view and remote-input lease state. */
    private val remoteSession = WebRtcRemoteSessionController(neutralPeer = { neutralPeer }) {
        DeviceHelper.getDeviceId(context)
    }

    /** The peer is a phone or tablet: the screen exchange speaks `screenOf` and sound `you`/`me` (docs/ANY-TO-ANY.md section 4). */
    private val neutralPeer: Boolean get() = ScreenExchange.neutralPeer(device.deviceType)

    /** Tells the screen UI what the viewer state is now (the plugin ignores a repeat). Never under [lock]'s callbacks. */
    private fun pushViewerState() {
        val s = remoteSession.snapshot()
        device.getPlugin(ScreenControlPlugin::class.java)?.onViewerState(s.viewer, s.viewerReason)
        // Sound the person turned on by itself (the Sound sheet) goes on without the picture.
        if (ScreenExchange.isEnded(s.viewer) && !org.desklink.mobile.plugins.audio.PhoneAudio.playDeskSound(context, device.deviceId)) endHearingLocked(notifyPeer = true)
    }

    init {
        device.setWebRtcPayloadHandler { packet, callback ->
            val wire = synchronized(lock) {
                val current = transport
                require(current != null && current.isReadyForPackets()) {
                    "DeskLink WebRTC file transport is not ready"
                }
                requireNotNull(activeWireBinding) { "No active DeskLink WebRTC wire binding" }
            }
            fileTransfers.sendPayload(wire, packet, callback)
        }
        device.setWebRtcRemoteInputPreparer { packet ->
            synchronized(lock) {
                val wire = requireNotNull(activeWireBinding) {
                    "DeskLink remote-control session is not ready"
                }
                remoteSession.prepareOutboundInput(packet, wire.generation)
            }
        }
    }

    private data class HandoverRuntime(
        var offerSdp: String? = null,
        var answerSdp: String? = null,
        var localNonce: String? = null,
        var remoteNonce: String? = null,
        var authenticationTimestamp: Long? = null,
        var peerAuthenticated: Boolean = false,
        var localCapabilitiesSent: Boolean = false,
        var remoteCapabilitiesReceived: Boolean = false,
        var localFeatureReadySent: Boolean = false,
        var remoteFeatureReadyReceived: Boolean = false,
    )

    fun beginIfSupported() {
        val binding = sessions.currentBinding(device.deviceId) ?: return
        if (!device.isPaired || !isEnabled() || !remoteAcceptsSignal()) return
        val localDeviceId = DeviceHelper.getDeviceId(context)
        if (localDeviceId >= device.deviceId) {
            publish("WaitingForOffer", "The paired desktop is the deterministic WebRTC initiator")
            return
        }
        val negotiating = synchronized(lock) {
            closed || (activeAttemptId != null && activeBinding?.let(sessions::isCurrent) == true)
        }
        if (negotiating) return
        withIceServers { iceServers ->
            synchronized(lock) {
                if (closed || !sessions.isCurrent(binding)) return@synchronized
                if (activeAttemptId != null && activeBinding?.let(sessions::isCurrent) == true) return@synchronized
                // A replacement LAN bootstrap connection invalidates the old
                // binding. Dispose the old peer before starting a new signed
                // attempt, otherwise its callbacks can keep a stale session alive.
                if (activeAttemptId != null) closeLocked()
                startInitiatorLocked(binding, iceServers)
            }
        }
    }

    /**
     * Runs [start] with this path's ICE servers. The relay's TURN grant can take
     * up to 2 s to arrive, so it is fetched before [lock] is taken and never on
     * the main thread (main-thread callbacks take [lock]).
     */
    private fun withIceServers(start: (List<PeerConnection.IceServer>) -> Unit) {
        if (android.os.Looper.myLooper() == android.os.Looper.getMainLooper()) {
            runCatching { recoveryExecutor.execute { start(iceServersForPath()) } }
                .onFailure { Log.d(TAG, "WebRTC coordinator is closed", it) }
        } else {
            start(iceServersForPath())
        }
    }

    /**
     * A newly authenticated bootstrap socket after the previous one was lost
     * is strong evidence that the peer process or network path was replaced.
     * The deterministic initiator must not keep an apparently-connected old
     * PeerConnection until ICE eventually times out: doing so leaves the UI
     * showing Connected while every feature targets a dead peer.
     *
     * LAN carries only the new signed SDP/ICE exchange. Paired feature data
     * remains blocked until the replacement peer reaches mutual
     * `feature-ready`.
     */
    fun onBootstrapReconnected(newLink: Boolean = false) {
        val binding = sessions.currentBinding(device.deviceId) ?: return
        val localDeviceId = DeviceHelper.getDeviceId(context)
        // The usual case: a LAN heartbeat while the peer is fine. Publishing it fired a device-list
        // change (notification, lease, UI) on every heartbeat and every thaw of a frozen process.
        if (hasActiveFeatureTransport()) {
            synchronized(lock) { deskAsk.reset(SystemClock.elapsedRealtime()) }
            return
        }
        // A fresh link: the desk is about to offer on its own schedule; the silence counts from now.
        if (newLink) synchronized(lock) { deskAsk.reset(SystemClock.elapsedRealtime()) }
        if (!device.isPaired) return
        // A heartbeat arrives every ~10 s. Restarting on each one tore down a
        // negotiation still in progress and reset the backoff, so on any
        // network where ICE needs more than ~10 s it never finished. Only an
        // attempt that has visibly stalled, or a pending recovery that will
        // start its own attempt, is left alone here.
        val inFlight = synchronized(lock) {
            negotiationInFlight(recoveryInProgress, activeAttemptId != null, SystemClock.elapsedRealtime() - attemptStartedAt)
        }
        if (inFlight) return
        if (!shouldRestartAfterBootstrapReconnect(
                localDeviceId,
                device.deviceId,
                false,
            )
        ) {
            beginIfSupported()
            askDeskToOfferIfSilent()
            return
        }
        // A stalled attempt is a failure like any other: replaced through the ladder, so a network
        // where ICE never completes climbs to "unavailable" instead of rebuilding every ~20 s for ever.
        // A new link still starts over at once (below).
        val stalled = synchronized(lock) {
            val attempt = activeAttemptId
            val current = activeBinding?.takeIf(sessions::isCurrent)
            if (!newLink && attempt != null && current != null) current to attempt else null
        }
        if (stalled != null) {
            scheduleRecovery(stalled.first, stalled.second, "WebRTC attempt stalled", notifyPeer = false)
            return
        }
        withIceServers { iceServers ->
            synchronized(lock) {
                if (closed || !sessions.isCurrent(binding)) return@synchronized
                publish("BootstrapReconnected", "Replacing the stale WebRTC peer")
                closeLocked()
                // Only a genuinely new or adopted socket is "a sign of the desk" that starts the
                // ladder over. The 10 s heartbeat also lands here to replace a stalled attempt, and
                // resetting then restarted every attempt at the first rung: with UDP blocked but TCP
                // fine the phone rebuilt every ~20 s and never reached "unavailable".
                if (shouldResetLadderOnBootstrap(newLink)) resetLadder("new bootstrap link")
                recoveryInProgress = false
                device.setWebRtcRecoveryPending(true)
                startInitiatorLocked(binding, iceServers)
            }
        }
    }

    /**
     * A fresh bootstrap path (a relay link away from home): the deterministic
     * initiator offers on its own, so the answering side asks it to with a
     * signed `restart_request` instead of waiting (docs/RELAY.md §4).
     */
    fun requestPeerRestart() {
        val binding = sessions.currentBinding(device.deviceId) ?: return
        if (!device.isPaired || !remoteAcceptsSignal()) return
        if (shouldInitiateForRestartRequest(DeviceHelper.getDeviceId(context), device.deviceId)) return
        if (hasActiveFeatureTransport()) return
        val attemptId = synchronized(lock) { activeAttemptId ?: lastPeerAttemptId } ?: UUID.randomUUID().toString()
        publish("RestartRequested", "Asking the desktop to offer over the new bootstrap link")
        sendSignal(binding, attemptId, SignalingMessageType.RESTART_REQUEST, JSONObject())
    }

    /**
     * The responder side of a desk whose own retries have run out: a live LAN link, no feature transport,
     * nothing negotiating and nothing heard from the desktop's WebRTC side for [DeskAskGate.SILENCE_MS]
     * -> the same signed `restart_request` as over the relay, at most once per [DeskAskGate.BASE_GAP_MS],
     * doubling to [DeskAskGate.MAX_GAP_MS] while asks do not end in a feature transport. A state ask the
     * desktop may ignore (it answers it as the deterministic initiator); never an unbounded loop. Called
     * from the LAN heartbeat path ([onBootstrapReconnected]) after its in-flight check; not for a relay
     * link alone, whose registration already asks. A relay link in reserve beside the LAN one changes nothing.
     */
    @androidx.annotation.VisibleForTesting
    internal fun askDeskToOfferIfSilent() {
        if (!device.hasLanLink) return
        val now = SystemClock.elapsedRealtime()
        val ask = synchronized(lock) {
            deskAsk.tryAsk(
                responder = !shouldRestartAfterBootstrapReconnect(DeviceHelper.getDeviceId(context), device.deviceId, false),
                hasActiveFeatureTransport = hasActiveFeatureTransport(),
                negotiationInFlight = negotiationInFlight(recoveryInProgress, activeAttemptId != null, now - attemptStartedAt),
                now = now,
            )
        }
        if (ask) requestPeerRestart()
    }

    /**
     * The phone's interface was lost or re-addressed, so this peer's ICE
     * candidates point at an address that no longer exists. Rebuild now — via
     * the backoff ladder, telling the desktop — instead of waiting out the 15 s
     * silence budget. Never `restartIce()`: webrtcbin cannot do an ICE restart.
     */
    /** The peer's process restarted: its end of our peer is gone. */
    fun onPeerRestarted() = synchronized(lock) {
        if (closed) return@synchronized
        closeLocked()
        resetLadder("peer restarted")
        recoveryInProgress = false
        device.setWebRtcRecoveryPending(false)
    }

    fun onLocalNetworkMoved() {
        resetLadder("network changed")
        synchronized(lock) { deskAsk.reset(SystemClock.elapsedRealtime()) }
        val current = synchronized(lock) {
            val binding = activeBinding
            val attemptId = activeAttemptId
            if (closed || binding == null || attemptId == null) null else binding to attemptId
        } ?: return
        scheduleRecovery(current.first, current.second, "Local network changed", notifyPeer = true)
    }

    /**
     * Returns true only for a mutually authenticated, feature-ready peer
     * bound to the current logical device session.  The application lifecycle
     * uses this to distinguish a disposable LAN bootstrap link from the live
     * paired WebRTC connection when Android turns the screen off.
     */
    fun hasActiveFeatureTransport(): Boolean = synchronized(lock) {
        !closed &&
            activeBinding?.let(sessions::isCurrent) == true &&
            transport?.isReadyForPackets() == true
    }

    /**
     * A bootstrap socket may close while a peer is healthy, or while a bounded
     * recovery is actively asking discovery for a replacement signaling path.
     * In either case the application must retain the logical paired session;
     * otherwise a screen-off event races recovery by deleting its binding.
     */
    fun shouldRetainSessionAfterBootstrapLoss(): Boolean = synchronized(lock) {
        !closed && (
            recoveryInProgress ||
                (
                    activeBinding?.let(sessions::isCurrent) == true &&
                        transport?.isReadyForPackets() == true
                    )
            )
    }

    fun startPhoneScreenCapture(permissionData: android.content.Intent) {
        synchronized(lock) {
            val active = requireNotNull(transport) { "No active DeskLink WebRTC peer" }
            val binding = requireNotNull(activeBinding) { "No active DeskLink WebRTC binding" }
            val attemptId = requireNotNull(activeAttemptId) { "No active DeskLink WebRTC attempt" }
            val wire = requireNotNull(activeWireBinding) { "No active DeskLink WebRTC wire binding" }
            require(active.isReadyForPackets()) {
                "DeskLink WebRTC screen transport is not ready"
            }
            val geometry = screenGeometry()
            val display = android.util.DisplayMetrics().also { it.widthPixels = geometry.first; it.heightPixels = geometry.second }
            // Capture at the phone's real shape, not the 1280x720 landscape
            // default. A portrait phone captured into a 16:9 landscape surface
            // arrives squashed and letterboxed, and the desktop was
            // simultaneously being told the screen was 1080x2400 in
            // `screen-ready` below — so the geometry it mapped taps against did
            // not describe the pixels it was shown.
            //
            // The reported geometry stays the *logical* screen size on purpose:
            // the desktop scales between the decoded video's real dimensions
            // and this, so 16-pixel alignment shaving a few columns off the
            // capture does not have to be modelled on both sides.
            active.startScreenCapture(
                permissionData,
                width = display.widthPixels,
                height = display.heightPixels,
                // 30 made every scroll judder on a 60/120 Hz panel; off the LAN the sender caps it at 30.
                fps = phoneScreenFps(
                    context.getSystemService(android.hardware.display.DisplayManager::class.java)
                        ?.getDisplay(android.view.Display.DEFAULT_DISPLAY)?.refreshRate ?: 60f,
                ),
            )
            answerHeldSystemAudioLocked()
            announcePhoneScreenLocked(binding, attemptId, wire, geometry)
        }
    }

    /**
     * The capture runs: the session asked for it is ready, with the screen's size and rotation, and the control wanted with
     * the view is answered. Also for a new ask while the capture already runs (the desk's Try again): without it the desk
     * got `view-granted` and then nothing for the new id.
     */
    private fun announcePhoneScreenLocked(
        binding: SessionBinding,
        attemptId: String,
        wire: WebRtcWireBinding,
        geometry: Triple<Int, Int, Int> = sharedGeometry ?: screenGeometry(),
    ) {
        val remoteSessionId = remoteSession.markScreenReady(WebRtcScreenDirection.PHONE_TO_DESKTOP)
        sharedGeometry = geometry
        watchDisplayWhileShared()
        sendRemoteSessionControlLocked(
            binding,
            attemptId,
            remoteSession.makeMessage(
                WebRtcRemoteSessionControlKind.SCREEN_READY,
                attemptId,
                wire,
                remoteSessionId = remoteSessionId,
                screenWidth = geometry.first,
                screenHeight = geometry.second,
                screenRotation = geometry.third,
            ),
        )
        runCatching { pushControlAnswerLocked(binding, attemptId, wire, remoteSessionId) }
            .onFailure { Log.w(TAG, "Could not answer the control wanted with the view (${it.javaClass.simpleName})") }
        publish("ScreenCaptureReady", "VP8")
    }

    private fun phoneIsLocked(): Boolean = runCatching {
        context.getSystemService(android.app.KeyguardManager::class.java)?.isKeyguardLocked == true ||
            context.getSystemService(android.os.PowerManager::class.java)?.isInteractive == false
    }.getOrDefault(false)

    /** The holder's person is told why the share ended (it was their screen that locked). */
    private fun postShareStoppedLockedNotice() =
        SessionLiveNotification.shareEnded(context, device.deviceId, context.getString(R.string.screen_share_stopped_locked, device.name))

    fun stopPhoneScreenCapture() {
        synchronized(lock) {
            unwatchDisplay()
            audioEndsWithShareLocked()
            transport?.stopScreenCapture()
            ParkedScreen.drop(device.deviceId)
        }
        // The plugin and the foreground service end with it: a stop that reached only the transport (End, the phone's own
        // Desk screen) left both believing the share ran, so the desk's next ask was answered with no prompt.
        device.getPlugin(ScreenControlPlugin::class.java)?.onPhoneCaptureEnded()
        if (PhoneScreenCaptureService.sharingDeviceId == device.deviceId) {
            context.stopService(Intent(context, PhoneScreenCaptureService::class.java))
        }
    }

    /** The real size and rotation of the display (what the capture covers), in the order width, height, degrees. */
    private fun screenGeometry(): Triple<Int, Int, Int> {
        val metrics = android.util.DisplayMetrics()
        @Suppress("DEPRECATION")
        val display = context.getSystemService(android.hardware.display.DisplayManager::class.java)?.getDisplay(android.view.Display.DEFAULT_DISPLAY)
        @Suppress("DEPRECATION")
        display?.getRealMetrics(metrics)
        if (metrics.widthPixels <= 0) {
            metrics.setTo(context.resources.displayMetrics)
        }
        val degrees = when (display?.rotation) {
            android.view.Surface.ROTATION_90 -> 90
            android.view.Surface.ROTATION_180 -> 180
            android.view.Surface.ROTATION_270 -> 270
            else -> 0
        }
        return Triple(metrics.widthPixels, metrics.heightPixels, degrees)
    }

    private var sharedGeometry: Triple<Int, Int, Int>? = null
    private var displayListener: android.hardware.display.DisplayManager.DisplayListener? = null

    /** While the phone's screen is shared, a rotation or a fold changes what is captured and what the computer maps taps against. */
    private fun watchDisplayWhileShared() {
        if (displayListener != null) return
        val listener = object : android.hardware.display.DisplayManager.DisplayListener {
            override fun onDisplayAdded(displayId: Int) = Unit
            override fun onDisplayRemoved(displayId: Int) = Unit
            override fun onDisplayChanged(displayId: Int) {
                if (displayId == android.view.Display.DEFAULT_DISPLAY) onPhoneScreenGeometryChanged()
            }
        }
        displayListener = listener
        context.getSystemService(android.hardware.display.DisplayManager::class.java)
            ?.registerDisplayListener(listener, android.os.Handler(android.os.Looper.getMainLooper()))
    }

    private fun unwatchDisplay() {
        displayListener?.let { listener ->
            runCatching { context.getSystemService(android.hardware.display.DisplayManager::class.java)?.unregisterDisplayListener(listener) }
        }
        displayListener = null
        sharedGeometry = null
    }

    /** The shared screen changed shape: the capture resizes and the computer is told the new size and rotation (`screen-ready` again). */
    internal fun onPhoneScreenGeometryChanged() {
        synchronized(lock) {
            val last = sharedGeometry ?: return
            val geometry = screenGeometry()
            if (geometry == last) return
            val active = transport ?: return
            val binding = activeBinding ?: return
            val attemptId = activeAttemptId ?: return
            val wire = activeWireBinding ?: return
            val snapshot = remoteSession.snapshot()
            val remoteSessionId = snapshot.remoteSessionId ?: return
            if (snapshot.direction != WebRtcScreenDirection.PHONE_TO_DESKTOP || !active.isReadyForPackets()) return
            sharedGeometry = geometry
            active.resizeScreenCapture(geometry.first, geometry.second)
            runCatching {
                sendRemoteSessionControlLocked(
                    binding,
                    attemptId,
                    remoteSession.makeMessage(
                        WebRtcRemoteSessionControlKind.SCREEN_READY,
                        attemptId,
                        wire,
                        remoteSessionId = remoteSessionId,
                        screenWidth = geometry.first,
                        screenHeight = geometry.second,
                        screenRotation = geometry.third,
                    ),
                )
            }.onFailure { Log.w(TAG, "Could not tell the computer the screen changed shape (${it.javaClass.simpleName})") }
        }
    }

    /** Report a denied or failed MediaProjection request without treating the
     * authenticated data-channel peer as a failed connection. */
    fun onPhoneScreenCaptureFailure(reason: String) {
        device.getPlugin(ScreenControlPlugin::class.java)?.onPhoneCaptureStopped(reason)
        synchronized(lock) {
            val binding = activeBinding ?: return
            val attemptId = activeAttemptId ?: return
            val wire = activeWireBinding ?: return
            val active = transport ?: return
            val remoteSessionId = remoteSession.snapshot().remoteSessionId ?: return
            if (!active.isReadyForPackets()) return
            releaseHeldInput(); remoteSession.stop()
            cancelRemoteHeartbeatLocked()
            sendRemoteSessionControlLocked(
                binding,
                attemptId,
                remoteSession.makeMessage(
                    WebRtcRemoteSessionControlKind.SCREEN_ERROR,
                    attemptId,
                    wire,
                    remoteSessionId = remoteSessionId,
                    reason = reason,
                ),
            )
        }
        publish("ScreenFailed", reason)
    }

    /** Whether the desk still waits for this phone's screen (it may have stopped while Android's sheet was up). */
    fun awaitsPhoneScreen(): Boolean = remoteSession.snapshot().awaitsPhoneScreen

    /**
     * Allow on the desk's ask (F25): Android's own "Share your screen" sheet comes next and can take a while. Another
     * `view-granted` for the same session tells the desk the person is answering, so it waits again.
     */
    fun keepPhoneScreenAskAlive() {
        synchronized(lock) {
            val snapshot = remoteSession.snapshot()
            val remoteSessionId = snapshot.remoteSessionId ?: return
            if (!snapshot.awaitsPhoneScreen || transport?.isCapturingScreen() == true) return
            val binding = activeBinding ?: return
            val attemptId = activeAttemptId ?: return
            val wire = activeWireBinding ?: return
            if (transport?.isReadyForPackets() != true) return
            sendRemoteSessionControlLocked(
                binding,
                attemptId,
                remoteSession.makeMessage(
                    WebRtcRemoteSessionControlKind.VIEW_GRANTED,
                    attemptId,
                    wire,
                    remoteSessionId = remoteSessionId,
                ),
            )
        }
    }

    /**
     * Share screen from the phone: offers this phone's screen to the desk (`offer-view`). The desk
     * answers with a `request-view` for the same id, which runs the usual consent and capture.
     */
    fun offerPhoneScreen() {
        remoteActionExecutor.execute {
            try {
                synchronized(lock) {
                    val binding = requireNotNull(activeBinding) { "DeskLink WebRTC session is not active" }
                    val attemptId = requireNotNull(activeAttemptId) { "DeskLink WebRTC session is not active" }
                    val wire = requireNotNull(activeWireBinding) { "DeskLink WebRTC session is not active" }
                    require(currentTransport(binding, attemptId).isReadyForPackets()) {
                        "DeskLink WebRTC feature transport is not ready"
                    }
                    remoteSession.snapshot().remoteSessionId?.let { previous -> sendReleaseLocked(previous) }
                    val remoteSessionId = remoteSession.beginOffer()
                    sendRemoteSessionControlLocked(
                        binding,
                        attemptId,
                        remoteSession.makeMessage(
                            WebRtcRemoteSessionControlKind.OFFER_VIEW,
                            attemptId,
                            wire,
                            remoteSessionId = remoteSessionId,
                        ),
                    )
                    publish("OfferingPhoneScreen", remoteSessionId)
                    scheduleRemoteRequestTimeout(control = false, remoteSessionId)
                }
            } catch (error: Exception) {
                surfaceRemoteFailure(control = false, error)
            }
        }
    }

    /** The screen went off: a freeze may begin, and its silence is never judged afterwards. */
    fun onScreenOff() = synchronized(lock) { peerLiveness.restart(SystemClock.elapsedRealtime()) }

    /** "Try again" on the unavailable card: the ladder starts over and the desk is asked to offer (a responder), over the LAN link even when UDP is the broken part (CONNECTION-5). */
    fun retryNow() {
        resetLadder("user retry")
        requestPeerRestart()
    }

    /** An event that means "start over": the next failure takes the first rung, and "unavailable" clears. */
    private fun resetLadder(why: String) {
        recovery.reset()
        // A rung already waiting (up to 16 s) is pointless now: bring it forward.
        pendingInitiation.expedite(RESET_EXPEDITE_MS)
        val wasUnavailable = device.webRtcUnavailable
        device.setWebRtcUnavailable(false)
        // The card says so now, not at the next publish (CONNECTION-9).
        if (wasUnavailable) publish("LadderReset", why)
        Log.d(TAG, "Recovery ladder reset: $why")
    }

    /**
     * The screen came on (contract B2): probe the data channel now, and rebuild if nothing at all
     * arrives within [SCREEN_ON_PROBE_MS]. A thawed phone otherwise waited out the 15 s silence
     * budget on a peer the desk had already given up on.
     */
    fun onScreenOn() {
        resetLadder("screen on")
        synchronized(lock) { peerLiveness.restart(SystemClock.elapsedRealtime()) }
        val (binding, attemptId, active) = synchronized(lock) {
            val b = activeBinding ?: return
            val a = activeAttemptId ?: return
            val t = transport?.takeIf { it.isReadyForPackets() } ?: return
            Triple(b, a, t)
        }
        val sentAt = SystemClock.elapsedRealtime()
        active.sendPacket(
            org.desklink.mobile.heartbeatPacket(reply = false, interactive = true),
            object : TransportCallback {
                override fun onSuccess() = Unit
                override fun onFailure(error: TransportError) = Unit
            },
        )
        runCatching {
            recoveryExecutor.schedule({
                val silent = synchronized(lock) {
                    !closed && activeAttemptId == attemptId && sessions.isCurrent(binding) && !peerLiveness.heardSince(sentAt)
                }
                if (silent) scheduleRecovery(binding, attemptId, "No answer ${SCREEN_ON_PROBE_MS} ms after the screen came on", notifyPeer = false)
            }, SCREEN_ON_PROBE_MS, TimeUnit.MILLISECONDS)
        }
    }

    /** The real panel's long side and refresh rate, and whether the peer is on the LAN (V1). */
    private fun viewRequestForThisDisplay(): Pair<Int, Int> {
        val metrics = context.resources.displayMetrics
        val display = context.getSystemService(android.hardware.display.DisplayManager::class.java)
            ?.getDisplay(android.view.Display.DEFAULT_DISPLAY)
        val longSide = display?.let { d ->
            android.graphics.Point().also { @Suppress("DEPRECATION") d.getRealSize(it) }.let { maxOf(it.x, it.y) }
        } ?: maxOf(metrics.widthPixels, metrics.heightPixels)
        return desktopViewRequest(longSide, display?.refreshRate ?: 60f, device.connectionPath == WebRtcConnectionPath.LAN)
    }

    /** Identifies the live WebRTC connection (its session id), or null without one. */
    fun connectionKey(): Long? = synchronized(lock) { activeWireBinding?.sessionId }

    /**
     * A liveness-channel message, answered where it arrives: on libwebrtc's signalling thread. Never takes [lock] (F42): a
     * [lock] holder blocked in a libwebrtc call that needs this thread would wait for it forever.
     */
    internal fun onLivenessEnvelope(binding: SessionBinding, envelope: WebRtcEnvelope) {
        runCatching {
            require(sessions.isCurrent(binding)) { "Stale DeskLink session" }
            val wire = requireNotNull(wireForCallback()) { "No active DeskLink WebRTC wire binding" }
            envelope.requireBoundTo(wire.peerDeviceId, wire.sessionId, wire.generation)
            // Only a message that passed the wire check is proof of this peer's life.
            peerLiveness.onInbound(SystemClock.elapsedRealtime())
            // Heartbeats are idempotent, so no replay-cache entry; only a heartbeat may use this channel.
            val packet = WebRtcPacketBridge.decode(wire, envelope)
            require(packet.type == DeskLinkProtocol.PACKET_TYPE_HEARTBEAT) { "Only heartbeats use the liveness channel" }
            device.onWebRtcPacketReceived(packet)
        }.onFailure { Log.w(TAG, "Rejected a liveness message: ${it.message}") }
    }

    /**
     * The current wire, read without [lock]. The liveness channel is answered on libwebrtc's signalling thread, and a [lock]
     * holder can be blocked in a libwebrtc call that waits for that thread (`setAudioRecording` when the phone's sound starts):
     * taking the lock there deadlocked the app's main thread (F42).
     */
    private fun wireForCallback(): WebRtcWireBinding? = activeWireBinding

    /** Called only from a user gesture in the remote-control UI. */
    fun requestRemoteView(direction: WebRtcScreenDirection) {
        remoteActionExecutor.execute {
            try {
                synchronized(lock) {
                    val binding = requireNotNull(activeBinding) { "DeskLink WebRTC session is not active" }
                    val attemptId = requireNotNull(activeAttemptId) { "DeskLink WebRTC session is not active" }
                    val wire = requireNotNull(activeWireBinding) { "DeskLink WebRTC session is not active" }
                    require(currentTransport(binding, attemptId).isReadyForPackets()) {
                        "DeskLink WebRTC feature transport is not ready"
                    }
                    // A retry on a live view must end the old one first. The
                    // desktop refuses a second view while one is active and
                    // would answer "denied", leaving its capture running for an
                    // id this side has already forgotten. The channel is
                    // ordered, so the release reaches it before the request.
                    remoteSession.snapshot().remoteSessionId?.let { previous ->
                        sendReleaseLocked(previous)
                    }
                    val remoteSessionId = remoteSession.beginView(direction)
                    val desk = !neutralPeer
                    val ask = if (direction == WebRtcScreenDirection.DESKTOP_TO_PHONE && desk) viewRequestForThisDisplay() else null
                    // F2 (D1): Mirror or Extend, with this view's pixels and density for Extend.
                    val display = if (direction == WebRtcScreenDirection.DESKTOP_TO_PHONE && desk) {
                        org.desklink.mobile.plugins.screen.ScreenDisplay.ask(
                            org.desklink.mobile.plugins.screen.ScreenDisplay.forPeer(
                                device.cannot(org.desklink.mobile.protocol.desklinkv9.Caps.EXTEND_NONE),
                                org.desklink.mobile.plugins.screen.ScreenDisplay.requested(context, device.deviceId),
                            ),
                            org.desklink.mobile.plugins.screen.ScreenDisplay.viewArea,
                            context.resources.displayMetrics.density,
                        )
                    } else {
                        null
                    }
                    // Control comes with the view whenever the holder allows it (docs/ANY-TO-ANY.md section 4, rule 7): said here, once,
                    // so there is no separate "enable control" round of asking. Not for a peer that reports it cannot be controlled.
                    val wantControl = direction == WebRtcScreenDirection.DESKTOP_TO_PHONE && wantsControlWithView()
                    if (wantControl) remoteSession.wantControlWithView()
                    sendRemoteSessionControlLocked(
                        binding,
                        attemptId,
                        remoteSession.makeMessage(
                            WebRtcRemoteSessionControlKind.REQUEST_VIEW,
                            attemptId,
                            wire,
                            remoteSessionId = remoteSessionId,
                            password = sessionPassword.get(),
                            maxDimension = ask?.first,
                            fps = ask?.second,
                            screenWidth = display?.width,
                            screenHeight = display?.height,
                        ).copy(display = display?.display, scale = display?.scale, wantControl = true.takeIf { wantControl }),
                    )
                    publish("RequestingRemoteView", direction.wireName)
                    scheduleRemoteRequestTimeout(control = false, remoteSessionId, if (neutralPeer) ScreenExchange.REQUEST_TIMEOUT_SECONDS else REMOTE_REQUEST_TIMEOUT_SECONDS)
                    pushViewerState()
                }
            } catch (error: Exception) {
                surfaceRemoteFailure(control = false, error)
            }
        }
    }

    /** The holder's own code for a refusal read from its report, so the viewer offers the same button as for its answer. */
    private fun localControlRefusalCode(e: org.desklink.mobile.plugins.permissions.Effective): String? = when (e) {
        is org.desklink.mobile.plugins.permissions.Effective.Enabled -> null
        is org.desklink.mobile.plugins.permissions.Effective.AskPeer -> ScreenExchange.REASON_NOT_ALLOWED
        is org.desklink.mobile.plugins.permissions.Effective.Disabled ->
            if (e.reason == org.desklink.mobile.plugins.permissions.Neutral.ACCESSIBILITY_OFF) ScreenExchange.REASON_ACCESSIBILITY_OFF else e.reason
    }

    /** Whether a view of this peer's screen asks for control with it: unless the peer's own report says it cannot be controlled at all. */
    private fun wantsControlWithView(): Boolean {
        if (!neutralPeer) return true
        val e = org.desklink.mobile.plugins.permissions.PeerFeatures.effective(device.deviceId, org.desklink.mobile.plugins.permissions.Neutral.CONTROL, emptyList())
        return !(e is org.desklink.mobile.plugins.permissions.Effective.Disabled && e.reason == org.desklink.mobile.plugins.permissions.Neutral.NOT_SUPPORTED)
    }

    /**
     * Called from the viewer UI when control has not come with the view (an older holder, a lost answer, the person's Ask again).
     * [explicit]: the person pressed "Ask to turn on"; the request goes to the holder even when its report says control is blocked
     * there, so the holder can tell its person what to turn on (it still decides: accessibility, consent and password are its own).
     */
    fun requestRemoteControl(explicit: Boolean = false) {
        remoteActionExecutor.execute {
            try {
                synchronized(lock) {
                    val binding = requireNotNull(activeBinding) { "DeskLink WebRTC session is not active" }
                    val attemptId = requireNotNull(activeAttemptId) { "DeskLink WebRTC session is not active" }
                    val wire = requireNotNull(activeWireBinding) { "DeskLink WebRTC session is not active" }
                    require(currentTransport(binding, attemptId).isReadyForPackets()) {
                        "DeskLink WebRTC feature transport is not ready"
                    }
                    // The holder was asked for control with the view and answers right after screen-ready: no request of ours meanwhile.
                    if (remoteSession.controlPendingPush()) {
                        publish("RemoteControlQueued", null)
                        return@synchronized
                    }
                    // A phone or tablet host: its `control` grant must be on (the effective view), else say why and do not ask.
                    if (neutralPeer && !explicit) {
                        val plugin = device.getPlugin(ScreenControlPlugin::class.java)
                        val effective = org.desklink.mobile.plugins.permissions.PeerFeatures.effective(device.deviceId, org.desklink.mobile.plugins.permissions.Neutral.CONTROL, emptyList())
                        val refusal = when (val e = effective) {
                            is org.desklink.mobile.plugins.permissions.Effective.Enabled -> null
                            is org.desklink.mobile.plugins.permissions.Effective.AskPeer -> context.getString(R.string.remote_control_peer_off, device.name)
                            is org.desklink.mobile.plugins.permissions.Effective.Disabled ->
                                if (e.reason == org.desklink.mobile.plugins.permissions.Neutral.ACCESSIBILITY_OFF) context.getString(R.string.remote_control_blocked_accessibility_off, device.name)
                                else context.getString(R.string.remote_control_denied)
                        }
                        if (refusal != null) {
                            plugin?.onRemoteControlDenied(refusal, code = localControlRefusalCode(effective))
                            publish("RemoteControlBlocked", refusal)
                            return@synchronized
                        }
                    }
                    // Not yet a live view: remembered, and asked for as soon as the view is live.
                    val remoteSessionId = remoteSession.requestControl() ?: run {
                        // Already holding the lease: the screen only lagged behind, so say so.
                        if (remoteSession.snapshot().hasControlLease) {
                            device.getPlugin(ScreenControlPlugin::class.java)?.onRemoteControlGranted()
                        }
                        publish("RemoteControlQueued", null)
                        return@synchronized
                    }
                    sendRemoteSessionControlLocked(
                        binding,
                        attemptId,
                        remoteSession.makeMessage(
                            WebRtcRemoteSessionControlKind.REQUEST_CONTROL,
                            attemptId,
                            wire,
                            remoteSessionId = remoteSessionId,
                            password = sessionPassword.get(),
                        ),
                    )
                    publish("RequestingRemoteControl", null)
                    scheduleRemoteRequestTimeout(control = true, remoteSessionId)
                }
            } catch (error: Exception) {
                surfaceRemoteFailure(control = true, error)
            }
        }
    }

    /** Sends a release for `remoteSessionId`. Caller holds `lock`. */
    private fun sendReleaseLocked(remoteSessionId: String) {
        val binding = activeBinding ?: return
        val attemptId = activeAttemptId ?: return
        val wire = activeWireBinding ?: return
        sendRemoteSessionControlLocked(
            binding,
            attemptId,
            remoteSession.makeMessage(
                WebRtcRemoteSessionControlKind.RELEASE,
                attemptId,
                wire,
                remoteSessionId = remoteSessionId,
            ),
        )
    }

    /** Nothing may stay at "requesting" forever. The desktop times its own
     * portal request out at two minutes and answers; this is the net under it
     * for a desktop that is silent (an old build, a lost message). */
    private fun scheduleRemoteRequestTimeout(control: Boolean, remoteSessionId: String, seconds: Long = REMOTE_REQUEST_TIMEOUT_SECONDS) {
        recoveryExecutor.schedule({
            synchronized(lock) {
                if (closed) return@synchronized
                val timedOut = if (control) {
                    remoteSession.controlRequestTimedOut(remoteSessionId)
                } else {
                    remoteSession.viewRequestTimedOut(remoteSessionId)
                }
                if (!timedOut) return@synchronized
                // Tell the desktop to drop whatever it started, so a late
                // approval cannot begin a share nobody is waiting for.
                if (!control) runCatching { sendReleaseLocked(remoteSessionId) }
                device.getPlugin(ScreenControlPlugin::class.java)?.onRemoteRequestTimedOut(control)
                publish("RemoteRequestTimedOut", if (control) "control" else "view")
                pushViewerState()
            }
        }, seconds, TimeUnit.SECONDS)
    }

    /** `view-granted` from a phone or tablet holder: its person may still be answering Android's prompt, so `screen-ready` has 60 s (each repeat restarts that). */
    private fun scheduleGrantedTimeout(remoteSessionId: String) {
        val epoch = ++grantedEpoch // caller holds lock
        recoveryExecutor.schedule({
            synchronized(lock) {
                if (closed || epoch != grantedEpoch) return@synchronized
                if (!remoteSession.grantedTimedOut(remoteSessionId)) return@synchronized
                runCatching { sendReleaseLocked(remoteSessionId) }
                device.getPlugin(ScreenControlPlugin::class.java)?.onRemoteRequestTimedOut(false)
                publish("RemoteRequestTimedOut", "view")
                pushViewerState()
            }
        }, ScreenExchange.GRANTED_TIMEOUT_SECONDS, TimeUnit.SECONDS)
    }

    private var grantedEpoch = 0L

    /** A view this phone ended while the link was not ready: released at the next feature-ready (caller holds lock). */
    private var owedRelease: String? = null

    /** Puts a failed remote action in front of the user instead of only in the log. */
    private fun surfaceRemoteFailure(control: Boolean, error: Throwable) {
        Log.w(TAG, "Remote ${if (control) "control" else "view"} request failed", error)
        publish("RemoteSessionFailed", error.message)
        // Null while the device is out of reach: the viewer may be open all the same.
        val plugin = device.getPlugin(ScreenControlPlugin::class.java)
        if (control) {
            // The phone could not even ask: not the computer's refusal, so nothing sticks.
            plugin?.onRemoteControlUnavailable()
        } else {
            // These are `require` failures ("session is not active", "transport
            // is not ready"); the user needs to know to wait and retry.
            val notReady = error is IllegalArgumentException || error is IllegalStateException
            // The viewer stays open and asks again by itself when the link is back (a stop clears this);
            // not for an error on a link that is up.
            val linkReady = synchronized(lock) { activeBinding != null && transport?.isReadyForPackets() == true }
            if (resumesAfterViewFailure(notReady, linkReady)) resumeScreen.set(true)
            val why = if (notReady) context.getString(R.string.remote_screen_not_ready) else error.message
            plugin?.onRemoteViewFailed(why) ?: ScreenControlPlugin.unreachable(why.orEmpty())
        }
    }

    fun remoteSessionSnapshot(): WebRtcRemoteSessionController.Snapshot = remoteSession.snapshot()

    /** Full control's sealed link; the remote session holds it, so it ends with the view and with the connection. */
    fun controlLink(): ControlLink? = remoteSession.controlLink()

    fun setControlLink(link: ControlLink?): Boolean = remoteSession.setControlLink(link)

    private val typingReports = TypingReports()

    /**
     * Tells the desk's Phone Screen window whether its keys reached a text field here (`input-focus`, the report the
     * desk sends the other way): [refusal] is one of AccessibilityTyping.REFUSALS, null when typed. Paced by
     * [TypingReports]; only while this phone's screen is shown there.
     */
    fun reportTyping(refusal: String?) {
        val share = remoteSession.snapshot().remoteSessionId
        if (!typingReports.shouldSend(refusal, android.os.SystemClock.elapsedRealtime(), share)) return
        remoteActionExecutor.execute {
            synchronized(lock) {
                val binding = activeBinding ?: return@synchronized
                val attemptId = activeAttemptId ?: return@synchronized
                val wire = activeWireBinding ?: return@synchronized
                val snapshot = remoteSession.snapshot()
                val remoteSessionId = snapshot.remoteSessionId ?: return@synchronized
                if (snapshot.direction != WebRtcScreenDirection.PHONE_TO_DESKTOP) return@synchronized
                if (transport?.isReadyForPackets() != true) return@synchronized
                sendRemoteSessionControlLocked(
                    binding,
                    attemptId,
                    remoteSession.makeMessage(
                        WebRtcRemoteSessionControlKind.INPUT_FOCUS,
                        attemptId,
                        wire,
                        remoteSessionId = remoteSessionId,
                        reason = refusal,
                        editable = refusal == null,
                    ),
                )
            }
        }
    }

    /** Asks the desktop to show its next shared screen (a laptop and a
     * monitor, say). */
    fun switchRemoteScreen() {
        remoteActionExecutor.execute {
            synchronized(lock) {
                val binding = activeBinding ?: return@synchronized
                val attemptId = activeAttemptId ?: return@synchronized
                val wire = activeWireBinding ?: return@synchronized
                val remoteSessionId = remoteSession.snapshot().remoteSessionId ?: return@synchronized
                if (transport?.isReadyForPackets() != true) return@synchronized
                sendRemoteSessionControlLocked(
                    binding,
                    attemptId,
                    remoteSession.makeMessage(
                        WebRtcRemoteSessionControlKind.SWITCH_SCREEN,
                        attemptId,
                        wire,
                        remoteSessionId = remoteSessionId,
                    ),
                )
            }
        }
    }

    fun stopRemoteSession() {
        resumeScreen.set(false)
        // The desk answers a Release with nothing, so the view ends here, at once and on the caller's thread (a
        // view opened right after must not be ended by this). Left live, Home and the live notification kept
        // "You're viewing the desk screen" after End, Back or the background grace had ended it on the desk (F7).
        device.getPlugin(ScreenControlPlugin::class.java)?.onRemoteSessionEnded()
        publish("RemoteSessionStopped", null)
        remoteActionExecutor.execute {
            synchronized(lock) {
              try {
                val binding = activeBinding ?: run {
                    releaseHeldInput(); remoteSession.stop()
                    cancelRemoteHeartbeatLocked()
                    return@synchronized
                }
                val attemptId = activeAttemptId ?: run {
                    releaseHeldInput(); remoteSession.stop()
                    cancelRemoteHeartbeatLocked()
                    return@synchronized
                }
                val wire = activeWireBinding ?: run {
                    releaseHeldInput(); remoteSession.stop()
                    cancelRemoteHeartbeatLocked()
                    return@synchronized
                }
                val active = transport
                val snap = remoteSession.snapshot()
                if (active?.isReadyForPackets() == true && snap.remoteSessionId != null) {
                    // A holder ending its own share says screen-stopped (a neutral peer's viewer shows why); else release.
                    val holderStop = neutralPeer && snap.direction == WebRtcScreenDirection.PHONE_TO_DESKTOP
                    sendRemoteSessionControlLocked(
                        binding,
                        attemptId,
                        if (holderStop) {
                            remoteSession.makeMessage(WebRtcRemoteSessionControlKind.SCREEN_STOPPED, attemptId, wire, reason = ScreenExchange.STOP_USER)
                        } else {
                            remoteSession.makeMessage(WebRtcRemoteSessionControlKind.RELEASE, attemptId, wire)
                        },
                    )
                }
                // Ended while the link was not ready: the desk would keep sharing, so the release is owed to the next feature-ready.
                if (active?.isReadyForPackets() != true) snap.remoteSessionId?.let { owedRelease = it }
                releaseHeldInput(); remoteSession.stop()
                cancelRemoteHeartbeatLocked()
                // The video track stays: libwebrtc delivers it once per peer, so
                // dropping it here left every later view black.
                stopPhoneScreenCapture()
                pushViewerState()
              } finally {
                // Under the lock, after the session is stopped: a link loss or a failed request
                // that ran just before cannot leave the viewer's re-ask armed once it is closed.
                resumeScreen.set(false)
              }
            }
        }
    }

    override fun onControlPacket(packet: NetworkPacket): Boolean = runCatching {
        require(packet.type == DeskLinkProtocol.PACKET_TYPE_WEBRTC_SIGNAL_V1)
        val binding = sessions.currentBinding(device.deviceId)
            ?: error("No current DeskLink session for signaling")
        require(device.isPaired && isEnabled()) { "WebRTC signaling requires an enabled paired session" }
        val message = WebRtcSignalingMessage.fromNetworkPacket(packet)
        message.validateFor(DeviceHelper.getDeviceId(context), System.currentTimeMillis())
        require(message.fromDeviceId == device.deviceId) { "WebRTC signaling sender does not match paired device" }
        require(message.verify(device.certificate.publicKey)) { "Invalid paired identity signature on WebRTC signaling" }
        acceptRequestId(message.requestId)
        synchronized(lock) { deskAsk.heard(SystemClock.elapsedRealtime()) }

        when (message.messageType) {
            SignalingMessageType.OFFER -> {
                require(DeviceHelper.getDeviceId(context) > device.deviceId) {
                    "Rejected unexpected WebRTC offer from non-initiator"
                }
                val sdp = requiredString(message.payload, "sdp", MAX_SDP_BYTES)
                // Fetched before the lock: the relay's TURN grant may take 5 s.
                val repeated = synchronized(lock) { activeAttemptId == message.sessionAttemptId }
                val iceServers = if (repeated) emptyList() else iceServersForPath()
                synchronized(lock) {
                    // An attempt ID is random and carries no ordering, so a
                    // second offer while one is already installed can only be a
                    // delayed or duplicated record. Tearing the peer down for it
                    // discarded a healthy connection; the desktop has always
                    // rejected this case and Android now matches.
                    val active = activeAttemptId
                    if (active == message.sessionAttemptId) {
                        // A repeated offer for the attempt already installed is
                        // ignored rather than re-applied.
                        //
                        // Re-applying is not safe here. If our answer round is
                        // still in flight, the pending `setLocalDescription`
                        // would land against a changed remote description and
                        // libwebrtc reports that as a set failure, which routes
                        // into `scheduleRecovery` and tears down a negotiation
                        // that was about to succeed. If the round has finished,
                        // a second answer changes `handover.answerSdp`, and that
                        // SDP is hashed into the authentication transcript both
                        // peers sign — so re-applying after authentication would
                        // invalidate a completed handover.
                        //
                        // The desktop does not produce this case: its
                        // `request_local_description` gates offer creation on a
                        // one-shot flag, so it emits exactly one offer per peer.
                        Log.i(TAG, "Ignoring a repeated offer for the current WebRTC attempt")
                        return@synchronized
                    }
                    // A new signed attempt from the paired initiator is a
                    // restart, never a stale record: the initiator sends one
                    // offer per attempt over one ordered TLS stream, so an
                    // older offer cannot overtake a newer one, and replay is
                    // already refused by `acceptRequestId` above (the request
                    // ID is covered by the signature). Refusing it while our
                    // transport still looked ready is what kept a restarted
                    // desktop locked out until ICE consent freshness expired.
                    // Mirrors the desktop's `offer_attempt_disposition`.
                    closeLocked()
                    resetLadder("inbound offer")
                    activeAttemptId = message.sessionAttemptId
                    attemptStartedAt = SystemClock.elapsedRealtime()
                    lastPeerAttemptId = message.sessionAttemptId
                    activeBinding = binding
                    activeWireBinding = WebRtcWireBinding.fromAttempt(
                        DeviceHelper.getDeviceId(context), device.deviceId, message.sessionAttemptId,
                    )
                    handover.offerSdp = sdp
                    transport = createTransport(binding, message.sessionAttemptId, createLocalChannels = false, iceServers)
                    publish("CreatingAnswer", null)
                    // The answer is made on the peer that took this offer, never on whatever peer is current by then.
                    val answering = transport!!
                    answering.setRemoteDescription(SessionDescription.Type.OFFER, sdp) {
                        answering.createAnswer()
                    }
                }
            }
            SignalingMessageType.ANSWER -> {
                val sdp = requiredString(message.payload, "sdp", MAX_SDP_BYTES)
                // The attempt first: a late answer to a replaced attempt must not cancel the
                // current attempt's answer watchdog nor mark it answered.
                // Applied under the lock, as the offer is: outside it a concurrent closeLocked could hand the
                // peer to the cleanup thread's dispose() first (a native use-after-free).
                synchronized(lock) {
                    val answered = currentTransport(binding, message.sessionAttemptId)
                    handover.answerSdp = sdp
                    cancelAnswerWatchdogLocked()
                    armFeatureReadyWatchdogLocked(binding, message.sessionAttemptId)
                    answered.setRemoteDescription(SessionDescription.Type.ANSWER, sdp)
                }
            }
            SignalingMessageType.ICE_CANDIDATE -> {
                val candidate = requiredString(message.payload, "candidate", MAX_CANDIDATE_BYTES)
                val index = message.payload.getInt("sdpMLineIndex")
                synchronized(lock) {
                    currentTransport(binding, message.sessionAttemptId)
                        .addIceCandidate(IceCandidate(message.payload.optString("sdpMid"), index, candidate))
                }
            }
            SignalingMessageType.END_OF_CANDIDATES -> currentTransport(binding, message.sessionAttemptId)
            SignalingMessageType.ICE_RESTART -> {
                currentTransport(binding, message.sessionAttemptId)
                scheduleRecovery(
                    binding,
                    message.sessionAttemptId,
                    "The peer requested WebRTC recovery",
                    notifyPeer = false,
                )
            }
            SignalingMessageType.RESTART_REQUEST -> {
                val localDeviceId = DeviceHelper.getDeviceId(context)
                require(shouldInitiateForRestartRequest(localDeviceId, device.deviceId)) {
                    "Only the deterministic DeskLink initiator may honor a restart request"
                }
                // An offer of ours still waiting for its answer already is the
                // restart the desktop asks for; replacing it only costs time.
                val inFlight = synchronized(lock) {
                    require(!closed) { "DeskLink WebRTC coordinator is closed" }
                    activeAttemptId != null && handover.answerSdp == null &&
                        SystemClock.elapsedRealtime() - attemptStartedAt < ANSWER_TIMEOUT_MS
                }
                if (inFlight) {
                    publish("RestartRequested", "An offer is already in flight")
                } else {
                    withIceServers { iceServers ->
                        synchronized(lock) {
                            if (closed) return@synchronized
                            closeLocked()
                            recovery.capAtLastRung()
                            recoveryInProgress = false
                            device.setWebRtcRecoveryPending(false)
                            publish("RestartRequested", "Rebuilding WebRTC after the peer restarted")
                            startInitiatorLocked(binding, iceServers)
                        }
                    }
                }
            }
            SignalingMessageType.CLOSE -> synchronized(lock) {
                closeLocked()
                device.setWebRtcRecoveryPending(false)
                recoveryInProgress = false
                publish("Closed", "The peer closed the WebRTC session")
            }
        }
        true
    }.getOrElse { error ->
        Log.w(TAG, "Rejected WebRTC signaling from ${device.deviceId}: ${error.message}", error)
        publish("Failed", error.message)
        true // It was a control packet, never a plugin packet.
    }

    fun close() {
        synchronized(lock) {
            closed = true
            closeLocked()
            device.setWebRtcRecoveryPending(false)
            recoveryInProgress = false
        }
        recoveryExecutor.shutdownNow()
        // Posted from here too: the cleanup thread may only get to it after the runner stopped taking work.
        fileTransfers.close("WebRTC session closed")
        fileRunner.shutdown()
        transportCleanup.close()
        remoteActionExecutor.close()
        peerEvents.close()
        peerInput.close()
        terminalLink.close()
    }

    /**
     * Explicit-unpair close.  This permanently disables this coordinator
     * instance and clears all device callbacks so late peer events cannot
     * recreate WebRTC for an untrusted device.
     */
    fun closeForUnpair() {
        synchronized(lock) {
            if (!closed) {
                closed = true
                closeLocked(reloadPlugins = false)
                device.clearWebRtcBindingsForUnpair()
                device.setWebRtcRecoveryPending(false)
                recoveryInProgress = false
            }
        }
        recoveryExecutor.shutdownNow()
        // Posted from here too: the cleanup thread may only get to it after the runner stopped taking work.
        fileTransfers.close("WebRTC session closed")
        fileRunner.shutdown()
        transportCleanup.close()
        remoteActionExecutor.close()
        peerEvents.close()
        peerInput.close()
        terminalLink.close()
    }

    /**
     * A LAN socket replacement is expected during Wi-Fi handshakes.  It must
     * not invalidate a healthy peer, but an incomplete offer/answer exchange
     * cannot safely continue on the old socket.  Rebuild one attempt through
     * the normal bounded recovery path instead of queueing stale SDP or ICE.
     */
    fun onBootstrapLinkReplaced() {
        val restart = synchronized(lock) {
            if (closed || transport?.isReadyForPackets() == true) {
                publish("BootstrapReplaced", "WebRTC feature transport retained")
                null
            } else {
                val binding = activeBinding?.takeIf(sessions::isCurrent)
                val attemptId = activeAttemptId
                if (binding == null || attemptId == null) {
                    null
                } else {
                    publish("BootstrapReplaced", "Restarting incomplete WebRTC negotiation")
                    binding to attemptId
                }
            }
        }
        if (restart != null) {
            scheduleRecovery(
                restart.first,
                restart.second,
                "LAN bootstrap socket was replaced during WebRTC negotiation",
                notifyPeer = false,
            )
        } else {
            beginIfSupported()
        }
    }

    /**
     * This peer's offer, answer or ICE candidate, sent to the desk only while its attempt is still the current one. The
     * staleness check used to leave only the `synchronized` block, so a late callback from a replaced attempt still went
     * out, and the desk took that old offer for a restart and dropped the attempt it was negotiating.
     */
    private fun onLocalSignal(binding: SessionBinding, attemptId: String, type: SignalingMessageType, payload: JSONObject) {
        val stale = synchronized(lock) {
            if (closed || activeAttemptId != attemptId || activeBinding != binding) return@synchronized true
            when (type) {
                SignalingMessageType.OFFER -> {
                    handover.offerSdp = payload.getString("sdp")
                    cancelOfferWatchdogLocked()
                    armAnswerWatchdogLocked(binding, attemptId)
                }
                // answerSdp is hashed into the signed authentication transcript: a late createAnswer callback
                // from a torn-down transport overwrote the new attempt's answer and every signature then failed.
                SignalingMessageType.ANSWER -> handover.answerSdp = payload.getString("sdp")
                else -> Unit
            }
            false
        }
        if (stale) {
            Log.w(TAG, "Ignoring a stale WebRTC ${type.name} callback")
            return
        }
        sendSignal(binding, attemptId, type, payload)
    }

    private fun createTransport(
        binding: SessionBinding,
        attemptId: String,
        createLocalChannels: Boolean,
        iceServers: List<PeerConnection.IceServer>,
    ): WebRtcTransport = WebRtcTransport(
        context = context,
        factory = WebRtcRuntime.initialize(context),
        transportId = "webrtc:${device.deviceId}:${binding.sessionId}:${binding.connectionGeneration}",
        wireBinding = requireNotNull(activeWireBinding) { "WebRTC wire binding was not initialized" },
        iceServers = iceServers,
        createLocalChannels = createLocalChannels,
        relayOnly = RelaySettings.forceTurn(context),
        lowCostOnly = device.hasLanLink,
        observer = OffThreadObserver(events = peerEvents, input = peerInput, target = object : WebRtcTransport.Observer {
            override fun onSignalingNeeded(type: SignalingMessageType, payload: JSONObject) =
                onLocalSignal(binding, attemptId, type, payload)

            override fun onLivenessEnvelope(envelope: WebRtcEnvelope) = onLivenessEnvelope(binding, envelope)

            override fun onFileFrame(frame: ByteArray) {
                // Inbound data is proof of life, from the current session's peer only; the manager only queues the frame.
                if (sessions.isCurrent(binding)) peerLiveness.onInbound(SystemClock.elapsedRealtime())
                fileTransfers.handleFrame(frame)
            }

            override fun onFileBufferedLow() = fileTransfers.onBufferedAmountLow()

            override fun onEnvelope(envelope: WebRtcEnvelope) {
                runCatching {
                    require(sessions.isCurrent(binding)) { "Stale DeskLink session" }
                    // Bind the envelope to the current wire before recording its
                    // ID, so a message that was never entitled to this session
                    // cannot burn an identifier. This deliberately does NOT
                    // decode the payload: `validate` base64-decodes up to 128 KB,
                    // and every branch below decodes again to obtain its bytes —
                    // doing it here too would double the cost of every file
                    // chunk on the network callback thread.
                    val wire = requireNotNull(synchronized(lock) { activeWireBinding }) {
                        "No active DeskLink WebRTC wire binding"
                    }
                    envelope.requireBoundTo(wire.peerDeviceId, wire.sessionId, wire.generation)
                    peerLiveness.onInbound(SystemClock.elapsedRealtime())
                    finishByEarlyFeature(binding, attemptId, wire, envelope)
                    // Terminal traffic is routed before the replay cache: a busy terminal would
                    // wrap its 4096 entries in about a minute and evict every other feature's
                    // replay protection. Only control messages are recorded there (see below).
                    if (envelope.messageType.startsWith(TERMINAL_MESSAGE_PREFIX)) {
                        handleTerminalEnvelope(binding, attemptId, wire, envelope)
                        return@runCatching
                    }
                    // Accept each authenticated envelope exactly once. The
                    // desktop has always enforced this; without the matching
                    // check here a duplicated or replayed data-channel message
                    // was applied again, and the input-realtime channel is
                    // unordered so duplicates are not merely theoretical.
                    acceptEnvelopeId(attemptId, envelope.messageId)
                    if (
                        envelope.channel == WebRtcChannel.CONTROL.label &&
                        envelope.messageType == WebRtcHandoverControlMessage.MESSAGE_TYPE
                    ) {
                        handleHandoverMessage(binding, attemptId, envelope)
                        return@runCatching
                    }
                    val featuresAllowed = currentTransport(binding, attemptId).handoverState().featuresAllowed
                    // Input is handled on its own thread: one that overtakes the handover's last step (on the event thread) is
                    // dropped, never a protocol failure.
                    if (!featuresAllowed && OffThreadObserver.isInput(envelope.channel)) {
                        inboundDrops.dropped("input before the handover finished")
                        return@runCatching
                    }
                    require(featuresAllowed) {
                        "DeskLink WebRTC feature handover is incomplete"
                    }
                    if (
                        envelope.channel == WebRtcChannel.CONTROL.label &&
                        envelope.messageType == WebRtcRemoteSessionControlMessage.MESSAGE_TYPE
                    ) {
                        handleRemoteSessionMessage(binding, attemptId, envelope)
                        return@runCatching
                    }
                    if (envelope.messageType == WebRtcFileControl.CONTROL_MESSAGE_TYPE) {
                        val wire = requireNotNull(activeWireBinding) {
                            "No active DeskLink WebRTC wire binding"
                        }
                        require(envelope.channel == WebRtcChannel.FILE_CONTROL.label) {
                            "WebRTC file control arrived on the wrong channel"
                        }
                        val payload = envelope.validate(wire.peerDeviceId, wire.sessionId, wire.generation)
                        // Parsed here (small), handled on the file thread.
                        fileTransfers.handleControl(wire, WebRtcFileControl.fromJson(JSONObject(String(payload, Charsets.UTF_8))))
                        return@runCatching
                    }
                    val packet = WebRtcPacketBridge.decode(
                        requireNotNull(activeWireBinding) { "No active DeskLink WebRTC wire binding" },
                        envelope,
                    )
                    deliverFeaturePacket(packet, wire)
                }.onFailure { error ->
                    Log.w(TAG, "Rejected WebRTC feature packet", error)
                    publish("Failed", error.message)
                }
            }

            override fun onControlChannelOpen() {
                if (sessions.isCurrent(binding)) {
                    beginHandover(binding, attemptId)
                }
            }

            override fun onRequiredChannelOpen() {
                // Capabilities may have been confirmed while a channel was still opening.
                synchronized(lock) {
                    if (closed || activeAttemptId != attemptId || activeBinding != binding) return
                    if (handover.remoteCapabilitiesReceived) sendFeatureReady(binding, attemptId)
                }
            }

            override fun onRemoteVideoTrack(track: org.webrtc.VideoTrack) {
                // A track from a replaced or closed peer is disposed, and
                // installing it would give the screen UI something that throws.
                val current = synchronized(lock) {
                    !closed && activeAttemptId == attemptId && activeBinding == binding
                }
                if (!current) return
                device.getPlugin(ScreenControlPlugin::class.java)?.onRemoteVideoTrack(track)
                publish("ScreenTrackReady", track.id())
            }

            override fun onScreenCaptureStopped(reason: String) {
                val locked = phoneIsLocked()
                device.getPlugin(ScreenControlPlugin::class.java)?.onPhoneCaptureStopped(reason)
                synchronized(lock) { unwatchDisplay(); audioEndsWithShareLocked() }
                // The projection token is no longer usable. End only this
                // foreground capture service; the authenticated WebRTC peer
                // and pairing remain available for an explicit new request.
                context.stopService(Intent(context, PhoneScreenCaptureService::class.java))
                val stopped = synchronized(lock) {
                    val active = transport
                    val wire = activeWireBinding
                    val remoteSessionId = remoteSession.snapshot().remoteSessionId ?: return@synchronized false
                    releaseHeldInput()
                    // The viewer is told the share ended (docs/ANY-TO-ANY.md section 4), whatever ended it: a viewer left
                    // with "paused" kept a black picture forever.
                    if (active != null && active.isReadyForPackets() && wire != null &&
                        activeBinding == binding && activeAttemptId == attemptId
                    ) {
                        runCatching {
                            sendRemoteSessionControlLocked(
                                binding,
                                attemptId,
                                remoteSession.makeMessage(
                                    WebRtcRemoteSessionControlKind.SCREEN_STOPPED,
                                    attemptId,
                                    wire,
                                    remoteSessionId = remoteSessionId,
                                    reason = ScreenExchange.stopReason(locked),
                                ),
                            )
                        }
                    }
                    remoteSession.stop()
                    cancelRemoteHeartbeatLocked()
                    true
                }
                if (stopped) {
                    if (locked) postShareStoppedLockedNotice()
                    publish("ScreenStopped", ScreenExchange.stopReason(locked))
                }
            }

            override fun onConnectionStateChanged(state: WebRtcPeerHealth) {
                when (state) {
                    WebRtcPeerHealth.CONNECTED -> {
                        synchronized(lock) {
                            if (!closed && activeAttemptId == attemptId && sessions.isCurrent(binding)) {
                                cancelDisconnectedGraceLocked()
                                // DTLS can be connected before the signed
                                // handover is complete. Keep the scoped power
                                // lease through that final control exchange;
                                // it is released only at feature-ready.
                                if (transport?.isReadyForPackets() == true) {
                                    device.setWebRtcRecoveryPending(false)
                                    recoveryInProgress = false
                                    // Sends queued during the blip: the same transport came
                                    // back, so setWebRtcTransport's flush never runs for it.
                                    device.flushPendingFeaturePackets()
                                    // The same peer recovering needs no new handshake; the
                                    // terminal client ignores this unless it saw the link drop.
                                    activeWireBinding?.let { recovered -> terminalLinkEvent { terminal.onLinkReady(recovered) } }
                                }
                            }
                        }
                        publish("Connected", null)
                    }
                    WebRtcPeerHealth.DISCONNECTED -> scheduleDisconnectedGrace(
                        binding,
                        attemptId,
                        "WebRTC peer connection disconnected",
                    )
                    WebRtcPeerHealth.FAILED -> scheduleRecovery(
                        binding,
                        attemptId,
                        "WebRTC peer connection failed",
                        notifyPeer = true,
                    )
                    WebRtcPeerHealth.CLOSED -> {
                        // Only the current peer's close may drop the track: a
                        // late CLOSED from the peer just replaced would
                        // otherwise blank the new one.
                        val current = synchronized(lock) {
                            !closed && activeAttemptId == attemptId && activeBinding == binding
                        }
                        if (current) {
                            device.getPlugin(ScreenControlPlugin::class.java)?.clearRemoteVideoTrack()
                        }
                        // A remote close is terminal for this peer generation.
                        // A local close during replacement clears activeAttemptId
                        // first, so `scheduleRecovery` safely ignores it.
                        scheduleRecovery(
                            binding,
                            attemptId,
                            "WebRTC peer connection closed",
                            notifyPeer = false,
                        )
                    }
                }
            }

            override fun onFailure(error: Throwable) {
                Log.w(TAG, "WebRTC peer connection failed", error)
                publish("Failed", error.message)
                scheduleRecovery(
                    binding,
                    attemptId,
                    error.message ?: "WebRTC peer connection failed",
                    notifyPeer = true,
                )
            }
        }),
    )

    private fun beginHandover(binding: SessionBinding, attemptId: String) = synchronized(lock) {
        require(sessions.isCurrent(binding)) { "Stale DeskLink session" }
        // A replaced peer's control-channel open, delivered late, must not touch the new
        // attempt's handover: setting its nonce made the new attempt skip its own hello.
        if (closed || activeAttemptId != attemptId || activeBinding != binding) return@synchronized
        val localDeviceId = DeviceHelper.getDeviceId(context)
        publish("Authenticating", null)
        if (localDeviceId >= device.deviceId) return@synchronized
        // A data-channel observer can report Open more than once while a
        // peer is recovering. The signed hello is one attempt-scoped record,
        // so duplicate open events must not create a second nonce or make the
        // responder reject an otherwise healthy feature handover.
        if (handover.localNonce != null) return@synchronized
        val nonce = UUID.randomUUID().toString()
        handover.localNonce = nonce
        sendControl(
            binding,
            attemptId,
            controlMessage(
                WebRtcHandoverControlKind.HELLO,
                attemptId,
                nonce = nonce,
            ),
        )
    }

    private fun handleHandoverMessage(
        binding: SessionBinding,
        attemptId: String,
        envelope: WebRtcEnvelope,
    ) = synchronized(lock) {
        val wire = requireNotNull(activeWireBinding) { "No active DeskLink WebRTC wire binding" }
        val payload = envelope.validate(wire.peerDeviceId, wire.sessionId, wire.generation)
        val message = WebRtcHandoverControlMessage.fromJson(
            JSONObject(String(payload, Charsets.UTF_8)),
        )
        message.validate(wire, attemptId, System.currentTimeMillis())
        val localDeviceId = DeviceHelper.getDeviceId(context)
        val localIsInitiator = localDeviceId < device.deviceId
        val activeTransport = currentTransport(binding, attemptId)

        when (message.kind) {
            WebRtcHandoverControlKind.HELLO -> {
                require(!localIsInitiator) { "WebRTC initiator received an unexpected hello" }
                val initiatorNonce = message.nonce.required("hello nonce")
                val responderNonce = UUID.randomUUID().toString()
                val timestamp = System.currentTimeMillis()
                handover.remoteNonce = initiatorNonce
                handover.localNonce = responderNonce
                handover.authenticationTimestamp = timestamp
                val signature = buildAuthenticationTranscript(attemptId, wire, timestamp)
                    .sign(RsaHelper.getPrivateKey(context))
                sendControl(
                    binding,
                    attemptId,
                    controlMessage(
                        WebRtcHandoverControlKind.CHALLENGE,
                        attemptId,
                        nonce = responderNonce,
                        peerNonce = initiatorNonce,
                        timestamp = timestamp,
                        signatureBase64 = Base64.getEncoder().encodeToString(signature),
                    ),
                )
            }
            WebRtcHandoverControlKind.CHALLENGE -> {
                require(localIsInitiator) { "WebRTC responder received an unexpected challenge" }
                val responderNonce = message.nonce.required("challenge nonce")
                val initiatorNonce = message.peerNonce.required("peer nonce")
                require(handover.localNonce == initiatorNonce) {
                    "WebRTC challenge nonce does not match the initiator"
                }
                handover.remoteNonce = responderNonce
                handover.authenticationTimestamp = message.timestamp
                val transcript = buildAuthenticationTranscript(attemptId, wire, message.timestamp)
                require(transcript.verify(device.certificate.publicKey, message.signature())) {
                    "Invalid paired identity signature on WebRTC challenge"
                }
                handover.peerAuthenticated = true
                sendControl(
                    binding,
                    attemptId,
                    controlMessage(
                        WebRtcHandoverControlKind.RESPONSE,
                        attemptId,
                        nonce = initiatorNonce,
                        peerNonce = responderNonce,
                        timestamp = message.timestamp,
                        signatureBase64 = Base64.getEncoder().encodeToString(
                            transcript.sign(RsaHelper.getPrivateKey(context)),
                        ),
                    ),
                )
            }
            WebRtcHandoverControlKind.RESPONSE -> {
                require(!localIsInitiator) { "WebRTC initiator received an unexpected response" }
                val initiatorNonce = message.nonce.required("response nonce")
                val responderNonce = message.peerNonce.required("peer nonce")
                require(
                    handover.remoteNonce == initiatorNonce &&
                        handover.localNonce == responderNonce &&
                        handover.authenticationTimestamp == message.timestamp
                ) { "WebRTC response does not match the active challenge" }
                val transcript = buildAuthenticationTranscript(attemptId, wire, message.timestamp)
                require(transcript.verify(device.certificate.publicKey, message.signature())) {
                    "Invalid paired identity signature on WebRTC response"
                }
                handover.peerAuthenticated = true
                activeTransport.advanceHandover(WebRtcHandoverMessage.AUTHENTICATED)
                sendControl(
                    binding,
                    attemptId,
                    controlMessage(WebRtcHandoverControlKind.AUTHENTICATED, attemptId),
                )
                sendCapabilities(binding, attemptId)
            }
            WebRtcHandoverControlKind.AUTHENTICATED -> {
                require(localIsInitiator && handover.peerAuthenticated) {
                    "WebRTC authentication acknowledgement arrived before peer verification"
                }
                activeTransport.advanceHandover(WebRtcHandoverMessage.AUTHENTICATED)
                sendCapabilities(binding, attemptId)
            }
            WebRtcHandoverControlKind.CAPABILITIES -> {
                verifyRemoteCapabilities(message)
                if (!handover.remoteCapabilitiesReceived) {
                    handover.remoteCapabilitiesReceived = true
                    activeTransport.advanceHandover(WebRtcHandoverMessage.CAPABILITIES)
                }
                sendFeatureReady(binding, attemptId)
            }
            WebRtcHandoverControlKind.FEATURE_READY -> remoteFeatureReadyLocked(binding, attemptId, activeTransport)
            WebRtcHandoverControlKind.DEGRADED -> {
                activeTransport.advanceHandover(WebRtcHandoverMessage.DEGRADED)
                terminalLinkEvent { terminal.onLinkLost(wire) }
                device.setWebRtcTransport(null)
                device.setWebRtcRecoveryPending(true)
                recoveryInProgress = true
                publish("Degraded", "WebRTC recovery is required")
            }
            WebRtcHandoverControlKind.CLOSE -> closeLocked()
        }
    }

    /** The desk is ready, by its feature-ready or by a feature that came first; the second of the two changes nothing. Caller holds [lock]. */
    private fun remoteFeatureReadyLocked(binding: SessionBinding, attemptId: String, activeTransport: WebRtcTransport) {
        if (handover.remoteFeatureReadyReceived) return
        handover.remoteFeatureReadyReceived = true
        if (handover.localFeatureReadySent) completeFeatureReadyLocked(binding, attemptId, activeTransport)
    }

    /**
     * Channels are separate streams: with a packet lost, a feature the desk sent after its feature-ready can get here first.
     * The desk sends features only once it is ready, so the feature proves it. Only from a verified desk whose capabilities
     * are confirmed and after our own feature-ready; heartbeats and input prove nothing.
     */
    private fun finishByEarlyFeature(binding: SessionBinding, attemptId: String, wire: WebRtcWireBinding, envelope: WebRtcEnvelope) = synchronized(lock) {
        val activeTransport = currentTransport(binding, attemptId)
        if (handover.remoteFeatureReadyReceived || !handover.localFeatureReadySent || !handover.peerAuthenticated ||
            activeTransport.handoverState() != WebRtcHandoverState.CAPABILITIES_CONFIRMED
        ) return@synchronized
        val feature = when (envelope.channel) {
            WebRtcChannel.EVENTS.label -> WebRtcPacketBridge.decode(wire, envelope).type != DeskLinkProtocol.PACKET_TYPE_HEARTBEAT
            WebRtcChannel.FILE_CONTROL.label, WebRtcChannel.TERMINAL.label -> {
                envelope.validate(wire.peerDeviceId, wire.sessionId, wire.generation)
                true
            }
            else -> false
        }
        if (feature) remoteFeatureReadyLocked(binding, attemptId, activeTransport)
    }

    /**
     * Both feature-readys are in: the transport carries features. Called from whichever comes second, our own (held for the
     * channels and sent from `onRequiredChannelOpen`) or the desk's; done only on the desk's, a desk that sent first left
     * the handover unfinished. Caller holds [lock].
     */
    private fun completeFeatureReadyLocked(binding: SessionBinding, attemptId: String, activeTransport: WebRtcTransport) {
        if (!activeTransport.isReadyForPackets()) {
            activeTransport.advanceHandover(WebRtcHandoverMessage.FEATURE_READY)
        }
        device.setWebRtcTransport(activeTransport)
        device.setWebRtcRecoveryPending(false)
        recoveryInProgress = false
        val wire = requireNotNull(activeWireBinding)
        runCatching { fileTransfers.resumeSends(wire) }
            .onFailure { publish("Failed", it.message) }
        terminalLinkEvent { terminal.onLinkReady(wire) }
        // Not a reset: only 60 s of healthy feature-ready starts the ladder over.
        recovery.markReady()
        device.setWebRtcUnavailable(false)
        startLivenessLocked(binding, attemptId)
        owedRelease?.let { owed -> owedRelease = null; runCatching { sendReleaseLocked(owed) } }
        publish("FeatureReady", "LAN is now bootstrap and signaling only")
        // Every owner sends its full snapshot (battery, phone media, clipboard,
        // notifications…); the desk replaces its copy (contract Phase 1).
        device.onFeatureReady()
        ParkedScreen.connected(device.deviceId)
        // F1: "Play <desk>'s sound here" asks again on every link (sessions end with the peer).
        if (org.desklink.mobile.plugins.audio.PhoneAudio.playDeskSound(context, device.deviceId)) requestDeskSoundLocked()
        // The person was watching the desktop when the old peer went:
        // ask again. Control follows the picture in MousePadActivity,
        // and the session password is offered again with the request.
        if (resumeScreen.getAndSet(false)) {
            device.getPlugin(ScreenControlPlugin::class.java)?.onRemoteScreenRequesting()
            requestRemoteView(WebRtcScreenDirection.DESKTOP_TO_PHONE)
        }
    }

    private fun sendCapabilities(binding: SessionBinding, attemptId: String) {
        if (handover.localCapabilitiesSent) return
        val local = DeviceHelper.getDeviceInfo(context)
        sendControl(
            binding,
            attemptId,
            controlMessage(
                WebRtcHandoverControlKind.CAPABILITIES,
                attemptId,
                incomingCapabilities = WebRtcFeatureProfile.capabilities(local.incomingCapabilities),
                outgoingCapabilities = WebRtcFeatureProfile.capabilities(local.outgoingCapabilities),
            ),
        )
        handover.localCapabilitiesSent = true
    }

    private fun sendFeatureReady(binding: SessionBinding, attemptId: String) {
        if (handover.localFeatureReadySent) return
        // Not before control, events and liveness are open (as the desk): a feature or a probe
        // sent into a channel that is not there yet is lost. `onRequiredChannelOpen` comes back.
        if (transport?.requiredChannelsOpen() != true) return
        sendControl(
            binding,
            attemptId,
            controlMessage(WebRtcHandoverControlKind.FEATURE_READY, attemptId),
        )
        handover.localFeatureReadySent = true
        if (handover.remoteFeatureReadyReceived) completeFeatureReadyLocked(binding, attemptId, currentTransport(binding, attemptId))
    }

    private fun sendControl(
        binding: SessionBinding,
        attemptId: String,
        message: WebRtcHandoverControlMessage,
    ) {
        currentTransport(binding, attemptId).sendEnvelope(
            WebRtcChannel.CONTROL,
            WebRtcHandoverControlMessage.MESSAGE_TYPE,
            message.toJson().toString().toByteArray(Charsets.UTF_8),
            System.currentTimeMillis(),
            object : org.desklink.mobile.transport.TransportCallback {
                override fun onSuccess() = Unit
                override fun onFailure(error: org.desklink.mobile.transport.TransportError) {
                    publish("Failed", "Could not send WebRTC handover message: ${error.message}")
                }
            },
        )
    }

    private var controlSequence = 0L

    /** An audio or capture control message (its own sequence, beside the screen's). Caller holds `lock`. */
    private fun sendSessionControlLocked(
        kind: WebRtcRemoteSessionControlKind,
        remoteSessionId: String,
        fill: WebRtcRemoteSessionControlMessage.() -> WebRtcRemoteSessionControlMessage,
    ): Boolean {
        val binding = activeBinding ?: return false
        val attemptId = activeAttemptId ?: return false
        val wire = activeWireBinding ?: return false
        if (transport?.isReadyForPackets() != true) return false
        sendRemoteSessionControlLocked(
            binding,
            attemptId,
            WebRtcRemoteSessionControlMessage(
                remoteSessionVersion = WebRtcRemoteSessionControlMessage.VERSION,
                kind = kind,
                sessionAttemptId = attemptId,
                deviceId = DeviceHelper.getDeviceId(context),
                sessionId = wire.sessionId,
                connectionGeneration = wire.generation,
                remoteSessionId = remoteSessionId,
                sequence = ++controlSequence,
                timestamp = System.currentTimeMillis(),
            ).fill(),
        )
        return true
    }

    // ---- sound both ways (F1, A2) ------------------------------------------------------------------

    private val audioSessions = org.desklink.mobile.plugins.audio.AudioSessions()

    /** The desk sound last ended here: its `audio-ready` may still be on the way, and is not sound the desk started by itself. */
    private var endedHearing: String? = null

    private fun sendAudioLocked(
        kind: WebRtcRemoteSessionControlKind,
        session: org.desklink.mobile.plugins.audio.AudioSessions.Session,
        reason: String? = null,
    ) = sendSessionControlLocked(kind, session.remoteSessionId) {
        copy(
            audioDirection = session.direction.takeIf { kind == WebRtcRemoteSessionControlKind.AUDIO_REQUEST || kind == WebRtcRemoteSessionControlKind.AUDIO_READY }
                ?.let { if (neutralPeer) audioWire(it) else it },
            source = session.source.takeIf { kind == WebRtcRemoteSessionControlKind.AUDIO_REQUEST || kind == WebRtcRemoteSessionControlKind.AUDIO_READY },
            sampleRate = AUDIO_SAMPLE_RATE.takeIf { kind == WebRtcRemoteSessionControlKind.AUDIO_READY },
            channels = AUDIO_CHANNELS.takeIf { kind == WebRtcRemoteSessionControlKind.AUDIO_READY },
            reason = reason,
        )
    }

    /** "Play <desk>'s sound here": ask the desk to send its sound (this phone hears, so it asks). */
    fun requestDeskSound(): Boolean {
        val id = synchronized(lock) { requestDeskSoundLocked() } ?: return false
        // Asked by the person: no answer is told, not left as a switch that reads on over silence.
        // A phone or tablet asks its owner first, and gives them a minute.
        val audio = org.desklink.mobile.plugins.audio.PhoneAudio
        afterAnswerWait(if (neutralPeer) audio.ASK_TIMEOUT_MS else audio.ANSWER_WAIT_MS) {
            if (noAnswer(id)) {
                org.desklink.mobile.plugins.audio.PhoneAudio.setPlayDeskSound(context, device.deviceId, false)
                tellSound(R.string.audio_no_answer)
            }
        }
        return true
    }

    /**
     * "Play this phone's sound on <desk>" (or its microphone), started here. The one that hears asks (A2), so the desk is told
     * to ask; its request then finds [PhoneAudio.offer] and goes straight to Android's own question. False: no link.
     */
    fun offerSound(source: String): Boolean {
        val id = java.util.UUID.randomUUID().toString()
        val audio = org.desklink.mobile.plugins.audio.PhoneAudio
        // Refused here before anything is asked: the computer would answer and be told "busy", and the person "did not answer".
        if (audio.busyWith(audio.sendingTo, device.deviceId)) { tellSound(R.string.audio_busy); return true }
        val sent = synchronized(lock) {
            val asked = org.desklink.mobile.plugins.audio.AudioSessions.Session(id, WebRtcRemoteSessionControlMessage.PHONE_TO_DESK, source)
            audio.offer = org.desklink.mobile.plugins.audio.PhoneAudio.Offer(device.deviceId, id, source)
            sendAudioLocked(WebRtcRemoteSessionControlKind.AUDIO_REQUEST, asked)
        }
        if (!sent) { audio.offer = null; return false }
        afterAnswerWait { if (audio.offer?.remoteSessionId == id) { audio.offer = null; tellSound(R.string.audio_no_answer) } }
        return true
    }

    private fun afterAnswerWait(ms: Long = org.desklink.mobile.plugins.audio.PhoneAudio.ANSWER_WAIT_MS, then: () -> Unit) {
        android.os.Handler(android.os.Looper.getMainLooper()).postDelayed(then, ms)
    }

    /** The sound asked for as [id] never came: it is given up, and an answer after this starts nothing. */
    private fun noAnswer(id: String): Boolean = synchronized(lock) {
        val silent = audioSessions.hearing?.takeIf { it.remoteSessionId == id && !it.live } ?: return false
        audioSessions.end(id)
        endedHearing = id
        sendAudioLocked(WebRtcRemoteSessionControlKind.AUDIO_STOP, silent)
        true
    }

    private fun tellSound(message: Int) = org.desklink.mobile.ui.compose.components.DeskToast.show(context, context.getString(message, device.name), true)

    /** The id asked with, or null without a link. */
    private fun requestDeskSoundLocked(): String? {
        val session = org.desklink.mobile.plugins.audio.AudioSessions.Session(
            java.util.UUID.randomUUID().toString(), WebRtcRemoteSessionControlMessage.DESK_TO_PHONE, "system",
        )
        audioSessions.open(session)?.let { sendAudioLocked(WebRtcRemoteSessionControlKind.AUDIO_STOP, it, reason = "replaced") }
        if (sendAudioLocked(WebRtcRemoteSessionControlKind.AUDIO_REQUEST, session)) return session.remoteSessionId
        audioSessions.end(session.remoteSessionId)
        return null
    }

    fun stopDeskSound() = synchronized(lock) {
        val session = audioSessions.hearing ?: return@synchronized
        audioSessions.end(session.remoteSessionId)
        endedHearing = session.remoteSessionId
        transport?.setAudioPlayout(false)
        if (org.desklink.mobile.plugins.audio.PhoneAudio.hearingFrom == device.deviceId) org.desklink.mobile.plugins.audio.PhoneAudio.hearingFrom = null
        sendAudioLocked(WebRtcRemoteSessionControlKind.AUDIO_STOP, session)
    }

    fun setDeskSoundVolume(percent: Int) = synchronized(lock) { transport?.setPlayoutVolume(percent) }

    /** This device's audio direction as sent to a phone or tablet: the requester hears ("you" send), a sender announces its own sound ("me"). */
    private fun audioWire(local: String) = ScreenExchange.audioWire(local)

    /** The sound the viewer of a shared phone screen hears: asked for once the picture is live, unless the person muted it (once). */
    private fun requestShareSoundLocked() {
        if (audioSessions.hearing != null) return
        if (org.desklink.mobile.plugins.audio.PhoneAudio.shareSoundMuted(context, device.deviceId)) return
        requestDeskSoundLocked()
    }

    /** The viewed share ended: its sound ends with it (the sender is told, nothing plays on). */
    private fun endHearingLocked(notifyPeer: Boolean) {
        val session = audioSessions.hearing ?: return
        audioSessions.end(session.remoteSessionId)
        endedHearing = session.remoteSessionId
        transport?.setAudioPlayout(false)
        if (org.desklink.mobile.plugins.audio.PhoneAudio.hearingFrom == device.deviceId) org.desklink.mobile.plugins.audio.PhoneAudio.hearingFrom = null
        if (notifyPeer) sendAudioLocked(WebRtcRemoteSessionControlKind.AUDIO_STOP, session, reason = "screen-share-ended")
        publish("AudioStopped", "screen-share-ended")
    }

    private fun handleAudioMessageLocked(raw: WebRtcRemoteSessionControlMessage) {
        val audio = org.desklink.mobile.plugins.audio.PhoneAudio
        // On a same-kind link `you`/`me` are the sender's view; the rest of this function speaks this device's (the old names).
        val message = if (!neutralPeer) raw else raw.copy(audioDirection = ScreenExchange.audioLocal(raw.audioDirection))
        if (message.kind == WebRtcRemoteSessionControlKind.AUDIO_REQUEST && neutralPeer &&
            !ScreenExchange.audioMayStart(true, remoteSession.snapshot().let { it.remoteSessionId != null && it.direction == WebRtcScreenDirection.PHONE_TO_DESKTOP && transport?.isCapturingScreen() == true })
        ) {
            sendAudioLocked(
                WebRtcRemoteSessionControlKind.AUDIO_DENIED,
                org.desklink.mobile.plugins.audio.AudioSessions.Session(message.remoteSessionId, WebRtcRemoteSessionControlMessage.PHONE_TO_DESK, message.source ?: "system"),
                reason = "no_share",
            )
            return
        }
        when (message.kind) {
            WebRtcRemoteSessionControlKind.AUDIO_REQUEST -> {
                val source = message.source ?: "system"
                val session = org.desklink.mobile.plugins.audio.AudioSessions.Session(
                    message.remoteSessionId, message.audioDirection ?: WebRtcRemoteSessionControlMessage.PHONE_TO_DESK, source,
                )
                // The requester hears. A desk asking to hear the phone is the only request it may send;
                // the desk's own sound is asked for by this phone.
                if (session.direction != WebRtcRemoteSessionControlMessage.PHONE_TO_DESK ||
                    source !in WebRtcRemoteSessionControlMessage.AUDIO_SOURCES ||
                    (source == "system" && android.os.Build.VERSION.SDK_INT < android.os.Build.VERSION_CODES.Q)
                ) {
                    sendAudioLocked(WebRtcRemoteSessionControlKind.AUDIO_DENIED, session, reason = "unsupported")
                    return
                }
                if (audio.busyWith(audio.sendingTo, device.deviceId)) {
                    sendAudioLocked(WebRtcRemoteSessionControlKind.AUDIO_DENIED, session, reason = "busy")
                    return
                }
                val offered = audio.takeOffer(device.deviceId, source)
                audioSessions.open(session)?.let { replaced ->
                    if (replaced.live) stopSendingLocked(replaced, "replaced", notifyPeer = true)
                }
                // A computer viewing this phone asks for its sound together with the picture: while the share is still starting the
                // request is held, and answered the moment `screen-ready` goes out (or denied if the share never comes).
                if (source == "system" && !neutralPeer && transport?.screenProjection() == null &&
                    remoteSession.snapshot().direction == WebRtcScreenDirection.PHONE_TO_DESKTOP
                ) return
                // Phone sound while this phone's screen is already shared: same projection, no new consent.
                val projection = transport?.screenProjection()
                if (source == "system" && projection != null && audio.hasMicPermission(context)) {
                    startAudioSendingLocked(projection)
                } else {
                    audio.ask(context, device.name, org.desklink.mobile.plugins.audio.PhoneAudio.Pending(device.deviceId, session.remoteSessionId, source, offered = offered))
                }
            }
            WebRtcRemoteSessionControlKind.AUDIO_READY -> {
                if (message.remoteSessionId == endedHearing) return
                val session = audioSessions.ready(message.remoteSessionId)
                    // A2 lets the desk start its sound here unasked ("Play on <phone>"): taken when
                    // "Let <desk> play sound here" is on (default), refused otherwise.
                    ?: message.takeIf { it.audioDirection == WebRtcRemoteSessionControlMessage.DESK_TO_PHONE }?.let { pushed ->
                        // It crossed our own ask for the same sound: the answer to that comes next, under its own id. Taking this one
                        // too made each side stop the other's, and a computer's screen opened without its sound.
                        if (audioSessions.hearing?.let { !it.live && it.source == (pushed.source ?: "system") } == true) return
                        val offered = org.desklink.mobile.plugins.audio.AudioSessions.Session(
                            pushed.remoteSessionId, WebRtcRemoteSessionControlMessage.DESK_TO_PHONE, pushed.source ?: "system", live = true,
                        )
                        if (!audio.deskMayPlay(context, device.deviceId)) {
                            sendAudioLocked(WebRtcRemoteSessionControlKind.AUDIO_DENIED, offered, reason = "declined")
                            return
                        }
                        audioSessions.open(offered)?.let { sendAudioLocked(WebRtcRemoteSessionControlKind.AUDIO_STOP, it, reason = "replaced") }
                        offered
                    }
                    ?: return
                if (session.direction == WebRtcRemoteSessionControlMessage.DESK_TO_PHONE) {
                    transport?.setPlayoutVolume(audio.volume(context, device.deviceId))
                    transport?.setAudioPlayout(true)
                    audio.hearingFrom = device.deviceId
                    publish("AudioHearing", session.source)
                }
            }
            WebRtcRemoteSessionControlKind.AUDIO_CONTROL -> {
                val sending = audioSessions.sending?.takeIf { it.remoteSessionId == message.remoteSessionId } ?: return
                when (message.action) {
                    "mute" -> PhoneAudioEngine.muted = true
                    "unmute" -> PhoneAudioEngine.muted = false
                    else -> Log.d(TAG, "audio-control ${message.action} for ${sending.source} ignored")
                }
            }
            WebRtcRemoteSessionControlKind.AUDIO_STOP,
            WebRtcRemoteSessionControlKind.AUDIO_DENIED -> {
                audio.withdrawn(context, device.deviceId, message.remoteSessionId)
                // The computer will not take the sound offered from here.
                if (audio.offer?.remoteSessionId == message.remoteSessionId) {
                    audio.offer = null
                    tellSound(if (message.reason == "unsupported") R.string.audio_offer_unsupported else R.string.audio_offer_refused)
                    return
                }
                val ended = audioSessions.end(message.remoteSessionId) ?: return
                if (ended.direction == WebRtcRemoteSessionControlMessage.DESK_TO_PHONE) {
                    transport?.setAudioPlayout(false)
                    if (audio.hearingFrom == device.deviceId) audio.hearingFrom = null
                    publish("AudioStopped", message.reason)
                    // Refused, or switched off at the computer: the choice goes too, or every switch would say on and each reconnect ask again.
                    val broke = message.kind == WebRtcRemoteSessionControlKind.AUDIO_STOP && message.reason == "unavailable"
                    if (message.kind == WebRtcRemoteSessionControlKind.AUDIO_DENIED || message.reason == "stopped" || broke) audio.setPlayDeskSound(context, device.deviceId, false)
                    if (broke) tellSound(R.string.audio_desk_broke)
                    // It ended with the picture it had joined, but the person wants it by itself: asked for again.
                    if (message.reason == "screen-share-ended" && audio.playDeskSound(context, device.deviceId)) requestDeskSoundLocked()
                    // The desk refused the sound the person asked for: say why (busy, unsupported, no share), not a switch that reads on and a silence.
                    if (message.kind == WebRtcRemoteSessionControlKind.AUDIO_DENIED) tellSound(org.desklink.mobile.plugins.audio.PhoneAudio.deskRefusalRes(message.reason))
                } else {
                    stopSendingLocked(ended, message.reason ?: "stopped", notifyPeer = false)
                }
            }
            else -> Unit
        }
    }

    /**
     * The person allowed it (from a visible activity, or the running screen share): this phone's
     * microphone, or its sound through [projection], goes to the desk.
     */
    fun startAudioSending(projection: android.media.projection.MediaProjection?): Boolean = synchronized(lock) { startAudioSendingLocked(projection) }

    private fun startAudioSendingLocked(projection: android.media.projection.MediaProjection?): Boolean {
        val session = audioSessions.sending ?: return false
        org.desklink.mobile.plugins.audio.PhoneAudio.clearAsk(context, device.deviceId)
        // Another computer got the microphone while this one's question waited: no sharing.
        if (org.desklink.mobile.plugins.audio.PhoneAudio.busyWith(org.desklink.mobile.plugins.audio.PhoneAudio.sendingTo, device.deviceId)) {
            audioSessions.end(session.remoteSessionId)
            sendAudioLocked(WebRtcRemoteSessionControlKind.AUDIO_DENIED, session, reason = "busy")
            return false
        }
        // Phone sound is captured through AudioPlaybackCapture, which exists from Android 10: below it the stream would be
        // silence while the desk reads "sharing". Refused at once, in words (the desk says "it needs Android 10").
        if (session.source == "system" && !PhoneAudioEngine.supportsPhoneSound()) {
            audioSessions.end(session.remoteSessionId)
            sendAudioLocked(WebRtcRemoteSessionControlKind.AUDIO_DENIED, session, reason = "unsupported")
            return false
        }
        // A microphone start for a session the desk has since replaced with one for phone sound: a refusal, never a throw
        // out of the service's onStartCommand (that killed the app).
        if (session.source == "system" && projection == null) return false
        val active = transport ?: return false
        PhoneAudioEngine.muted = false
        // Off the recording thread: stopping it from itself would wait for itself.
        PhoneAudioEngine.onCaptureFailed = {
            android.os.Handler(android.os.Looper.getMainLooper()).post {
                stopAudioSending("unavailable", notifyPeer = true, onlySessionId = session.remoteSessionId)
                tellSound(R.string.audio_unavailable)
            }
        }
        active.restartRecording {
            if (session.source == "system") PhoneAudioEngine.usePhoneSound(projection!!) else PhoneAudioEngine.useMicrophone()
        }
        audioSessions.ready(session.remoteSessionId)
        // Sound taken through the screen share's own projection ends with the share (it cannot outlive it).
        audioOnScreenProjection = session.source == "system" && projection != null && projection === active.screenProjection()
        org.desklink.mobile.plugins.audio.PhoneAudio.sendingTo = device.deviceId
        org.desklink.mobile.plugins.audio.PhoneAudio.sendingSource = session.source
        sendAudioLocked(WebRtcRemoteSessionControlKind.AUDIO_READY, session)
        publish("AudioSending", session.source)
        return true
    }

    /** Phone sound through the running screen share's projection, if there is one. */
    fun startAudioSendingWithScreen(): Boolean = synchronized(lock) {
        val projection = transport?.screenProjection() ?: return@synchronized false
        startAudioSendingLocked(projection)
    }

    /**
     * This phone stops sending (Stop, the desk, a replacement). Idempotent. With [onlySessionId] only
     * that session: a service ending late must not stop the session that replaced its own.
     */
    /** W0: a Bucket item removed mid-transfer: the incoming file is cancelled on both sides. */
    fun cancelBucketReceive(relpath: String) = runCatching { fileTransfers.cancelFolderReceive(relpath) }
    /** Cancel on the transfer notification. */
    fun cancelFileTransfers(jobIds: Set<Long>) = runCatching { fileTransfers.cancelJobs(jobIds) }

    /** The gallery switch was turned off: pictures being sent, or waiting to resume, stop. */
    fun cancelGallerySends() = runCatching { fileTransfers.cancelGallery() }

    /** The same for a file this phone is sending. */
    fun cancelBucketSend(relpath: String) = runCatching { fileTransfers.cancelFolderSend(relpath) }

    fun stopAudioSending(reason: String, notifyPeer: Boolean, onlySessionId: String? = null) = synchronized(lock) {
        audioSessions.sending
            ?.takeIf { onlySessionId == null || it.remoteSessionId == onlySessionId }
            ?.let { stopSendingLocked(it, reason, notifyPeer) }
    }

    /** The phone-to-desk session now sending, if any. */
    fun sendingSessionId(): String? = synchronized(lock) { audioSessions.sending?.remoteSessionId }

    /** The person said no, or Android did. */
    fun denyAudio(reason: String) = synchronized(lock) {
        val session = audioSessions.sending ?: return@synchronized
        audioSessions.end(session.remoteSessionId)
        sendAudioLocked(WebRtcRemoteSessionControlKind.AUDIO_DENIED, session, reason = reason)
    }

    /** A held phone-sound request (see `handleAudioMessageLocked`): not yet answered, system source. */
    private fun heldSystemAudioLocked() = audioSessions.sending?.takeIf { !it.live && it.source == "system" }

    /** `screen-ready` is out: the held request is answered with the share's own projection (no new consent), or denied with the reason. */
    private fun answerHeldSystemAudioLocked() {
        val held = heldSystemAudioLocked() ?: return
        val projection = transport?.screenProjection()
        val refusal = ScreenExchange.heldAudioAnswer(projection != null, org.desklink.mobile.plugins.audio.PhoneAudio.hasMicPermission(context))
        // The sound comes with the picture, and Android's permission is missing: asked for once. A later share does not nag; the
        // computer's sound button (a request of its own) asks again.
        if (refusal == "permission" && org.desklink.mobile.plugins.audio.PhoneAudio.firstShareSoundAsk(context)) {
            org.desklink.mobile.plugins.audio.PhoneAudio.ask(context, device.name, org.desklink.mobile.plugins.audio.PhoneAudio.Pending(device.deviceId, held.remoteSessionId, held.source))
        } else if (refusal != null || projection == null) denyHeldSystemAudioLocked(refusal ?: "no_share") else startAudioSendingLocked(projection)
    }

    private fun denyHeldSystemAudioLocked(reason: String) {
        val held = heldSystemAudioLocked() ?: return
        audioSessions.end(held.remoteSessionId)
        sendAudioLocked(WebRtcRemoteSessionControlKind.AUDIO_DENIED, held, reason = reason)
    }

    /** The phone's sound is going through the running screen share's projection. */
    private var audioOnScreenProjection = false

    /** The screen share ended (stopped, revoked, failed): sound that rode on its projection ends with it, and the computer is told. */
    private fun audioEndsWithShareLocked() {
        denyHeldSystemAudioLocked("no_share")
        if (!audioOnScreenProjection) return
        audioOnScreenProjection = false
        audioSessions.sending?.let { stopSendingLocked(it, "screen-share-ended", notifyPeer = true) }
    }

    private fun stopSendingLocked(session: org.desklink.mobile.plugins.audio.AudioSessions.Session, reason: String, notifyPeer: Boolean) {
        audioOnScreenProjection = false
        audioSessions.end(session.remoteSessionId)
        org.desklink.mobile.plugins.audio.PhoneAudio.withdrawn(context, device.deviceId, session.remoteSessionId)
        transport?.setAudioRecording(false)
        // The audio module is the process's one: only the computer it is feeding may put it down.
        val feeding = org.desklink.mobile.plugins.audio.PhoneAudio.sendingTo
        if (org.desklink.mobile.plugins.audio.PhoneAudio.mayReset(feeding, device.deviceId)) PhoneAudioEngine.reset()
        if (org.desklink.mobile.plugins.audio.PhoneAudio.sendingTo == device.deviceId) {
            org.desklink.mobile.plugins.audio.PhoneAudio.sendingTo = null
            org.desklink.mobile.plugins.audio.PhoneAudio.sendingSource = null
        }
        if (notifyPeer) sendAudioLocked(WebRtcRemoteSessionControlKind.AUDIO_STOP, session, reason = reason)
        context.stopService(Intent(context, org.desklink.mobile.plugins.audio.PhoneAudioService::class.java))
        publish("AudioSendStopped", reason)
    }

    // ---- insert from phone (F3, I1) ------------------------------------------------------------------

    private fun handleCaptureMessageLocked(message: WebRtcRemoteSessionControlMessage) {
        val capture = org.desklink.mobile.plugins.capture.PhoneCapture
        val id = message.captureId ?: message.remoteSessionId
        when (message.kind) {
            WebRtcRemoteSessionControlKind.CAPTURE_REQUEST -> {
                val request = org.desklink.mobile.plugins.capture.CaptureRequest.of(device.deviceId, id, message.captureKind, message.target)
                if (request == null) {
                    sendCaptureCancelledLocked(id, "unsupported")
                    return
                }
                capture.request(context, device.name, request)?.let { replaced -> sendCaptureCancelledLocked(replaced.captureId, "user") }
            }
            WebRtcRemoteSessionControlKind.CAPTURE_CANCELLED -> capture.cancelledByDesk(context, device.deviceId, id)
            else -> Unit
        }
    }

    /** `capture-result`: text/qr carry the text; photo/scan say what file follows (and how many pages). */
    fun sendCaptureResult(captureId: String, kind: String, text: String? = null, mimeType: String? = null, pages: Int? = null): Boolean =
        synchronized(lock) {
            sendSessionControlLocked(WebRtcRemoteSessionControlKind.CAPTURE_RESULT, captureId) {
                copy(captureId = captureId, captureKind = kind, text = text, mimeType = mimeType, pages = pages)
            }
        }

    fun sendCaptureCancelled(captureId: String, reason: String): Boolean = synchronized(lock) { sendCaptureCancelledLocked(captureId, reason) }

    private fun sendCaptureCancelledLocked(captureId: String, reason: String) =
        sendSessionControlLocked(WebRtcRemoteSessionControlKind.CAPTURE_CANCELLED, captureId) { copy(captureId = captureId, reason = reason) }

    /** The peer went: every audio session ends with it, silently (there is no one to tell). */
    private fun endAudioWithPeerLocked() {
        if (org.desklink.mobile.plugins.audio.PhoneAudio.hearingFrom == device.deviceId) org.desklink.mobile.plugins.audio.PhoneAudio.hearingFrom = null
        if (audioSessions.clear().any { it.direction == WebRtcRemoteSessionControlMessage.PHONE_TO_DESK }) {
            val feeding = org.desklink.mobile.plugins.audio.PhoneAudio.sendingTo
            if (feeding == null || feeding == device.deviceId) PhoneAudioEngine.reset()
            if (org.desklink.mobile.plugins.audio.PhoneAudio.sendingTo == device.deviceId) {
                org.desklink.mobile.plugins.audio.PhoneAudio.sendingTo = null
                org.desklink.mobile.plugins.audio.PhoneAudio.sendingSource = null
            }
            if (feeding == null || feeding == device.deviceId) context.stopService(Intent(context, org.desklink.mobile.plugins.audio.PhoneAudioService::class.java))
        }
    }

    private fun sendRemoteSessionControlLocked(
        binding: SessionBinding,
        attemptId: String,
        message: WebRtcRemoteSessionControlMessage,
    ) {
        currentTransport(binding, attemptId).sendEnvelope(
            WebRtcChannel.CONTROL,
            WebRtcRemoteSessionControlMessage.MESSAGE_TYPE,
            message.toJson().toString().toByteArray(Charsets.UTF_8),
            System.currentTimeMillis(),
            object : org.desklink.mobile.transport.TransportCallback {
                override fun onSuccess() = Unit
                override fun onFailure(error: org.desklink.mobile.transport.TransportError) {
                    publish("RemoteSessionFailed", error.message)
                }
            },
        )
    }

    private fun handleRemoteSessionMessage(
        binding: SessionBinding,
        attemptId: String,
        envelope: WebRtcEnvelope,
    ) = synchronized(lock) {
        val wire = requireNotNull(activeWireBinding) { "No active DeskLink WebRTC wire binding" }
        val payload = envelope.validate(wire.peerDeviceId, wire.sessionId, wire.generation)
        val json = JSONObject(String(payload, Charsets.UTF_8))
        // A kind from a newer build is ignored, never an error: an old peer must keep working.
        if (WebRtcRemoteSessionControlKind.fromWireNameOrNull(json.optString("kind")) == null) {
            Log.i(TAG, "Ignoring unsupported remote-session kind ${json.optString("kind").take(40)}")
            return@synchronized
        }
        val message = WebRtcRemoteSessionControlMessage.fromJson(json)
        // Insert from phone (F3) is its own exchange.
        if (message.kind.isCapture) {
            message.validate(wire, attemptId, System.currentTimeMillis())
            handleCaptureMessageLocked(message)
            return@synchronized
        }
        // Audio (F1) has its own sessions too.
        if (message.kind.isAudio) {
            message.validate(wire, attemptId, System.currentTimeMillis())
            handleAudioMessageLocked(message)
            return@synchronized
        }
        // The session transition may clear its direction. Keep the prior
        // direction so an explicit peer stop can also end a local
        // MediaProjection capture that was sending phone pixels to desktop.
        val previousDirection = remoteSession.snapshot().direction
        val wasControlled = remoteSession.snapshot().state == WebRtcRemoteSessionState.CONTROLLING
        if (message.neutral && handleNeutralScreenRequestLocked(binding, attemptId, wire, message)) return@synchronized
        if (!remoteSession.accept(message, wire, attemptId)) {
            // A late message for a session this side has already left: it
            // changed nothing, and must not stop a capture or clear a track.
            Log.d(TAG, "Ignoring stale remote-session message ${message.kind.wireName}")
            return@synchronized
        }
        when (message.kind) {
            WebRtcRemoteSessionControlKind.REQUEST_VIEW -> {
                val offeredHere = remoteSession.answersOffer(message.remoteSessionId, message.direction, anyId = message.neutral)
                if (message.direction == WebRtcScreenDirection.DESKTOP_TO_PHONE) {
                    remoteSession.markScreenReady(WebRtcScreenDirection.DESKTOP_TO_PHONE)
                }
                sendRemoteSessionControlLocked(
                    binding,
                    attemptId,
                    remoteSession.makeMessage(
                        WebRtcRemoteSessionControlKind.VIEW_GRANTED,
                        attemptId,
                        wire,
                        remoteSessionId = message.remoteSessionId,
                    ),
                )
                if (message.direction == WebRtcScreenDirection.PHONE_TO_DESKTOP) {
                    // The plugin starts Android's explicit MediaProjection flow, unless the capture really runs. An answer
                    // to this phone's own offer was asked for here: no "the desk wants your screen" prompt.
                    // The plan (ScreenExchange.holderPlan): a `screen` grant of `on`, or a consent given within 10 minutes, skips only
                    // this app's prompt, never Android's consent sheet (single use on API 34+).
                    transport?.viewerLanCeilingKbps = message.maxKbps
                    transport?.phoneViewer = neutralPeer
                    val wantControl = message.wantControl == true
                    wantControlSession = message.remoteSessionId.takeIf { wantControl }
                    // Asked again while the capture runs, or by the computer it was running for when the link dropped: no prompt is
                    // needed, and the new session is ready now.
                    if (transport?.isCapturingScreen() == true || resumeParkedShareLocked(message.neutral, offeredHere)) {
                        announcePhoneScreenLocked(binding, attemptId, wire)
                    } else {
                        val plan = holderPlanFor(message.neutral, offeredHere)
                        // One prompt for view and control when the viewer wanted both and the control grant asks (ScreenExchange.holderPrompt).
                        val combined = wantControl && holderPromptFor(plan) == ScreenExchange.HolderPrompt.VIEW_AND_CONTROL
                        device.getPlugin(ScreenControlPlugin::class.java)
                            ?.askForCapture(
                                plan == ScreenExchange.HolderPlan.SYSTEM_DIALOG && !combined,
                                capturing = false,
                                withControl = combined,
                            )
                    }
                }
            }
            WebRtcRemoteSessionControlKind.REQUEST_CONTROL,
            WebRtcRemoteSessionControlKind.TAKEOVER_REQUEST -> {
                // Control of THIS phone only goes with this phone's screen being shared to that computer.
                if (!mayGrantControl(remoteSession.snapshot().direction, transport?.isCapturingScreen() == true)) {
                    remoteSession.controlRequestTimedOut(message.remoteSessionId) // back to what it was, not "requesting"
                    sendRemoteSessionControlLocked(
                        binding,
                        attemptId,
                        remoteSession.makeMessage(
                            WebRtcRemoteSessionControlKind.CONTROL_DENIED,
                            attemptId,
                            wire,
                            remoteSessionId = message.remoteSessionId,
                            reason = "The phone's screen is not being shared",
                        ),
                    )
                } else if (controlRefusedByPerson()) {
                    // The person's own off, or "View only" in the combined prompt within the last 10 minutes: never asked again.
                    sendRemoteSessionControlLocked(
                        binding,
                        attemptId,
                        remoteSession.makeMessage(
                            WebRtcRemoteSessionControlKind.CONTROL_DENIED,
                            attemptId,
                            wire,
                            remoteSessionId = message.remoteSessionId,
                            reason = ScreenExchange.REASON_NOT_ALLOWED,
                        ),
                    )
                    remoteSession.controlRequestTimedOut(message.remoteSessionId)
                } else if (org.desklink.mobile.plugins.mousereceiver.AccessibilityGate.acquire(context) == null) {
                    // No prompt here: the desk asks for control on every share (and again, backing off), so a phone
                    // without the service posted "<desk> wants to control this phone" for merely viewing it (16:31).
                    // The desk's window says why and offers Ask on device, whose Allow opens the setup; only a stop
                    // that Android made is told here, once.
                    org.desklink.mobile.plugins.mousereceiver.AccessibilitySetupActivity.tellIfStopped(context)
                    remoteSession.controlRequestTimedOut(message.remoteSessionId) // back to viewing, not left "requesting"
                    if (message.neutral) {
                        accessibilityDeniedSession = message.remoteSessionId
                        // A phone or tablet asks for control on its own only with the view; a separate request is its person's
                        // "Ask to turn on", so this device says what is missing, with the button that opens the setup.
                        org.desklink.mobile.plugins.mousereceiver.AccessibilitySetupActivity.tellControlWanted(
                            context, device.deviceId, message.remoteSessionId, device.name, again = true,
                        )
                    }
                    sendRemoteSessionControlLocked(
                        binding,
                        attemptId,
                        remoteSession.makeMessage(
                            WebRtcRemoteSessionControlKind.CONTROL_DENIED,
                            attemptId,
                            wire,
                            remoteSessionId = message.remoteSessionId,
                            reason = if (message.neutral) {
                                org.desklink.mobile.plugins.permissions.Neutral.ACCESSIBILITY_OFF
                            } else if (org.desklink.mobile.plugins.mousereceiver.AccessibilitySetupActivity.stoppedByAndroid(context)) {
                                // Said apart: the person turned it on, and Android (ColorOS on a force stop or an update) turned it off.
                                org.desklink.mobile.protocol.desklinkv9.DeskLinkProtocol.CONTROL_DENIED_STOPPED_BY_ANDROID
                            } else {
                                org.desklink.mobile.protocol.desklinkv9.DeskLinkProtocol.CONTROL_DENIED_ACCESSIBILITY_OFF
                            },
                        ),
                    )
                } else {
                    remoteSession.grantPeerControl(message.remoteSessionId, wire)
                    sendRemoteSessionControlLocked(
                        binding,
                        attemptId,
                        remoteSession.makeMessage(
                            WebRtcRemoteSessionControlKind.CONTROL_GRANTED,
                            attemptId,
                            wire,
                            remoteSessionId = message.remoteSessionId,
                        ),
                    )
                }
            }
            WebRtcRemoteSessionControlKind.VIEW_GRANTED,
            WebRtcRemoteSessionControlKind.SCREEN_READY -> {
                if (message.direction == WebRtcScreenDirection.DESKTOP_TO_PHONE) {
                    val screen = device.getPlugin(ScreenControlPlugin::class.java)
                    // Install the track from the live peer now. Relying on the
                    // one-time onAddTrack alone lost it to a plugin reload, and
                    // the desktop's picture decoded but was never shown.
                    transport?.remoteVideoTrack()?.let { track -> screen?.onRemoteVideoTrack(track) }
                    screen?.onRemoteScreenReady(message.screenWidth, message.screenHeight, message.screenCount, message.display, message.screenIndex)
                    if (message.neutral) {
                        if (message.kind == WebRtcRemoteSessionControlKind.VIEW_GRANTED) scheduleGrantedTimeout(message.remoteSessionId)
                        else requestShareSoundLocked()
                    }
                    // Control asked for before the view was live goes out now.
                    if (remoteSession.takeQueuedControl()) requestRemoteControl()
                }
            }
            WebRtcRemoteSessionControlKind.RESUME -> {
                device.getPlugin(ScreenControlPlugin::class.java)?.onRemoteControlStopped()
            }
            WebRtcRemoteSessionControlKind.PAUSE_LOCKED,
            WebRtcRemoteSessionControlKind.SCREEN_STOPPED,
            WebRtcRemoteSessionControlKind.RELEASE -> {
                if (previousDirection == WebRtcScreenDirection.PHONE_TO_DESKTOP) {
                    device.getPlugin(ScreenControlPlugin::class.java)
                        ?.onPhoneCaptureStopped("Phone screen sharing was stopped by the paired device")
                    stopPhoneScreenCapture()
                    context.stopService(Intent(context, PhoneScreenCaptureService::class.java))
                }
                val screen = device.getPlugin(ScreenControlPlugin::class.java)
                if (message.kind == WebRtcRemoteSessionControlKind.PAUSE_LOCKED) {
                    screen?.onRemotePaused()
                } else {
                    screen?.onRemoteSessionEnded()
                }
            }
            WebRtcRemoteSessionControlKind.CONTROL_GRANTED,
            WebRtcRemoteSessionControlKind.TAKEOVER_GRANTED -> {
                device.getPlugin(ScreenControlPlugin::class.java)?.onRemoteControlGranted()
            }
            WebRtcRemoteSessionControlKind.CONTROL_DENIED -> {
                val screen = device.getPlugin(ScreenControlPlugin::class.java)
                if (message.reason == ScreenExchange.REASON_LEASE_EXPIRED) {
                    // Not a refusal: the desk dropped the lease; ask for it again.
                    screen?.onRemoteControlStopped()
                    requestRemoteControl()
                } else
                passwordDenial(message.reason)?.let { screen?.onPasswordDenied(it, control = true) }
                    ?: screen?.onRemoteControlDenied(
                        // The holder's neutral reasons, said plainly (anything else renders generically).
                        when (message.reason) {
                            ScreenExchange.REASON_NOT_ALLOWED -> context.getString(R.string.remote_control_not_allowed, device.name)
                            ScreenExchange.REASON_NOT_SUPPORTED -> context.getString(R.string.remote_control_not_supported, device.name)
                            ScreenExchange.REASON_ACCESSIBILITY_OFF -> context.getString(R.string.remote_control_view_only_accessibility, device.name)
                            else -> message.reason
                        },
                        code = message.reason,
                    )
            }
            WebRtcRemoteSessionControlKind.INPUT_FOCUS -> {
                Log.i(TAG, "Desk text focus: editable=${message.editable}")
                device.getPlugin(ScreenControlPlugin::class.java)
                    ?.onDesktopTextFocus(message.editable == true)
            }
            WebRtcRemoteSessionControlKind.VIEW_DENIED,
            WebRtcRemoteSessionControlKind.SCREEN_ERROR -> {
                val screen = device.getPlugin(ScreenControlPlugin::class.java)
                // F2: no virtual monitor on this desk — say so and show a mirror instead.
                if (message.reason == org.desklink.mobile.plugins.screen.ScreenDisplay.REASON_UNSUPPORTED) {
                    org.desklink.mobile.plugins.screen.ScreenDisplay.refusedBy(device.deviceId)
                    screen?.onExtendUnsupported()
                    requestRemoteView(WebRtcScreenDirection.DESKTOP_TO_PHONE)
                    return@synchronized
                }
                if (message.reason == org.desklink.mobile.plugins.screen.ScreenDisplay.REASON_SIZE) {
                    org.desklink.mobile.plugins.screen.ScreenDisplay.mirrorOnce(device.deviceId)
                    screen?.onExtendUnsupported()
                    requestRemoteView(WebRtcScreenDirection.DESKTOP_TO_PHONE)
                    return@synchronized
                }
                passwordDenial(message.reason)?.let { screen?.onPasswordDenied(it, control = false) }
                    ?: screen?.onRemoteViewFailed(
                        when (message.reason) {
                            ScreenExchange.REASON_NOT_ALLOWED -> context.getString(R.string.remote_screen_not_allowed, device.name)
                            ScreenControlPlugin.REASON_DECLINED -> context.getString(R.string.remote_screen_declined, device.name)
                            ScreenExchange.REASON_NOT_SUPPORTED -> context.getString(R.string.remote_screen_not_supported, device.name)
                            "unsupported" -> context.getString(R.string.remote_screen_unsupported_here, device.name)
                            else -> message.reason
                        },
                    )
            }
            else -> Unit
        }
        remoteSession.snapshot().let { s ->
            transport?.setScreenControlled(
                s.state == WebRtcRemoteSessionState.CONTROLLING && s.direction == WebRtcScreenDirection.PHONE_TO_DESKTOP,
            )
        }
        updateRemoteHeartbeatLocked(binding, attemptId)
        pushViewerState()
        // Whatever ended or paused the control, a drag the desk was holding goes with it (not while a glide uses the pointer).
        if (remoteSession.snapshot().state != WebRtcRemoteSessionState.CONTROLLING &&
            !org.desklink.mobile.plugins.inputdevicesreceiver.Glide.isGliding(device.deviceId)
        ) releaseHeldInput(controlEnded = wasControlled)
        publish(
            "RemoteSession",
            "${message.kind.wireName} → ${remoteSession.snapshot().state.name}" +
                (message.reason?.let { ": $it" } ?: ""),
        )
    }

    /** Carries on with the share the last peer left behind ([ParkedScreen]), unless the person has since turned sharing off. */
    private fun resumeParkedShareLocked(neutral: Boolean, offeredHere: Boolean): Boolean {
        val active = transport ?: return false
        if (!ParkedScreen.holds(device.deviceId)) return false
        if (device.getPlugin(ScreenControlPlugin::class.java) == null || holderPlanFor(neutral, offeredHere) == ScreenExchange.HolderPlan.DENY) return false
        val capture = ParkedScreen.take(device.deviceId) ?: return false
        val geometry = screenGeometry()
        return runCatching { active.adoptScreenCapture(capture, geometry.first, geometry.second) }
            .onSuccess {
                sharedGeometry = geometry
                Log.i(TAG, "The screen share carries on over the new connection")
                remoteSession.snapshot().remoteSessionId?.let {
                    org.desklink.mobile.plugins.mousereceiver.AccessibilitySetupActivity.shareCarriesOn(device.deviceId, it)
                }
                PhoneScreenCaptureService.refreshNotice(context)
            }
            .onFailure {
                Log.w(TAG, "Could not carry the screen share on (${it.javaClass.simpleName})")
                transportCleanup.execute { if (active.isCapturingScreen()) active.stopScreenCapture() else capture.end() }
            }
            .isSuccess
    }

    private fun holderPlanFor(neutral: Boolean, offeredHere: Boolean) = ScreenExchange.holderPlan(
        neutral = neutral,
        grant = org.desklink.mobile.plugins.permissions.LocalPermissions.screenGrant(context, device.deviceId),
        offeredHere = offeredHere,
        capturing = transport?.isCapturingScreen() == true,
        recentAllow = ScreenExchange.Consent.allowed(device.deviceId),
        recentDeny = ScreenExchange.Consent.denied(device.deviceId),
    )

    private fun holderPromptFor(plan: ScreenExchange.HolderPlan): ScreenExchange.HolderPrompt {
        if (plan == ScreenExchange.HolderPlan.DENY || plan == ScreenExchange.HolderPlan.NOTHING) {
            return if (plan == ScreenExchange.HolderPlan.DENY) ScreenExchange.HolderPrompt.DENY else ScreenExchange.HolderPrompt.NONE
        }
        return ScreenExchange.holderPrompt(
            screen = if (plan == ScreenExchange.HolderPlan.SYSTEM_DIALOG) org.desklink.mobile.plugins.permissions.Grant.ON else org.desklink.mobile.plugins.permissions.Grant.ASK,
            control = org.desklink.mobile.plugins.permissions.LocalPermissions.controlGrant(context, device.deviceId),
            wanted = true,
            hostCapable = org.desklink.mobile.plugins.mousereceiver.AccessibilityGate.available(context),
            controlMemory = ScreenExchange.Consent.control(device.deviceId),
        )
    }

    /** An explicit `request-control` meets the same answer as `wantControl`: grant `off`, or a "View only" still remembered. */
    private fun controlRefusedByPerson(): Boolean {
        val grant = org.desklink.mobile.plugins.permissions.LocalPermissions.controlGrant(context, device.deviceId)
        return ScreenExchange.controlDecision(true, grant, ScreenExchange.Consent.control(device.deviceId) != false, true, true) is ScreenExchange.ControlDecision.Deny
    }

    /** The session whose viewer wanted control with its view: decided once, when this phone's `screen-ready` goes out. */
    private var wantControlSession: String? = null

    /** The share whose viewer was told `accessibility_off`: answered again when the service comes up ([onAccessibilityConnected]). */
    private var accessibilityDeniedSession: String? = null

    /**
     * The Accessibility service just connected (the person turned it on, or it bound after the gate's wait): a viewer of the live
     * share that wanted control and was denied only for that gets its answer now, with no second ask.
     */
    fun onAccessibilityConnected() {
        remoteActionExecutor.execute {
            runCatching {
                synchronized(lock) {
                    val sid = accessibilityDeniedSession ?: return@synchronized
                    val s = remoteSession.snapshot()
                    if (s.remoteSessionId != sid || s.direction != WebRtcScreenDirection.PHONE_TO_DESKTOP ||
                        s.state != WebRtcRemoteSessionState.VIEWING || transport?.isCapturingScreen() != true
                    ) return@synchronized
                    val binding = activeBinding ?: return@synchronized
                    val attemptId = activeAttemptId ?: return@synchronized
                    val wire = activeWireBinding ?: return@synchronized
                    accessibilityDeniedSession = null
                    wantControlSession = sid
                    ScreenExchange.Consent.markControl(device.deviceId, true) // told "<peer> wants to control this phone", the person turned it on
                    pushControlAnswerLocked(binding, attemptId, wire, sid)
                    pushViewerState()
                }
            }.onFailure { Log.w(TAG, "Could not answer the control wanted once Accessibility came up (${it.javaClass.simpleName})") }
        }
    }

    /**
     * The control answer pushed right after `screen-ready` for a viewer that sent `request-view{wantControl}`
     * (`ScreenExchange.controlDecision`): control-granted, or view only with a `control-denied` reason. Caller holds `lock`.
     */
    private fun pushControlAnswerLocked(binding: SessionBinding, attemptId: String, wire: WebRtcWireBinding, remoteSessionId: String) {
        if (wantControlSession != remoteSessionId) return
        wantControlSession = null
        val grant = org.desklink.mobile.plugins.permissions.LocalPermissions.controlGrant(context, device.deviceId)
        val allowed = ScreenExchange.Consent.control(device.deviceId) == true
        var decision = ScreenExchange.controlDecision(true, grant, allowed, supported = true, hostCapable = true)
        // The combined prompt is only shown with Accessibility there, so with it off the person was never asked: say what is
        // missing (and tell them), not "not allowed". Turning the service on after that notice is the yes ([onAccessibilityConnected]).
        if (decision == ScreenExchange.ControlDecision.Deny(ScreenExchange.REASON_NOT_ALLOWED) &&
            grant == org.desklink.mobile.plugins.permissions.Grant.ASK && ScreenExchange.Consent.control(device.deviceId) == null &&
            !org.desklink.mobile.plugins.mousereceiver.AccessibilityGate.available(context)
        ) decision = ScreenExchange.ControlDecision.Deny(ScreenExchange.REASON_ACCESSIBILITY_OFF)
        // The service is only switched on for a share that really is to be controlled.
        if (decision == ScreenExchange.ControlDecision.Grant && org.desklink.mobile.plugins.mousereceiver.AccessibilityGate.acquire(context) == null) {
            decision = ScreenExchange.ControlDecision.Deny(ScreenExchange.REASON_ACCESSIBILITY_OFF)
        }
        when (decision) {
            ScreenExchange.ControlDecision.None -> Unit
            is ScreenExchange.ControlDecision.Deny -> {
                if (decision.reason == ScreenExchange.REASON_ACCESSIBILITY_OFF) {
                    accessibilityDeniedSession = remoteSessionId
                    org.desklink.mobile.plugins.mousereceiver.AccessibilitySetupActivity.tellControlWanted(context, device.deviceId, remoteSessionId, device.name)
                }
                sendRemoteSessionControlLocked(
                    binding, attemptId,
                    remoteSession.makeMessage(WebRtcRemoteSessionControlKind.CONTROL_DENIED, attemptId, wire, remoteSessionId = remoteSessionId, reason = decision.reason),
                )
            }
            ScreenExchange.ControlDecision.Grant -> {
                accessibilityDeniedSession = null
                remoteSession.grantPeerControl(remoteSessionId, wire)
                sendRemoteSessionControlLocked(
                    binding, attemptId,
                    remoteSession.makeMessage(WebRtcRemoteSessionControlKind.CONTROL_GRANTED, attemptId, wire, remoteSessionId = remoteSessionId),
                )
                transport?.setScreenControlled(true)
                updateRemoteHeartbeatLocked(binding, attemptId)
            }
        }
    }

    private fun snapshotOfferedHere(message: WebRtcRemoteSessionControlMessage) =
        remoteSession.peekAnswersOffer(message.remoteSessionId, message.direction, anyId = message.neutral)

    /**
     * A request or offer from a phone or tablet (never a desktop: those keep their old path). Returns true when it is answered
     * here and must not reach the controller. A request for this screen is checked against this device's per-peer `screen`
     * grant and the one-video-session rule; an offer is only a report, shown to the person.
     */
    private fun handleNeutralScreenRequestLocked(
        binding: SessionBinding,
        attemptId: String,
        wire: WebRtcWireBinding,
        message: WebRtcRemoteSessionControlMessage,
    ): Boolean {
        fun deny(reason: String): Boolean {
            message.validate(wire, attemptId, System.currentTimeMillis())
            sendRemoteSessionControlLocked(
                binding, attemptId,
                remoteSession.makeMessage(WebRtcRemoteSessionControlKind.VIEW_DENIED, attemptId, wire, remoteSessionId = message.remoteSessionId, reason = reason),
            )
            return true
        }
        val snapshot = remoteSession.snapshot()
        when (message.kind) {
            WebRtcRemoteSessionControlKind.OFFER_VIEW -> {
                if (ScreenExchange.busy(true, snapshot, message.remoteSessionId, WebRtcScreenDirection.DESKTOP_TO_PHONE)) return deny(ScreenExchange.REASON_BUSY)
                message.validate(wire, attemptId, System.currentTimeMillis())
                device.getPlugin(ScreenControlPlugin::class.java)?.onScreenOffered(device.name)
                publish("ScreenOffered", message.remoteSessionId)
                return true
            }
            WebRtcRemoteSessionControlKind.REQUEST_VIEW -> {
                // "Show me yours" is the only request; a request for the sender's own screen is not a thing.
                if (message.direction != WebRtcScreenDirection.PHONE_TO_DESKTOP) return deny("not_supported")
                if (ScreenExchange.busy(true, snapshot, message.remoteSessionId, WebRtcScreenDirection.PHONE_TO_DESKTOP)) return deny(ScreenExchange.REASON_BUSY)
                if (holderPlanFor(true, snapshotOfferedHere(message)) == ScreenExchange.HolderPlan.DENY) return deny(ScreenExchange.REASON_NOT_ALLOWED)
                return false
            }
            else -> return false
        }
    }

    /** A denial for want of the session password. A password that was refused is never offered
     * again, since each one counts as a guess. */
    private fun passwordDenial(reason: String?): SessionPasswordDenial? =
        SessionPassword.denial(reason)?.also { denial ->
            if (denial != SessionPasswordDenial.Required) sessionPassword.set(null)
        }

    /** Keeps an otherwise idle locally owned control lease alive. A peer
     * replacement, pause, release, or takeover cancels this single scheduled
     * task, so stale sessions never continue emitting control traffic. */
    private fun updateRemoteHeartbeatLocked(binding: SessionBinding, attemptId: String) {
        val wire = activeWireBinding ?: run {
            cancelRemoteHeartbeatLocked()
            return
        }
        if (!remoteSession.hasLocalControlLease(wire.generation)) {
            cancelRemoteHeartbeatLocked()
            return
        }
        // A heartbeat already running for this attempt is left alone. It was
        // restarted on every control message, and the first beat comes a full
        // interval after a start: the desktop's own heartbeat (same 10 s),
        // screen switches and focus reports kept resetting it before it ever
        // fired, so the 30 s lease was never renewed and control silently
        // stopped half a minute in.
        if (remoteHeartbeat?.isDone == false && remoteHeartbeatFor == binding to attemptId) return
        cancelRemoteHeartbeatLocked()
        remoteHeartbeatFor = binding to attemptId
        val epoch = remoteHeartbeatEpoch
        remoteHeartbeat = recoveryExecutor.scheduleAtFixedRate({
            synchronized(lock) {
                if (
                    epoch != remoteHeartbeatEpoch || closed || activeBinding != binding || activeAttemptId != attemptId ||
                    !sessions.isCurrent(binding) || transport?.isReadyForPackets() != true
                ) {
                    if (epoch == remoteHeartbeatEpoch) cancelRemoteHeartbeatLocked()
                    return@synchronized
                }
                val heartbeat = remoteSession.makeLocalHeartbeat(attemptId, wire) ?: run {
                    cancelRemoteHeartbeatLocked()
                    remoteSession.dropExpiredLease()
                    // The lease is gone (expired or ended): say so, so the
                    // screen stops claiming control and asks for it again,
                    // instead of every gesture being refused in silence.
                    device.getPlugin(ScreenControlPlugin::class.java)?.onRemoteControlStopped()
                    return@synchronized
                }
                runCatching { sendRemoteSessionControlLocked(binding, attemptId, heartbeat) }
                    .onFailure {
                        cancelRemoteHeartbeatLocked()
                        publish("RemoteSessionFailed", it.message)
                    }
            }
        }, REMOTE_HEARTBEAT_SECONDS, REMOTE_HEARTBEAT_SECONDS, TimeUnit.SECONDS)
    }

    /**
     * Probes the desktop over the data channel after [PEER_PROBE_AFTER_MS] of
     * inbound silence and declares the peer dead after [PEER_DEAD_AFTER_MS].
     * A dead peer is usually a restarted desktop process: without this the
     * phone kept a feature-ready transport to nothing until ICE consent
     * freshness gave up ~25 s later, and every feature sent meanwhile was lost.
     */
    private fun startLivenessLocked(binding: SessionBinding, attemptId: String) {
        cancelLivenessLocked()
        peerLiveness.start(SystemClock.elapsedRealtime())
        var ticks = 0
        liveness = recoveryExecutor.scheduleWithFixedDelay({
            // The ICE path can move (LAN → TURN): LOCAL/AWAY follow it every 10 s.
            if (++ticks % 10 == 0) device.requestConnectionStats { }
            val dead = synchronized(lock) {
                val active = transport
                if (closed || activeAttemptId != attemptId || !sessions.isCurrent(binding) ||
                    active?.isReadyForPackets() != true
                ) {
                    return@synchronized false
                }
                when (peerLiveness.tick(SystemClock.elapsedRealtime())) {
                    PeerLiveness.Verdict.DEAD -> return@synchronized true
                    PeerLiveness.Verdict.PROBE -> active.sendPacket(
                        org.desklink.mobile.heartbeatPacket(
                            reply = false,
                            interactive = context.getSystemService(android.os.PowerManager::class.java)?.isInteractive ?: true,
                        ),
                        object : TransportCallback {
                            override fun onSuccess() = Unit
                            override fun onFailure(error: TransportError) {
                                Log.d(TAG, "WebRTC heartbeat failed: ${error.message}")
                            }
                        },
                    )
                    PeerLiveness.Verdict.OK -> Unit
                }
                false
            }
            if (dead) {
                scheduleRecovery(
                    binding,
                    attemptId,
                    "WebRTC peer silent for ${PEER_DEAD_AFTER_MS / 1000}s on every data channel",
                    notifyPeer = false,
                )
            }
        }, 1, 1, TimeUnit.SECONDS)
    }

    /** A probe is out and nothing came back (CONNECTION-3). */
    fun isPeerQuiet(): Boolean = peerLiveness.quiet

    @Volatile private var preflightFailedAt = 0L

    /**
     * A person's tap on a link silent for more than [PREFLIGHT_QUIET_MS] (AV2): ask, and wait at most [PREFLIGHT_WAIT_MS] for any
     * inbound packet. False: nothing came, so the tap is refused ("Can't reach") rather than written into a dead channel; remembered
     * [PREFLIGHT_QUIET_MS] so the worker is not held twice. Off the main thread.
     */
    fun preflight(): Boolean {
        val start = SystemClock.elapsedRealtime()
        if (peerLiveness.silentFor(start) <= PREFLIGHT_QUIET_MS) return true
        if (start - preflightFailedAt < PREFLIGHT_QUIET_MS) return false
        val active = synchronized(lock) { transport?.takeIf { it.isReadyForPackets() } } ?: return true
        active.sendPacket(
            org.desklink.mobile.heartbeatPacket(
                reply = false,
                interactive = context.getSystemService(android.os.PowerManager::class.java)?.isInteractive ?: true,
            ),
            object : TransportCallback {
                override fun onSuccess() = Unit
                override fun onFailure(error: TransportError) = Unit
            },
        )
        while (SystemClock.elapsedRealtime() - start < PREFLIGHT_WAIT_MS) {
            if (peerLiveness.heardSince(start)) return true
            try { Thread.sleep(25) } catch (_: InterruptedException) { Thread.currentThread().interrupt(); break }
        }
        preflightFailedAt = SystemClock.elapsedRealtime()
        return false
    }

    private fun cancelLivenessLocked() {
        liveness?.cancel(false)
        liveness = null
    }

    /** Which binding and attempt the running heartbeat belongs to. */
    private var remoteHeartbeatFor: Pair<SessionBinding, String>? = null

    private fun cancelRemoteHeartbeatLocked() {
        remoteHeartbeatFor = null
        remoteHeartbeatEpoch += 1
        remoteHeartbeat?.cancel(false)
        remoteHeartbeat = null
    }

    /**
     * Sends one terminal message. Never throws: an unavailable transport is reported through
     * [callback], which is how the client learns the link is down.
     */
    fun sendTerminalMessage(messageType: String, payload: ByteArray, callback: TransportCallback) {
        val active = synchronized(lock) { transport?.takeIf { it.isReadyForPackets() } }
        if (active == null) {
            callback.onFailure(TransportError(TransportErrorCode.CLOSED, "WebRTC terminal transport is not ready"))
            return
        }
        // Outside `lock`: the send is a native call.
        active.sendEnvelope(WebRtcChannel.TERMINAL, messageType, payload, System.currentTimeMillis(), callback)
    }

    /**
     * Routes one `desklink.terminal.*` envelope to [terminal]. Called on the peer event thread
     * after the envelope was bound to the wire. Replay protection covers control messages only:
     * chunks are offset-tracked by the client, so a replayed one is trimmed, and the desktop
     * skips the cache for them as well.
     */
    private fun handleTerminalEnvelope(
        binding: SessionBinding,
        attemptId: String,
        wire: WebRtcWireBinding,
        envelope: WebRtcEnvelope,
    ) {
        require(envelope.channel == WebRtcChannel.TERMINAL.label) {
            "DeskLink terminal message arrived on the wrong channel"
        }
        require(currentTransport(binding, attemptId).handoverState().featuresAllowed) {
            "DeskLink WebRTC feature handover is incomplete"
        }
        val payload = envelope.validate(wire.peerDeviceId, wire.sessionId, wire.generation)
        when (envelope.messageType) {
            TerminalProtocol.CONTROL_MESSAGE_TYPE -> {
                acceptEnvelopeId(attemptId, envelope.messageId)
                terminal.onControl(wire, payload)
            }
            TerminalProtocol.CHUNK_MESSAGE_TYPE -> terminal.onChunk(wire, payload)
            else -> throw IllegalArgumentException("Unsupported DeskLink terminal message type")
        }
    }

    private fun terminalLinkEvent(action: () -> Unit) {
        try {
            terminalLink.execute(action)
        } catch (_: RejectedExecutionException) {
            // Closed: the client is being shut down with the coordinator.
        }
    }

    /** The file engines' view of the connection: control messages as envelopes, frames raw. */
    private inner class CoordinatorFileLink : FileLink {
        private fun ready(): WebRtcTransport = synchronized(lock) { transport?.takeIf { it.isReadyForPackets() } }
            // CLOSED, so the transfer pauses and resumes on the next connection instead of failing.
            ?: throw org.desklink.mobile.transport.TransportError(
                org.desklink.mobile.transport.TransportErrorCode.CLOSED,
                "WebRTC file transport is not ready",
            )

        override fun sendControl(control: WebRtcFileControl) {
            val completion = CompletableFuture<Unit>()
            ready().sendEnvelope(
                WebRtcChannel.FILE_CONTROL,
                WebRtcFileControl.CONTROL_MESSAGE_TYPE,
                control.toJson().toString().toByteArray(Charsets.UTF_8),
                System.currentTimeMillis(),
                object : org.desklink.mobile.transport.TransportCallback {
                    override fun onSuccess() {
                        completion.complete(Unit)
                    }

                    override fun onFailure(error: org.desklink.mobile.transport.TransportError) {
                        completion.completeExceptionally(error)
                    }
                },
            )
            try {
                completion.get(10, TimeUnit.SECONDS)
            } catch (error: java.util.concurrent.ExecutionException) {
                throw error.cause ?: error // the TransportError itself, not "ExecutionException: …"
            }
        }

        override fun sendFrame(message: ByteArray) = ready().sendFileFrame(message)

        override fun bufferedAmount(): Long = synchronized(lock) { transport }?.fileBufferedAmount() ?: 0L
    }

    private fun controlMessage(
        kind: WebRtcHandoverControlKind,
        attemptId: String,
        nonce: String? = null,
        peerNonce: String? = null,
        timestamp: Long = System.currentTimeMillis(),
        signatureBase64: String? = null,
        incomingCapabilities: List<String> = emptyList(),
        outgoingCapabilities: List<String> = emptyList(),
    ): WebRtcHandoverControlMessage {
        val wire = requireNotNull(activeWireBinding)
        return WebRtcHandoverControlMessage(
            handoverVersion = WebRtcHandoverControlMessage.VERSION,
            kind = kind,
            sessionAttemptId = attemptId,
            deviceId = DeviceHelper.getDeviceId(context),
            sessionId = wire.sessionId,
            connectionGeneration = wire.generation,
            nonce = nonce,
            peerNonce = peerNonce,
            timestamp = timestamp,
            signatureBase64 = signatureBase64,
            incomingCapabilities = incomingCapabilities,
            outgoingCapabilities = outgoingCapabilities,
        )
    }

    private fun buildAuthenticationTranscript(
        attemptId: String,
        wire: WebRtcWireBinding,
        timestamp: Long,
    ): WebRtcAuthenticationTranscript {
        val offer = requireNotNull(handover.offerSdp) { "WebRTC authentication is missing the offer SDP" }
        val answer = requireNotNull(handover.answerSdp) { "WebRTC authentication is missing the answer SDP" }
        val localNonce = requireNotNull(handover.localNonce) { "WebRTC authentication is missing the local nonce" }
        val remoteNonce = requireNotNull(handover.remoteNonce) { "WebRTC authentication is missing the peer nonce" }
        val localDeviceId = DeviceHelper.getDeviceId(context)
        val localIsInitiator = localDeviceId < device.deviceId
        return WebRtcAuthenticationTranscript(
            sessionAttemptId = attemptId,
            initiatorDeviceId = if (localIsInitiator) localDeviceId else device.deviceId,
            responderDeviceId = if (localIsInitiator) device.deviceId else localDeviceId,
            sessionId = wire.sessionId,
            connectionGeneration = wire.generation,
            initiatorNonce = if (localIsInitiator) localNonce else remoteNonce,
            responderNonce = if (localIsInitiator) remoteNonce else localNonce,
            offerSha256 = sha256Hex(offer),
            answerSha256 = sha256Hex(answer),
            initiatorDtlsFingerprint = dtlsFingerprint(offer),
            responderDtlsFingerprint = dtlsFingerprint(answer),
            protocolVersion = 1,
            timestamp = timestamp,
        )
    }

    /**
     * The peer's handover lists may claim less than its authenticated identity (an older or newer
     * build), never more. What it confirms is then the intersection used for every feature send
     * and receive with it ([WebRtcFeatureProfile.peerAccepts] / [WebRtcFeatureProfile.peerSends]).
     */
    private fun verifyRemoteCapabilities(message: WebRtcHandoverControlMessage) {
        require(WebRtcFeatureProfile.handoverListIsConsistent(message.incomingCapabilities, device.deviceInfo.incomingCapabilities)) {
            "WebRTC incoming capabilities claim more than the authenticated device identity"
        }
        require(WebRtcFeatureProfile.handoverListIsConsistent(message.outgoingCapabilities, device.deviceInfo.outgoingCapabilities)) {
            "WebRTC outgoing capabilities claim more than the authenticated device identity"
        }
        WebRtcFeatureProfile.recordPeer(device.deviceId, message.incomingCapabilities, message.outgoingCapabilities)
    }

    private fun sha256Hex(value: String): String = MessageDigest.getInstance("SHA-256")
        .digest(value.toByteArray(Charsets.UTF_8))
        .joinToString("") { "%02x".format(it) }

    private fun dtlsFingerprint(sdp: String): String = sdp.lineSequence()
        .map(String::trim)
        .firstOrNull { it.startsWith("a=fingerprint:sha-256 ") }
        ?.removePrefix("a=fingerprint:sha-256 ")
        ?.takeIf(String::isNotEmpty)
        ?: error("WebRTC SDP has no SHA-256 DTLS fingerprint")

    private fun String?.required(label: String): String =
        requireNotNull(this?.takeIf { it.isNotEmpty() && it.length <= 256 }) {
            "WebRTC handover has no valid $label"
        }

    private fun WebRtcHandoverControlMessage.signature(): ByteArray {
        val encoded = requireNotNull(signatureBase64) { "WebRTC authentication signature is missing" }
        require(encoded.length <= 16 * 1024) { "WebRTC authentication signature is too large" }
        return Base64.getDecoder().decode(encoded)
    }

    private fun sendSignal(
        binding: SessionBinding,
        attemptId: String,
        type: SignalingMessageType,
        payload: JSONObject,
    ) {
        if (!sessions.isCurrent(binding)) return
        if (!device.hasBootstrapLink) {
            publish("WaitingForBootstrap", "Re-establishing local signaling")
            requestBootstrapReconnect()
            return
        }
        val message = WebRtcSignalingMessage(
            signalingVersion = 1,
            requestId = UUID.randomUUID().toString(),
            sessionAttemptId = attemptId,
            fromDeviceId = DeviceHelper.getDeviceId(context),
            toDeviceId = device.deviceId,
            timestamp = System.currentTimeMillis(),
            messageType = type,
            payload = payload,
            signature = "",
        ).sign(RsaHelper.getPrivateKey(context))
        Log.i(TAG, "${device.deviceId}: sending bootstrap ${type.name}")
        device.sendBootstrapPacket(message.toNetworkPacket(), object : Device.SendPacketStatusCallback() {
            override fun onSuccess() {
                Log.i(TAG, "${device.deviceId}: sent bootstrap ${type.name}")
            }
            override fun onFailure(e: Throwable) {
                publish("Failed", "Could not send WebRTC signaling: ${e.message}")
                requestBootstrapReconnect()
            }
        })
    }

    private fun startInitiatorLocked(binding: SessionBinding, iceServers: List<PeerConnection.IceServer>) {
        // This attempt is what a pending rung was for: a claim still held would leave this attempt's own failure without a retry.
        recovery.release()
        require(!closed) { "DeskLink WebRTC coordinator is closed" }
        val attemptId = UUID.randomUUID().toString()
        activeAttemptId = attemptId
        attemptStartedAt = SystemClock.elapsedRealtime()
        activeBinding = binding
        activeWireBinding = WebRtcWireBinding.fromAttempt(
            DeviceHelper.getDeviceId(context),
            device.deviceId,
            attemptId,
        )
        handover = HandoverRuntime()
        transport = createTransport(binding, attemptId, createLocalChannels = true, iceServers)
        publish("CreatingOffer", null)
        // Armed first: an offer that could not even start is retried by it too.
        armOfferWatchdogLocked(binding, attemptId)
        if (transport?.createOffer() != true) {
            publish("Failed", "Could not start WebRTC offer creation")
        }
    }

    /** A scheduled recovery that will not start an attempt: the heartbeat may start one again. */
    internal fun abandonPendingRecovery() {
        synchronized(lock) {
            if (activeAttemptId == null) {
                recoveryInProgress = false
                device.setWebRtcRecoveryPending(false)
            }
        }
    }

    private fun scheduleRecovery(
        binding: SessionBinding,
        attemptId: String,
        reason: String,
        notifyPeer: Boolean,
    ) {
        val delay = synchronized(lock) {
            if (closed || !sessions.isCurrent(binding) || activeAttemptId != attemptId) return
            // The claim first: without one nothing is scheduled here, so the attempt keeps its timers.
            val claimed = recovery.claimDelayMillis() ?: return
            cancelDisconnectedGraceLocked()
            cancelOfferWatchdogLocked()
            if (recovery.unavailable()) device.setWebRtcUnavailable(true)
            device.setWebRtcTransport(null)
            device.setWebRtcRecoveryPending(true)
            recoveryInProgress = true
            publish("Degraded", reason)
            claimed
        }
        recoveryExecutor.execute {
            if (notifyPeer && device.hasBootstrapLink) {
                runCatching {
                    sendSignal(binding, attemptId, SignalingMessageType.ICE_RESTART, JSONObject())
                }.onFailure { publish("Failed", "Could not request WebRTC recovery: ${it.message}") }
            } else if (!device.hasBootstrapLink) {
                requestBootstrapReconnect()
            }
            synchronized(lock) {
                if (activeAttemptId == attemptId) closeLocked()
            }
            if (DeviceHelper.getDeviceId(context) >= device.deviceId) {
                // The responder never schedules an initiation, so it has to
                // release the single-slot claim here -- the initiator's release
                // lives inside the scheduled block below, which this return
                // never reaches.
                //
                // Returning with the claim still held left `scheduled` true
                // forever, so every later claimDelayMillis() returned null and
                // scheduleRecovery bailed at its early return -- *after* having
                // already cancelled the disconnect grace and the offer
                // watchdog. The responder became a permanent no-op on failure,
                // holding a power lease, waiting for an offer that nothing
                // would ever prompt.
                recovery.release()
                // Nothing here will start an attempt: a flag left set kept `negotiationInFlight` true, so the
                // heartbeat never asked a desk whose ladder had run out to offer again.
                abandonPendingRecovery()
                publish("WaitingForRecoveryOffer", null)
                return@execute
            }
            pendingInitiation.schedule(Runnable {
                val current = sessions.currentBinding(device.deviceId)
                recovery.release()
                if (current == null || !sessions.isCurrent(current)) {
                    // Nothing will start: the flags set when this recovery was scheduled must not outlive it,
                    // or `negotiationInFlight` blocks every heartbeat start for good.
                    abandonPendingRecovery()
                    return@Runnable
                }
                if (synchronized(lock) { closed || activeAttemptId != null }) return@Runnable
                // Fetched before the lock: the relay's TURN grant may take 5 s.
                val iceServers = runCatching { iceServersForPath() }
                synchronized(lock) {
                    if (closed || activeAttemptId != null) return@synchronized
                    runCatching { startInitiatorLocked(current, iceServers.getOrThrow()) }
                        .onFailure { error ->
                            // Not scheduleRecovery(attemptId): that attempt is gone, so it returned at
                            // once and left a half-started attempt holding the slot. Cleared instead,
                            // with nothing pending, the next LAN heartbeat starts over.
                            publish("Failed", error.message)
                            closeLocked()
                            recoveryInProgress = false
                        }
                }
            }, delay)
        }
    }

    /**
     * `DISCONNECTED` is transient in WebRTC and often appears briefly while
     * Android turns the display off or switches Wi-Fi power state. Do not tear
     * down a viable peer on that first callback; wait for it to recover before
     * starting the bounded rebuild path used for a real failure.
     */
    private fun scheduleDisconnectedGrace(
        binding: SessionBinding,
        attemptId: String,
        reason: String,
    ) {
        val scheduled = synchronized(lock) {
            if (closed || !sessions.isCurrent(binding) || activeAttemptId != attemptId) {
                return@synchronized false
            }
            if (disconnectedGraceAttemptId == attemptId) {
                return@synchronized false
            }
            disconnectedGraceAttemptId = attemptId
            device.setWebRtcRecoveryPending(true)
            // A rebuild may still be coming, so the session must be retained
            // for the whole grace window.
            //
            // Without this the window protected nothing. ICE DISCONNECTED has
            // already forced TransportState.FAILED, so isReadyForPackets() is
            // false throughout -- and shouldRetainSessionAfterBootstrapLoss()
            // is `recoveryInProgress || (binding current && transport ready)`.
            // Both halves false meant that if the LAN socket dropped in the
            // same Wi-Fi blip, the coordinator and its peer were destroyed 12
            // seconds before the grace timer this function exists to arm would
            // ever have fired.
            recoveryInProgress = true
            disconnectedGrace = recoveryExecutor.schedule({
                val recover = synchronized(lock) {
                    if (
                        closed ||
                        !sessions.isCurrent(binding) ||
                        activeAttemptId != attemptId ||
                        disconnectedGraceAttemptId != attemptId
                    ) {
                        false
                    } else {
                        disconnectedGrace = null
                        disconnectedGraceAttemptId = null
                        true
                    }
                }
                if (recover) {
                    scheduleRecovery(binding, attemptId, reason, notifyPeer = true)
                }
            }, TRANSIENT_DISCONNECT_GRACE_MILLIS, TimeUnit.MILLISECONDS)
            true
        }
        if (scheduled) {
            publish(
                "Degraded",
                "Waiting briefly for the WebRTC peer to recover before rebuilding it",
            )
        }
    }

    private fun cancelDisconnectedGraceLocked() {
        disconnectedGrace?.cancel(false)
        disconnectedGrace = null
        disconnectedGraceAttemptId = null
    }

    private fun requestBootstrapReconnect() {
        (context.applicationContext as? org.desklink.mobile.DeskLinkApplication)
            ?.requestBootstrapReconnect()
    }

    /**
     * See [selectIceServers]. The relay grant is requested only for a peer
     * bootstrapped through the relay with "Use TURN" on (docs/RELAY.md §5).
     * Blocks up to 5 s for the grant: never call it under [lock] or on the main thread.
     */
    private fun iceServersForPath(): List<PeerConnection.IceServer> {
        val preferences = PreferenceManager.getDefaultSharedPreferences(context)
        val useTurn = RelaySettings.useTurn()
        val lan = device.hasLanLink
        return selectIceServers(
            hasLanLink = lan,
            useTurn = useTurn,
            configuredStun = configuredIceServers(
                preferences.getString(DeviceHelper.KEY_WEBRTC_STUN_SERVERS_PREFERENCE, "").orEmpty(),
                setOf("stun", "stuns"),
            ),
            // TURN is the relay's, never user-configured (no row sets one; a stored value is ignored).
            configuredTurn = emptyList(),
            granted = if (lan || !useTurn) emptyList()
                else RelayLinkProvider.instance?.iceServersFor(device.deviceId).orEmpty(),
        ).map(IceServerSpec::toIceServer)
    }

    private fun configuredIceServers(value: String, schemes: Set<String>): List<IceServerSpec> =
        parseServerList(value, schemes).map { raw ->
            val uri = URI(raw)
            val endpoint = buildString {
                append(uri.scheme).append(':').append(uri.host)
                if (uri.port >= 0) append(':').append(uri.port)
                if (!uri.query.isNullOrEmpty()) append('?').append(uri.query)
            }
            val credentials = uri.userInfo?.split(':', limit = 2)
            IceServerSpec(listOf(endpoint), credentials?.first(), credentials?.getOrNull(1))
        }

    private fun parseServerList(value: String, schemes: Set<String>): List<String> = value
        .split(',', '\n')
        .map(String::trim)
        .filter(String::isNotEmpty)
        .also { require(it.size <= 8) { "At most eight ICE servers may be configured" } }
        .onEach { raw ->
            val uri = URI(raw)
            require(uri.scheme in schemes && !uri.host.isNullOrEmpty()) {
                "Unsupported ICE server URI: $raw"
            }
        }

    private fun currentTransport(binding: SessionBinding, attemptId: String): WebRtcTransport = synchronized(lock) {
        require(sessions.isCurrent(binding)) { "Stale DeskLink session" }
        require(activeAttemptId == attemptId && activeBinding?.let(sessions::isCurrent) == true) {
            "Stale WebRTC negotiation"
        }
        requireNotNull(transport) { "No active WebRTC peer connection" }
    }

    /** A lease over this phone's input is granted only while its screen is shared (not when it is viewing the desk, nor before the share started). */
    internal fun mayGrantControl(direction: WebRtcScreenDirection?, capturing: Boolean): Boolean =
        direction == WebRtcScreenDirection.PHONE_TO_DESKTOP && capturing

    /** A drag the desk was holding is let go (the session ended, paused or dropped). */
    /**
     * [controlEnded] false: a message that merely was not control (a view request, a grant) let go of nothing and must not start the
     * accessibility gate's switch-off clock: it switched the person's service off a second after every `request-view`, and the
     * control asked for next had to switch it on again and wait for it to bind (a failure there is `control-denied accessibility_off`).
     */
    private fun releaseHeldInput(controlEnded: Boolean = true) = runCatching {
        MouseReceiverService.releaseHeld()
        if (controlEnded) org.desklink.mobile.plugins.mousereceiver.AccessibilityGate.sessionEnded(context)
    }

    private fun closeLocked(reloadPlugins: Boolean = true) {
        unwatchDisplay()
        cancelLivenessLocked()
        cancelAnswerWatchdogLocked()
        featureReadyWatchdog?.cancel(false)
        featureReadyWatchdog = null
        cancelDisconnectedGraceLocked()
        cancelRemoteHeartbeatLocked()
        cancelOfferWatchdogLocked()
        // The file manager's methods hold the manager's monitor and call back
        // into this coordinator for `lock`; closing it here, *under* `lock`, is
        // the other half of that lock-order cycle. The cleanup thread does it.
        transportCleanup.execute { fileTransfers.close("WebRTC session closed") }
        // The peer is going away, so its remote session is over: a stale
        // controller would leave the UI "enabled" and every gesture failing.
        val remote = remoteSession.snapshot()
        val hadRemoteSession = remote.remoteSessionId != null
        if (resumesAfterLinkLoss(remote.direction, remote.state)) {
            resumeScreen.set(true)
        }
        // Controlled when the link went: the kept share carries on as it was. The yes is timed from the tap, so a share older than
        // that window came back as view only, with nobody asked.
        if (keepsControl(remote.direction, remote.state)) ScreenExchange.Consent.markControl(device.deviceId, true)
        releaseHeldInput(); remoteSession.stop()
        endAudioWithPeerLocked()
        // This phone's screen was being shared: the capture waits for the next connection instead of ending with this one.
        transport?.detachScreenCapture()?.let { ParkedScreen.park(context, device.deviceId, it) }
        ParkedScreen.linkLost(device.deviceId)
        val shareKept = ParkedScreen.holds(device.deviceId)
        // Not left to the plugin below: it may be unloaded already, and the sharing notice would stay up with nothing shared.
        if (shareKept) PhoneScreenCaptureService.refreshNotice(context) else if (transport != null) PhoneScreenCaptureService.endFor(context, device.deviceId)
        device.getPlugin(ScreenControlPlugin::class.java)?.let { screen ->
            screen.clearRemoteVideoTrack()
            if (transport != null) screen.onCapturePeerClosed(kept = shareKept)
            if (hadRemoteSession) {
                screen.onRemoteSessionEnded(context.getString(R.string.remote_screen_interrupted))
            }
        }
        // A question the computer asked over the link that just went is dropped.
        org.desklink.mobile.plugins.audio.PhoneAudio.withdrawn(context, device.deviceId)
        org.desklink.mobile.plugins.capture.PhoneCapture.withdrawn(context, device.deviceId)
        val previousTransport = transport
        activeWireBinding?.let { closing -> terminalLinkEvent { terminal.onLinkLost(closing) } }
        transport = null
        activeAttemptId = null
        activeBinding = null
        activeWireBinding = null
        handover = HandoverRuntime()
        device.setWebRtcTransport(null, reloadPlugins)
        // DataChannel/PeerConnection disposal can wait for native callbacks
        // that re-enter this coordinator. Never perform it under `lock`.
        previousTransport?.let { previous ->
            transportCleanup.execute {
                previous.close(org.desklink.mobile.transport.DisconnectReason.REPLACED)
            }
        }
    }

    /** Arms one timeout for the local offer operation. Native WebRTC is
     * asynchronous and can otherwise leave the UI permanently at
     * "CreatingOffer" without producing a callback. */
    private fun armOfferWatchdogLocked(binding: SessionBinding, attemptId: String) {
        cancelOfferWatchdogLocked()
        offerWatchdog = recoveryExecutor.schedule({
            val timedOut = synchronized(lock) {
                if (
                    closed ||
                    !sessions.isCurrent(binding) ||
                    activeBinding != binding ||
                    activeAttemptId != attemptId ||
                    transport?.offerOperationState() == OfferOperationState.COMPLETED
                ) {
                    false
                } else {
                    offerWatchdog = null
                    true
                }
            }
            if (timedOut) {
                Log.w(TAG, "WebRTC offer creation timed out")
                publish("Failed", "Timed out while creating the WebRTC offer")
                scheduleRecovery(
                    binding,
                    attemptId,
                    "Timed out while creating the WebRTC offer",
                    notifyPeer = false,
                )
            }
        }, OFFER_CREATION_TIMEOUT_MILLIS, TimeUnit.MILLISECONDS)
    }

    /**
     * Re-offers when the desktop never answers. Nothing else noticed: with no
     * remote description ICE never starts, so no FAILED callback arrives, and
     * the phone waited for a heartbeat-driven restart up to 20 s later.
     */
    private fun armAnswerWatchdogLocked(binding: SessionBinding, attemptId: String) {
        cancelAnswerWatchdogLocked()
        answerWatchdog = recoveryExecutor.schedule({
            val unanswered = synchronized(lock) {
                answerWatchdog = null
                !closed && activeAttemptId == attemptId && sessions.isCurrent(binding) &&
                    handover.answerSdp == null
            }
            if (unanswered) {
                scheduleRecovery(binding, attemptId, "No answer to the WebRTC offer", notifyPeer = false)
            }
        }, ANSWER_TIMEOUT_MS, TimeUnit.MILLISECONDS)
    }

    /** A negotiation not feature-ready [FEATURE_READY_TIMEOUT_MS] after the answer is rebuilt, through the ladder. */
    private fun armFeatureReadyWatchdogLocked(binding: SessionBinding, attemptId: String) {
        featureReadyWatchdog?.cancel(false)
        val limit = featureReadyTimeoutMs(away = device.relayLink != null && !device.hasLanLink)
        featureReadyWatchdog = recoveryExecutor.schedule({
            val stalled = synchronized(lock) {
                featureReadyWatchdog = null
                !closed && activeAttemptId == attemptId && sessions.isCurrent(binding) &&
                    transport?.isReadyForPackets() != true
            }
            if (stalled) {
                scheduleRecovery(binding, attemptId, "Not feature-ready ${limit / 1000} s after the answer", notifyPeer = false)
            }
        }, limit, TimeUnit.MILLISECONDS)
    }

    private fun cancelAnswerWatchdogLocked() {
        answerWatchdog?.cancel(false)
        answerWatchdog = null
    }

    private fun cancelOfferWatchdogLocked() {
        offerWatchdog?.cancel(false)
        offerWatchdog = null
    }

    private fun acceptRequestId(requestId: String) = synchronized(seenRequestIds) {
        require(seenRequestIds.add(requestId)) { "Replayed WebRTC signaling request" }
        while (seenRequestIds.size > MAX_SEEN_REQUESTS) {
            seenRequestIds.iterator().run { next(); remove() }
        }
    }

    /**
     * Records a data-channel envelope ID, rejecting a repeat.
     *
     * The attempt ID is part of the key rather than a scalar the cache is reset
     * on. Two transports are briefly alive during a peer replacement — the old
     * peer's callbacks are not stopped synchronously — so a single "current
     * attempt" field was flipped back and forth by interleaved envelopes and
     * cleared the whole set on nearly every message. That defeated replay
     * protection precisely during the window it exists to cover.
     *
     * `LinkedHashSet` eviction is oldest-first, so a recently seen ID is never
     * dropped ahead of an old one.
     */
    private val inboundDrops = DropLog(TAG)

    /**
     * What an authenticated feature packet gets: the input rules (glide, the screen lease), then its
     * plugin. A packet that is merely not allowed now is dropped (one rate-limited log line, a count) and never ends the link;
     * only a protocol violation does ([publish] "Failed"). Internal so a test drives the real path without a peer.
     */
    internal fun deliverFeaturePacket(packet: NetworkPacket, wire: WebRtcWireBinding) {
        runCatching {
            val glide = org.desklink.mobile.plugins.inputdevicesreceiver.Glide
            if (
                packet.type == DeskLinkProtocol.PACKET_TYPE_MOUSEPAD_REQUEST &&
                glide.isGliding(device.deviceId) && glide.allowed(context, device.deviceId)
            ) {
                // F4 glide (G5): the person's per-desk "Let <desk> control this phone" is the
                // consent while the desk's pointer is here; no screen lease.
                if (!glide.accepts(device.deviceId, packet.getStringOrNull("key"))) return@runCatching
            } else if (packet.type == DeskLinkProtocol.PACKET_TYPE_MOUSEPAD_REQUEST) {
                remoteSession.verifyInboundInput(packet, wire)
            }
            // A plugin that cannot take a packet is its own problem: it never ends the link.
            runCatching { device.onWebRtcPacketReceived(packet) }
                .onFailure { Log.w(TAG, "A feature could not take ${packet.type} (${it.javaClass.simpleName})") }
        }.onFailure { error ->
            if (error is InboundNotAllowed) {
                inboundDrops.dropped(error.message ?: "not allowed")
            } else {
                Log.w(TAG, "Rejected WebRTC feature packet", error)
                publish("Failed", error.message)
            }
        }
    }


    private fun acceptEnvelopeId(attemptId: String, messageId: String) =
        synchronized(seenEnvelopeIds) {
            require(messageId.isNotEmpty()) { "WebRTC envelope has no message ID" }
            require(seenEnvelopeIds.add("$attemptId|$messageId")) { "Replayed WebRTC envelope" }
            while (seenEnvelopeIds.size > MAX_SEEN_REQUESTS) {
                seenEnvelopeIds.iterator().run { next(); remove() }
            }
        }

    // Paired features have no LAN fallback. Disabling WebRTC would therefore
    // disable the product while discovery still appeared connected.
    private fun isEnabled(): Boolean = true

    private fun remoteAcceptsSignal(): Boolean = device.deviceInfo.incomingCapabilities
        ?.contains(DeskLinkProtocol.PACKET_TYPE_WEBRTC_SIGNAL_V1) == true

    private fun publish(state: String, detail: String?) {
        Log.i(TAG, "${device.deviceId}: $state${detail?.let { " ($it)" } ?: ""}")
        onStateChanged(state, detail)
        org.desklink.mobile.ui.surfaces.HomePulse.poke()
    }

    private fun requiredString(payload: JSONObject, key: String, maximum: Int): String {
        val value = payload.getString(key)
        require(value.isNotEmpty() && value.toByteArray(Charsets.UTF_8).size <= maximum) {
            "Invalid WebRTC signaling $key"
        }
        return value
    }

    companion object {
        private const val TAG = "DeskLink/WebRTC"
        /** A1/A2: what this phone's audio track carries (the module's input: 48 kHz mono). */
        private const val AUDIO_SAMPLE_RATE = 48_000
        private const val AUDIO_CHANNELS = 1
        /** The view of the desk is asked for again on the next feature-ready when the link was lost in this state. */
        internal fun resumesAfterLinkLoss(direction: WebRtcScreenDirection?, state: WebRtcRemoteSessionState): Boolean =
            direction == WebRtcScreenDirection.DESKTOP_TO_PHONE && state in RESUMABLE_REMOTE_STATES

        /** This phone was being controlled when the link went: the share kept for the computer keeps that too. */
        internal fun keepsControl(direction: WebRtcScreenDirection?, state: WebRtcRemoteSessionState): Boolean =
            direction == WebRtcScreenDirection.PHONE_TO_DESKTOP && state == WebRtcRemoteSessionState.CONTROLLING

        /** A view request that failed is asked for again when the link returns only if there was no usable link to send it on. */
        internal fun resumesAfterViewFailure(notReadyError: Boolean, linkReady: Boolean): Boolean = notReadyError && !linkReady

        private val RESUMABLE_REMOTE_STATES = setOf(
            // Asked and not answered when the link went: the request went with it.
            WebRtcRemoteSessionState.REQUESTING_VIEW,
            WebRtcRemoteSessionState.VIEWING,
            WebRtcRemoteSessionState.REQUESTING_CONTROL,
            WebRtcRemoteSessionState.CONTROLLING,
            WebRtcRemoteSessionState.PAUSED_LOCKED,
            WebRtcRemoteSessionState.RECONNECTING,
        )
        private const val TERMINAL_MESSAGE_PREFIX = "desklink.terminal."
        private const val MAX_SDP_BYTES = 256 * 1024
        private const val MAX_CANDIDATE_BYTES = 16 * 1024
        private const val MAX_SEEN_REQUESTS = 4096
        internal const val TRANSIENT_DISCONNECT_GRACE_MILLIS = 12_000L
        private const val OFFER_CREATION_TIMEOUT_MILLIS = 10_000L
        private const val REMOTE_HEARTBEAT_SECONDS = 10L

        /** A reset event (wake, network change) brings a waiting recovery attempt forward to this. */
        private const val RESET_EXPEDITE_MS = 250L
        /** AV2: a tap on a link silent longer than this asks first; it waits at most PREFLIGHT_WAIT_MS (the desk's numbers). */
        const val PREFLIGHT_QUIET_MS = 2_000L
        const val PREFLIGHT_WAIT_MS = 1_500L
        const val PEER_PROBE_AFTER_MS = 5_000L
        const val SCREEN_ON_PROBE_MS = 3_000L
        const val PEER_DEAD_AFTER_MS = 15_000L
        const val ATTEMPT_STALL_MS = 20_000L
        // The measured LAN offer→answer is ~0.3 s; 5 s leaves room for the
        // desktop building its first GStreamer pipeline.
        const val ANSWER_TIMEOUT_MS = 5_000L
        /** As the desk: a negotiation not feature-ready this long after the answer is rebuilt. */
        const val FEATURE_READY_TIMEOUT_MS = 10_000L
        /** The same over the relay: a slow mobile line needs about 9 s (the desk's NEGOTIATION_TIMEOUT_AWAY). */
        const val FEATURE_READY_TIMEOUT_AWAY_MS = 20_000L

        fun featureReadyTimeoutMs(away: Boolean): Long =
            if (away) FEATURE_READY_TIMEOUT_AWAY_MS else FEATURE_READY_TIMEOUT_MS

        /** A little longer than the desktop's own two-minute portal timeout. */
        private const val REMOTE_REQUEST_TIMEOUT_SECONDS = 135L

        @JvmStatic
        fun shouldInitiateForRestartRequest(localDeviceId: String, remoteDeviceId: String): Boolean =
            localDeviceId < remoteDeviceId

        /**
         * Whether a LAN heartbeat must leave the WebRTC negotiation alone: an attempt younger than
         * [ATTEMPT_STALL_MS], or a recovery whose attempt has not started yet. Once the recovery's
         * attempt exists it is judged by its age like any other: "recovery in progress" stays set
         * until feature-ready, so an attempt it started that stalled (ICE checking for ever, no
         * FAILED) blocked the heartbeat's replacement for good.
         */
        @JvmStatic
        fun shouldResetLadderOnBootstrap(newLink: Boolean): Boolean = newLink

        @JvmStatic
        fun negotiationInFlight(recoveryInProgress: Boolean, hasAttempt: Boolean, attemptAgeMs: Long): Boolean =
            if (hasAttempt) attemptAgeMs < ATTEMPT_STALL_MS else recoveryInProgress

        @JvmStatic
        fun shouldRestartAfterBootstrapReconnect(
            localDeviceId: String,
            remoteDeviceId: String,
            hasActiveFeatureTransport: Boolean,
        ): Boolean = !hasActiveFeatureTransport && localDeviceId < remoteDeviceId
    }
}
