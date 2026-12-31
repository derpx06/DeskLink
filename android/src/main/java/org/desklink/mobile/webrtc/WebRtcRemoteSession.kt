/*
 * SPDX-License-Identifier: GPL-3.0-or-later
 */
package org.desklink.mobile.webrtc

import org.desklink.mobile.NetworkPacket
import org.json.JSONObject
import java.util.UUID

/** Wire-compatible with the desktop remote-session control contract. */
enum class WebRtcRemoteSessionState {
    IDLE,
    REQUESTING_VIEW,
    VIEWING,
    REQUESTING_CONTROL,
    CONTROLLING,
    PAUSED_LOCKED,
    RECONNECTING,
    DENIED,
    FAILED,
    STOPPED,
}

enum class WebRtcScreenDirection(val wireName: String) {
    PHONE_TO_DESKTOP("phone-to-desktop"),
    DESKTOP_TO_PHONE("desktop-to-phone"),
    ;

    companion object {
        fun fromWireName(value: String): WebRtcScreenDirection =
            entries.firstOrNull { it.wireName == value }
                ?: error("Unknown DeskLink screen direction: $value")
    }
}

enum class WebRtcRemoteSessionControlKind(val wireName: String) {
    REQUEST_VIEW("request-view"),
    VIEW_GRANTED("view-granted"),
    VIEW_DENIED("view-denied"),
    REQUEST_CONTROL("request-control"),
    CONTROL_GRANTED("control-granted"),
    CONTROL_DENIED("control-denied"),
    TAKEOVER_REQUEST("takeover-request"),
    TAKEOVER_GRANTED("takeover-granted"),
    RELEASE("release"),
    HEARTBEAT("heartbeat"),
    SCREEN_READY("screen-ready"),
    SCREEN_STOPPED("screen-stopped"),
    SCREEN_ERROR("screen-error"),
    PAUSE_LOCKED("pause-locked"),
    RESUME("resume"),
    /** The sharing side's text focus. Desktop → phone: a text input on the desktop gained or lost
     * focus, so the phone raises or drops its keyboard. Phone → desktop: whether the keys typed in the desk's
     * Phone Screen window reached a text field here (`editable`, and `reason` when not: DeskLinkProtocol.TYPING_*). */
    INPUT_FOCUS("input-focus"),
    /** Phone → desktop: show the next shared screen. */
    SWITCH_SCREEN("switch-screen"),
    /**
     * Phone → desktop: this phone offers its own screen without being asked. The desk adopts the
     * phone-chosen `remoteSessionId` and answers with an ordinary `request-view` for it (or
     * `view-denied` "busy"); the phone treats that request as already consented.
     */
    OFFER_VIEW("offer-view"),
    /** F1 (A2): "start sending this source"; the requester is always the one that hears it. */
    AUDIO_REQUEST("audio-request"),
    AUDIO_READY("audio-ready"),
    AUDIO_CONTROL("audio-control"),
    AUDIO_STOP("audio-stop"),
    AUDIO_DENIED("audio-denied"),
    /** F3 (I1): desk → phone "take a photo/scan/text/QR for me"; the phone answers with a result or a cancel. */
    CAPTURE_REQUEST("capture-request"),
    CAPTURE_RESULT("capture-result"),
    CAPTURE_CANCELLED("capture-cancelled"),
    ;

    val isAudio get() = wireName.startsWith("audio-")
    val isCapture get() = wireName.startsWith("capture-")

    companion object {
        /** Null for a kind this build does not know: ignored, never an error that ends anything. */
        fun fromWireNameOrNull(value: String): WebRtcRemoteSessionControlKind? = entries.firstOrNull { it.wireName == value }

        fun fromWireName(value: String): WebRtcRemoteSessionControlKind =
            entries.firstOrNull { it.wireName == value }
                ?: error("Unknown DeskLink remote-session message: $value")
    }
}

data class WebRtcRemoteSessionControlMessage(
    val remoteSessionVersion: Int,
    val kind: WebRtcRemoteSessionControlKind,
    val sessionAttemptId: String,
    val deviceId: String,
    val sessionId: Long,
    val connectionGeneration: Long,
    val remoteSessionId: String,
    val leaseId: String? = null,
    val direction: WebRtcScreenDirection? = null,
    val ownerDeviceId: String? = null,
    val sequence: Long,
    val leaseExpiresAt: Long? = null,
    val timestamp: Long,
    val reason: String? = null,
    /** Native coordinate space of the capture source. Present only with a
     * screen-ready control message, so a remote viewer can map input through
     * its letterboxed VP8 frame without guessing the phone display size. */
    val screenWidth: Int? = null,
    val screenHeight: Int? = null,
    val screenRotation: Int? = null,
    /** `input-focus`: whether the focused desktop element takes typing. */
    val editable: Boolean? = null,
    /** `screen-ready`: how many screens the desktop shares. */
    val screenCount: Int? = null,
    /** `screen-ready`: which of them is showing (0-based); absent from older desktops. */
    val screenIndex: Int? = null,
    /** `request-view` / `request-control`: the desktop's session password, when one is known
     * (see [SessionPassword]). Omitted, never empty. */
    val password: String? = null,
    /**
     * `request-view` for the desk's screen (V1): the long side this phone shows it at (its real
     * landscape width) and the frame rate it wants. Omitted otherwise; an older desk ignores them.
     */
    val maxDimension: Int? = null,
    val fps: Int? = null,
    /** `request-view` from a desk viewing this phone's screen: the most its receive buffer can take on a LAN pair, kbit/s ([viewerLanCeilingBps]). */
    val maxKbps: Int? = null,
    /** `request-view`: the viewer also wants control of the screen with the view (additive; absent = false = old behaviour). */
    val wantControl: Boolean? = null,
    /** An audio control action (mute, unmute, volume). */
    val action: String? = null,
    /** F1 audio fields: "desk-to-phone"/"phone-to-desk" (sent as `direction`), the source, its format, a control value. */
    val audioDirection: String? = null,
    val source: String? = null,
    val sampleRate: Int? = null,
    val channels: Int? = null,
    val value: Int? = null,
    /** F2 (D1): "mirror"/"extend" on `request-view` and `screen-ready`, and the phone view's density. */
    val display: String? = null,
    val scale: Double? = null,
    /**
     * F3 (I1): the capture's id (also its remoteSessionId), what to capture — sent as `captureKind`,
     * since `kind` is this message's own kind — where it goes, and the result's text/type/pages.
     */
    val captureId: String? = null,
    val captureKind: String? = null,
    val target: String? = null,
    val text: String? = null,
    val mimeType: String? = null,
    val pages: Int? = null,
    /**
     * The message came with, or goes out with, the neutral `screenOf` (a phone or tablet peer; docs/ANY-TO-ANY.md section 4)
     * instead of `direction`. [direction] is always this device's view of it: PHONE_TO_DESKTOP is "this device's screen is the
     * video", DESKTOP_TO_PHONE "the peer's is".
     */
    val neutral: Boolean = false,
) {
    fun validate(wire: WebRtcWireBinding, attemptId: String, now: Long) {
        require(remoteSessionVersion == VERSION) { "Unsupported DeskLink remote-session version" }
        require(
            sessionAttemptId == attemptId &&
                deviceId == wire.peerDeviceId &&
                sessionId == wire.sessionId &&
                connectionGeneration == wire.generation,
        ) { "DeskLink remote-session binding mismatch" }
        require(runCatching { UUID.fromString(remoteSessionId) }.isSuccess && sequence > 0) {
            "Malformed DeskLink remote-session control message"
        }
        require(kotlin.math.abs(now - timestamp) <= MAX_AGE_MILLIS) {
            "Expired DeskLink remote-session control message"
        }
        require(reason == null || reason.length <= 1024) { "DeskLink remote-session error is too large" }
        require((screenWidth == null) == (screenHeight == null)) {
            "DeskLink remote screen geometry is incomplete"
        }
        require(screenRotation == null || screenWidth != null) {
            "DeskLink remote screen rotation has no geometry"
        }
        // Forward compatibility: an audio action, audio direction, audio source or display mode this build does not know
        // is not a malformed message. It passes, and its handler answers it as unsupported (audio-denied) or ignores it,
        // instead of the whole message being dropped with the desk left waiting. Types and ranges stay checked.
        require(scale == null || scale in 0.5..8.0) { "DeskLink display scale is invalid" }
        require((text?.toByteArray(Charsets.UTF_8)?.size ?: 0) <= MAX_CAPTURE_TEXT && (pages ?: 1) in 1..200) { "DeskLink capture result is too large" }
        require((sampleRate ?: 8000) in 8000..192000 && (channels ?: 1) in 1..2 && (value ?: 0) in 0..100) {
            "DeskLink audio format is invalid"
        }
        require((fps ?: 1) in 1..240) { "DeskLink frame rate is invalid" }
        if (screenWidth != null && screenHeight != null) {
            require(screenWidth in 1..MAX_SCREEN_SIDE && screenHeight in 1..MAX_SCREEN_SIDE) {
                "DeskLink remote screen geometry is invalid"
            }
            require(screenRotation == null || screenRotation in setOf(0, 90, 180, 270)) {
                "DeskLink remote screen rotation is invalid"
            }
        }
    }

    fun toJson(): JSONObject = JSONObject()
        .put("remoteSessionVersion", remoteSessionVersion)
        .put("kind", kind.wireName)
        .put("sessionAttemptId", sessionAttemptId)
        .put("deviceId", deviceId)
        .put("sessionId", sessionId)
        .put("connectionGeneration", connectionGeneration)
        .put("remoteSessionId", remoteSessionId)
        .put("sequence", sequence)
        .put("timestamp", timestamp)
        .also { value ->
            leaseId?.let { value.put("leaseId", it) }
            direction?.let { if (neutral) value.put("screenOf", ScreenExchange.screenOf(it)) else value.put("direction", it.wireName) }
            ownerDeviceId?.let { value.put("ownerDeviceId", it) }
            leaseExpiresAt?.let { value.put("leaseExpiresAt", it) }
            reason?.let { value.put("reason", it) }
            screenWidth?.let { value.put("screenWidth", it) }
            screenHeight?.let { value.put("screenHeight", it) }
            screenRotation?.let { value.put("screenRotation", it) }
            editable?.let { value.put("editable", it) }
            screenCount?.let { value.put("screenCount", it) }
            screenIndex?.let { value.put("screenIndex", it) }
            password?.takeIf(String::isNotEmpty)?.let { value.put("password", it) }
            maxDimension?.let { value.put("maxDimension", it) }
            fps?.let { value.put("fps", it) }
            maxKbps?.let { value.put("maxKbps", it) }
            if (wantControl == true) value.put("wantControl", true)
            action?.let { value.put("action", it) }
            audioDirection?.let { value.put("direction", it) }
            source?.let { value.put("source", it) }
            sampleRate?.let { value.put("sampleRate", it) }
            channels?.let { value.put("channels", it) }
            this.value?.let { value.put("value", it) }
            display?.let { value.put("display", it) }
            scale?.let { value.put("scale", it) }
            captureId?.let { value.put("captureId", it) }
            captureKind?.let { value.put("captureKind", it) }
            target?.let { value.put("target", it) }
            text?.let { value.put("text", it) }
            mimeType?.let { value.put("mimeType", it) }
            pages?.let { value.put("pages", it) }
        }

    companion object {
        const val VERSION = 1
        const val MESSAGE_TYPE = "desklink.remote-session.v1"
        private const val MAX_AGE_MILLIS = 5 * 60 * 1000L // as the desktop's remote_message.rs, pairing, signaling and the handover
        /** Largest side of a computer's screen: the desk's `MAX_SCREEN_SIDE` (three 4K monitors are 11520 wide). */
        private const val MAX_SCREEN_SIDE = 16384
        val AUDIO_ACTIONS = setOf("mute", "unmute", "volume")
        const val DESK_TO_PHONE = "desk-to-phone"
        const val PHONE_TO_DESK = "phone-to-desk"
        val AUDIO_DIRECTIONS = setOf(DESK_TO_PHONE, PHONE_TO_DESK)
        val AUDIO_SOURCES = setOf("system", "mic")
        val DISPLAY_MODES = setOf("mirror", "extend")
        /** A capture's text fits one control message (the envelope's payload bound). */
        const val MAX_CAPTURE_TEXT = 32 * 1024

        fun fromJson(value: JSONObject): WebRtcRemoteSessionControlMessage {
            val kind = WebRtcRemoteSessionControlKind.fromWireName(value.getString("kind"))
            // Audio's `direction` names who sends sound, not a screen direction.
            val screenDirection = if (kind.isAudio) "" else value.optString("direction")
            // Neutral: `screenOf` (or me/you in `direction`) is the sender's view; this device's is the other way round.
            val neutralValue = if (kind.isAudio) "" else value.optString("screenOf").ifEmpty { screenDirection }
            val neutralDirection = ScreenExchange.localDirection(neutralValue)
            return WebRtcRemoteSessionControlMessage(
                remoteSessionVersion = value.getInt("remoteSessionVersion"),
                kind = kind,
                sessionAttemptId = value.getString("sessionAttemptId"),
                deviceId = value.getString("deviceId"),
                sessionId = value.getLong("sessionId"),
                connectionGeneration = value.getLong("connectionGeneration"),
                remoteSessionId = value.getString("remoteSessionId"),
                leaseId = value.optString("leaseId").takeIf(String::isNotEmpty),
                direction = neutralDirection
                    ?: screenDirection.takeIf(String::isNotEmpty)?.let(WebRtcScreenDirection::fromWireName),
                neutral = neutralDirection != null,
                ownerDeviceId = value.optString("ownerDeviceId").takeIf(String::isNotEmpty),
                sequence = value.getLong("sequence"),
                leaseExpiresAt = value.takeIf { it.has("leaseExpiresAt") }?.getLong("leaseExpiresAt"),
                timestamp = value.getLong("timestamp"),
                reason = value.optString("reason").takeIf(String::isNotEmpty),
                screenWidth = value.takeIf { it.has("screenWidth") }?.getInt("screenWidth"),
                screenHeight = value.takeIf { it.has("screenHeight") }?.getInt("screenHeight"),
                screenRotation = value.takeIf { it.has("screenRotation") }?.getInt("screenRotation"),
                editable = value.takeIf { it.has("editable") }?.getBoolean("editable"),
                screenCount = value.takeIf { it.has("screenCount") }?.getInt("screenCount")?.coerceIn(0, 16),
                screenIndex = value.takeIf { it.has("screenIndex") }?.getInt("screenIndex")?.coerceIn(0, 15),
                password = value.optString("password").takeIf(String::isNotEmpty),
                maxDimension = value.takeIf { it.has("maxDimension") }?.getInt("maxDimension"),
                fps = value.takeIf { it.has("fps") }?.getInt("fps"),
                maxKbps = value.optInt("maxKbps", -1).takeIf { it > 0 },
                wantControl = value.optBoolean("wantControl", false).takeIf { it },
                action = value.optString("action").takeIf(String::isNotEmpty),
                audioDirection = if (kind.isAudio) value.optString("direction").takeIf(String::isNotEmpty) else null,
                source = value.optString("source").takeIf(String::isNotEmpty),
                sampleRate = value.takeIf { it.has("sampleRate") }?.getInt("sampleRate"),
                channels = value.takeIf { it.has("channels") }?.getInt("channels"),
                value = value.takeIf { it.has("value") }?.getInt("value"),
                display = value.optString("display").takeIf(String::isNotEmpty),
                scale = value.takeIf { it.has("scale") }?.getDouble("scale"),
                captureId = value.optString("captureId").takeIf(String::isNotEmpty),
                captureKind = value.optString("captureKind").takeIf(String::isNotEmpty),
                target = value.optString("target").takeIf(String::isNotEmpty),
                text = value.optString("text").takeIf(String::isNotEmpty),
                mimeType = value.optString("mimeType").takeIf(String::isNotEmpty),
                pages = value.takeIf { it.has("pages") }?.getInt("pages"),
            )
        }
    }
}

/**
 * A single authenticated lease for a remote session. The controller owns this
 * state rather than UI or plugins so the AccessibilityService never receives
 * input from a stale peer generation.
 */
class WebRtcRemoteSessionController(
    /** Whether the peer is a phone or tablet: its messages carry `screenOf` instead of the old direction names. */
    private val neutralPeer: () -> Boolean = { false },
    private val localDeviceId: () -> String,
) {
    /** What this device's viewer shows for the screen it asked for (null until it asks, and for a screen it holds). */
    private var viewer: ScreenViewerState? = null
    private var viewerReason: String? = null

    private var state = WebRtcRemoteSessionState.IDLE
    private var sessionId: String? = null
    private var direction: WebRtcScreenDirection? = null
    private var lease: Lease? = null
    private var nextSequence = 1L
    private var screenWidth: Int? = null
    private var screenHeight: Int? = null

    /** The sealed link to the computer's full-control helper; it goes with the view it came up for ([clearScreen]). */
    private var controlLink: ControlLink? = null

    private data class Lease(
        val id: String,
        val ownerDeviceId: String,
        val generation: Long,
        var expiresAt: Long,
        val sequenceWindow: InputSequenceWindow = InputSequenceWindow(),
    )

    /** Bounded replay protection that tolerates delivery reordering between
     * the realtime pointer and reliable discrete-input WebRTC channels. */
    private class InputSequenceWindow {
        private var highest = 0L
        private val seen = hashSetOf<Long>()

        fun accept(sequence: Long): Boolean {
            if (sequence <= 0) return false
            if (sequence > highest) {
                highest = sequence
                seen += sequence
                val oldest = highest - WIDTH + 1
                seen.removeAll { it < oldest }
                return true
            }
            if (highest - sequence >= WIDTH) return false
            return seen.add(sequence)
        }

        private companion object {
            const val WIDTH = 128L
        }
    }

    data class Snapshot(
        val state: WebRtcRemoteSessionState,
        val remoteSessionId: String?,
        val direction: WebRtcScreenDirection?,
        val hasControlLease: Boolean,
        /** The desktop's own coordinate space, from its `screen-ready`. Input
         * must be mapped into this, not into the (downscaled) decoded frame. */
        val screenWidth: Int? = null,
        val screenHeight: Int? = null,
        val viewer: ScreenViewerState? = null,
        /** The peer's neutral reason code on the `screen-stopped` / `screen-error` that ended the view (any string; see [ScreenExchange.stopReason]). */
        val viewerReason: String? = null,
    ) {
        /** A desk is still waiting for this phone's screen: a share started now has a session to show it in. */
        val awaitsPhoneScreen: Boolean
            get() = remoteSessionId != null && direction == WebRtcScreenDirection.PHONE_TO_DESKTOP
    }

    @Synchronized
    fun snapshot(): Snapshot =
        Snapshot(state, sessionId, direction, lease != null, screenWidth, screenHeight, viewer, viewerReason)

    @Synchronized
    fun beginView(direction: WebRtcScreenDirection): String {
        controlQueued = false
        controlWanted = false
        readyAt = 0L
        clearLease()
        clearScreen()
        val id = UUID.randomUUID().toString()
        sessionId = id
        this.direction = direction
        state = WebRtcRemoteSessionState.REQUESTING_VIEW
        viewer = ScreenViewerState.Requesting.takeIf { direction == WebRtcScreenDirection.DESKTOP_TO_PHONE }
        viewerReason = null
        return id
    }

    private fun viewerEvent(event: ScreenViewerEvent, fallbackStopped: Boolean = false) {
        val from = viewer ?: return
        viewer = ScreenExchange.next(from, event) ?: if (fallbackStopped && !ScreenExchange.isEnded(from)) ScreenViewerState.Stopped else from
    }

    /** No `screen-ready` within the grant window: ends the view. True only for that exact, still waiting session. */
    @Synchronized
    fun grantedTimedOut(remoteSessionId: String): Boolean {
        if (sessionId != remoteSessionId || viewer != ScreenViewerState.WaitingForApproval) return false
        viewerEvent(ScreenViewerEvent.Timeout)
        stopInternal(WebRtcRemoteSessionState.FAILED)
        return true
    }

    /** The phone's own offer of its screen ([WebRtcRemoteSessionControlKind.OFFER_VIEW]): a new id, phone to desktop. */
    @Synchronized
    fun beginOffer(): String = beginView(WebRtcScreenDirection.PHONE_TO_DESKTOP).also { offered = it }

    /** Whether a desk `request-view` answers this phone's own offer (and so needs no second consent). Consumed once. */
    @Synchronized
    fun answersOffer(remoteSessionId: String, direction: WebRtcScreenDirection?, anyId: Boolean = false): Boolean =
        (direction == WebRtcScreenDirection.PHONE_TO_DESKTOP && offered != null && (anyId || offered == remoteSessionId)).also { if (it) offered = null }

    /** [answersOffer] without consuming the offer. */
    fun peekAnswersOffer(remoteSessionId: String, direction: WebRtcScreenDirection?, anyId: Boolean = false): Boolean =
        direction == WebRtcScreenDirection.PHONE_TO_DESKTOP && offered != null && (anyId || offered == remoteSessionId)

    private var offered: String? = null

    /**
     * Asks for control of the shared view. Before the view is active (the request is still
     * going out, the phone is locked, the session was just restarted) nothing can be sent and
     * nothing is an error: the wish is remembered and [takeQueuedControl] hands it back the
     * moment the view is live. Returns the session id to ask under, or null when not now.
     */
    @Synchronized
    fun requestControl(): String? {
        if (state != WebRtcRemoteSessionState.VIEWING && state != WebRtcRemoteSessionState.REQUESTING_CONTROL) {
            // Controlling already (the screen only lags behind): nothing to ask.
            controlQueued = state != WebRtcRemoteSessionState.CONTROLLING
            return null
        }
        controlQueued = false
        state = WebRtcRemoteSessionState.REQUESTING_CONTROL
        return requireNotNull(sessionId)
    }

    /** A control request made before the view was active: true once, when the view is. */
    @Synchronized
    fun takeQueuedControl(): Boolean =
        (controlQueued && state == WebRtcRemoteSessionState.VIEWING).also { if (it) controlQueued = false }

    private var controlQueued = false

    /** This view's `request-view` carried `wantControl`: the holder answers with control-granted/denied after screen-ready. */
    private var controlWanted = false
    private var readyAt = 0L

    @Synchronized
    fun wantControlWithView() { controlWanted = true }

    /**
     * The holder is still expected to push its control answer (wanted, unanswered, and within [ScreenExchange.VIEWER_GRACE_SECONDS]
     * of screen-ready): the viewer sends no `request-control` of its own meanwhile. An old holder never answers; the grace ends.
     */
    @Synchronized
    fun controlPendingPush(now: Long = System.currentTimeMillis()): Boolean =
        controlWanted && state != WebRtcRemoteSessionState.CONTROLLING &&
            (readyAt == 0L || now - readyAt < ScreenExchange.VIEWER_GRACE_SECONDS * 1000)

    @Synchronized
    fun markScreenReady(expectedDirection: WebRtcScreenDirection): String {
        val current = requireNotNull(sessionId) { "DeskLink remote view has no session ID" }
        require(direction == expectedDirection) { "DeskLink screen direction changed before capture started" }
        state = WebRtcRemoteSessionState.VIEWING
        return current
    }

    /** MediaProjection can stop on lock or revocation while the authenticated
     * WebRTC peer remains healthy. Preserve the view identity so the user can
     * explicitly resume sharing after unlock. */
    @Synchronized
    fun pauseLocked(): String? {
        clearLease()
        state = WebRtcRemoteSessionState.PAUSED_LOCKED
        return sessionId
    }

    @Synchronized
    fun makeMessage(
        kind: WebRtcRemoteSessionControlKind,
        attemptId: String,
        wire: WebRtcWireBinding,
        remoteSessionId: String = requireNotNull(sessionId),
        leaseId: String? = lease?.id,
        ownerDeviceId: String? = lease?.ownerDeviceId,
        leaseExpiresAt: Long? = lease?.expiresAt,
        reason: String? = null,
        screenWidth: Int? = null,
        screenHeight: Int? = null,
        screenRotation: Int? = null,
        password: String? = null,
        maxDimension: Int? = null,
        fps: Int? = null,
        editable: Boolean? = null,
    ): WebRtcRemoteSessionControlMessage = WebRtcRemoteSessionControlMessage(
        remoteSessionVersion = WebRtcRemoteSessionControlMessage.VERSION,
        kind = kind,
        sessionAttemptId = attemptId,
        deviceId = localDeviceId(),
        sessionId = wire.sessionId,
        connectionGeneration = wire.generation,
        remoteSessionId = remoteSessionId,
        leaseId = leaseId,
        direction = direction,
        neutral = neutralPeer(),
        ownerDeviceId = ownerDeviceId,
        sequence = nextSequence(),
        leaseExpiresAt = leaseExpiresAt,
        timestamp = System.currentTimeMillis(),
        reason = reason,
        screenWidth = screenWidth,
        screenHeight = screenHeight,
        screenRotation = screenRotation,
        password = password,
        maxDimension = maxDimension,
        fps = fps,
        editable = editable,
    )

    /** Applies a validated peer control message and returns the automatic
     * paired-device acknowledgement, if a policy-free acknowledgement exists.
     * Permission-dependent grants are made by the platform coordinator.
     *
     * Returns false when the message belongs to a session this controller has
     * already left (a delayed release, denial or error for a previous view). It
     * changed nothing and the caller must not act on it either. */
    @Synchronized
    fun accept(
        message: WebRtcRemoteSessionControlMessage,
        wire: WebRtcWireBinding,
        attemptId: String,
    ): Boolean {
        message.validate(wire, attemptId, System.currentTimeMillis())
        when (message.kind) {
            WebRtcRemoteSessionControlKind.REQUEST_VIEW -> {
                clearLease()
                clearScreen()
                sessionId = message.remoteSessionId
                direction = requireNotNull(message.direction) { "DeskLink remote view has no direction" }
                state = WebRtcRemoteSessionState.REQUESTING_VIEW
                viewer = null
            }
            WebRtcRemoteSessionControlKind.VIEW_GRANTED,
            WebRtcRemoteSessionControlKind.SCREEN_READY -> {
                requireSession(message.remoteSessionId)
                direction = requireNotNull(message.direction) { "DeskLink remote view has no direction" }
                viewerEvent(if (message.kind == WebRtcRemoteSessionControlKind.SCREEN_READY) ScreenViewerEvent.ScreenReady else ScreenViewerEvent.ViewGranted)
                if (message.kind == WebRtcRemoteSessionControlKind.SCREEN_READY && readyAt == 0L) readyAt = System.currentTimeMillis()
                if (message.screenWidth != null && message.screenHeight != null) {
                    screenWidth = message.screenWidth
                    screenHeight = message.screenHeight
                }
                // A screen-ready for a session already under control is the
                // desktop announcing another screen (Switch screen): only the
                // geometry changes. Dropping to VIEWING here lost the control
                // lease, and every tap after a switch went nowhere.
                if (state != WebRtcRemoteSessionState.CONTROLLING) {
                    state = WebRtcRemoteSessionState.VIEWING
                }
            }
            WebRtcRemoteSessionControlKind.REQUEST_CONTROL,
            WebRtcRemoteSessionControlKind.TAKEOVER_REQUEST -> {
                requireSession(message.remoteSessionId)
                // A repeated ask while control is held changes nothing: dropping to REQUESTING_CONTROL here left a holder
                // that then denied (or never answered) in VIEWING with a live lease, refusing every gesture as "not controlling".
                if (!(state == WebRtcRemoteSessionState.CONTROLLING && lease != null)) state = WebRtcRemoteSessionState.REQUESTING_CONTROL
            }
            WebRtcRemoteSessionControlKind.CONTROL_GRANTED,
            WebRtcRemoteSessionControlKind.TAKEOVER_GRANTED -> {
                requireSession(message.remoteSessionId)
                // The expiry is the desk's clock; the envelope tolerates 60 s of skew, so the remaining time is rebased onto ours.
                val expiresAt = System.currentTimeMillis() +
                    (requireNotNull(message.leaseExpiresAt) { "DeskLink control grant has no expiry" } - message.timestamp)
                require(expiresAt > System.currentTimeMillis()) { "DeskLink control grant has expired" }
                lease = Lease(
                    id = requireNotNull(message.leaseId) { "DeskLink control grant has no lease" },
                    ownerDeviceId = message.ownerDeviceId ?: localDeviceId(),
                    generation = wire.generation,
                    expiresAt = expiresAt,
                )
                state = WebRtcRemoteSessionState.CONTROLLING
                controlWanted = false
            }
            WebRtcRemoteSessionControlKind.HEARTBEAT -> {
                val current = lease ?: return false
                require(current.id == message.leaseId && current.ownerDeviceId == message.deviceId) {
                    "DeskLink remote-control heartbeat does not own the lease"
                }
                require(current.sequenceWindow.accept(message.sequence)) {
                    "Replayed DeskLink remote-control heartbeat"
                }
                current.expiresAt = System.currentTimeMillis() + LEASE_MILLIS
            }
            WebRtcRemoteSessionControlKind.PAUSE_LOCKED -> {
                requireSession(message.remoteSessionId)
                clearLease()
                state = WebRtcRemoteSessionState.PAUSED_LOCKED
            }
            WebRtcRemoteSessionControlKind.RESUME -> {
                requireSession(message.remoteSessionId)
                state = WebRtcRemoteSessionState.VIEWING
            }
            // A report about the desktop's focus; it changes no session state,
            // and only counts for the session in progress.
            WebRtcRemoteSessionControlKind.INPUT_FOCUS -> {
                if (!isCurrent(message)) return false
            }
            // Sent by this phone, never received.
            WebRtcRemoteSessionControlKind.SWITCH_SCREEN ->
                throw IllegalArgumentException("switch-screen is a request to the desktop")
            // A peer's offer of its own screen is a report of intent: it changes nothing here (the coordinator tells the person).
            WebRtcRemoteSessionControlKind.OFFER_VIEW -> if (!message.neutral) throw IllegalArgumentException("offer-view is made by the phone")
            WebRtcRemoteSessionControlKind.RELEASE,
            WebRtcRemoteSessionControlKind.SCREEN_STOPPED -> {
                if (!isCurrent(message)) return false
                viewerEvent(if (message.kind == WebRtcRemoteSessionControlKind.RELEASE) ScreenViewerEvent.Release else ScreenViewerEvent.ScreenStopped, fallbackStopped = true)
                if (message.kind == WebRtcRemoteSessionControlKind.SCREEN_STOPPED) viewerReason = message.reason
                stopInternal(WebRtcRemoteSessionState.STOPPED)
            }
            WebRtcRemoteSessionControlKind.CONTROL_DENIED -> {
                if (!isCurrent(message)) return false
                // The desk lost the lease (an expiry, a clock jump): ours is dead too; the caller asks again.
                if (message.reason == ScreenExchange.REASON_LEASE_EXPIRED && state == WebRtcRemoteSessionState.CONTROLLING) {
                    clearLease()
                    state = WebRtcRemoteSessionState.VIEWING
                    return true
                }
                // A grant wins over a denial that was answered to an earlier, repeated request:
                // control already held stays held (and the caller must not announce a refusal).
                if (state == WebRtcRemoteSessionState.CONTROLLING && lease != null) return false
                controlWanted = false // answered: the viewer's own retries (and the person's Ask again) go on from here
                // A denial is only about a control request: it does not promote a view still being
                // requested, and does not un-pause a locked screen.
                if (state != WebRtcRemoteSessionState.REQUESTING_CONTROL && state != WebRtcRemoteSessionState.VIEWING) return false
                // Failure to grant input must not tear down a working screen
                // view. Retain its identity so the user can retry after
                // changing the desktop's input-permission decision.
                clearLease()
                state = WebRtcRemoteSessionState.VIEWING
            }
            WebRtcRemoteSessionControlKind.VIEW_DENIED -> {
                if (!isCurrent(message)) return false
                viewerEvent(ScreenViewerEvent.ViewDenied)
                stopInternal(WebRtcRemoteSessionState.DENIED)
            }
            WebRtcRemoteSessionControlKind.SCREEN_ERROR -> {
                if (!isCurrent(message)) return false
                viewerEvent(ScreenViewerEvent.ScreenError, fallbackStopped = true)
                viewerReason = message.reason
                stopInternal(WebRtcRemoteSessionState.FAILED)
            }
            // Audio is the coordinator's own session; it never moves this one.
            WebRtcRemoteSessionControlKind.AUDIO_REQUEST,
            WebRtcRemoteSessionControlKind.AUDIO_READY,
            WebRtcRemoteSessionControlKind.AUDIO_CONTROL,
            WebRtcRemoteSessionControlKind.AUDIO_STOP,
            WebRtcRemoteSessionControlKind.AUDIO_DENIED,
            WebRtcRemoteSessionControlKind.CAPTURE_REQUEST,
            WebRtcRemoteSessionControlKind.CAPTURE_RESULT,
            WebRtcRemoteSessionControlKind.CAPTURE_CANCELLED -> return false
        }
        return true
    }

    private fun isCurrent(message: WebRtcRemoteSessionControlMessage) =
        sessionId == message.remoteSessionId

    @Synchronized
    fun controlLink(): ControlLink? = controlLink

    /** False, and nothing kept, when no computer's screen is asked for or shown here. */
    @Synchronized
    fun setControlLink(link: ControlLink?): Boolean {
        if (link != null && (sessionId == null || direction != WebRtcScreenDirection.DESKTOP_TO_PHONE)) return false
        controlLink = link
        return true
    }

    /** Adds required lease metadata to a local input packet, sealed first while full control is on. */
    @Synchronized
    fun prepareOutboundInput(packet: NetworkPacket, generation: Long): NetworkPacket {
        val current = requireNotNull(lease) { "DeskLink remote control is not enabled" }
        require(state == WebRtcRemoteSessionState.CONTROLLING) { "DeskLink remote control is not active" }
        require(current.ownerDeviceId == localDeviceId() && current.generation == generation) {
            "DeskLink remote-control lease does not belong to this session"
        }
        require(current.expiresAt > System.currentTimeMillis()) { "DeskLink remote-control lease expired" }
        val outbound = controlLink?.takeIf(ControlLink::isOn)?.seal(packet) ?: packet
        outbound[REMOTE_SESSION_ID_FIELD] = requireNotNull(sessionId)
        outbound[LEASE_ID_FIELD] = current.id
        outbound[INPUT_SEQUENCE_FIELD] = nextSequence()
        return outbound
    }

    /** A lease that ran out leaves the session viewing, so control can be
     * asked for again. True when one was dropped. */
    @Synchronized
    fun dropExpiredLease(now: Long = System.currentTimeMillis()): Boolean {
        val current = lease ?: return false
        if (current.expiresAt > now) return false
        lease = null
        if (state == WebRtcRemoteSessionState.CONTROLLING) state = WebRtcRemoteSessionState.VIEWING
        return true
    }

    /** Returns a control heartbeat only when this endpoint owns the active
     * lease. The coordinator sends it after releasing its state lock. */
    @Synchronized
    fun makeLocalHeartbeat(
        attemptId: String,
        wire: WebRtcWireBinding,
    ): WebRtcRemoteSessionControlMessage? {
        val current = lease ?: return null
        if (
            state != WebRtcRemoteSessionState.CONTROLLING ||
            current.ownerDeviceId != localDeviceId() ||
            current.generation != wire.generation ||
            current.expiresAt <= System.currentTimeMillis()
        ) {
            return null
        }
        // The desktop extends its copy of the lease when this heartbeat arrives.
        // The owner never receives its own, so it must extend its own here, or
        // its copy expires at the desktop's initial grant and the phone starts
        // refusing every gesture while the UI still shows control as enabled.
        current.expiresAt = System.currentTimeMillis() + LEASE_MILLIS
        return makeMessage(
            WebRtcRemoteSessionControlKind.HEARTBEAT,
            attemptId,
            wire,
            leaseId = current.id,
            ownerDeviceId = current.ownerDeviceId,
            leaseExpiresAt = null,
        )
    }

    /**
     * Checks local ownership without allocating an input/control sequence.
     * Schedulers use this before they install a repeating heartbeat task; the
     * actual heartbeat is the only operation allowed to advance the sequence.
     */
    @Synchronized
    fun hasLocalControlLease(generation: Long): Boolean {
        val current = lease ?: return false
        return state == WebRtcRemoteSessionState.CONTROLLING &&
            current.ownerDeviceId == localDeviceId() &&
            current.generation == generation &&
            current.expiresAt > System.currentTimeMillis()
    }

    /**
     * Verifies an inbound input packet before it reaches AccessibilityService. A packet that is merely not allowed now (no
     * lease, not controlling, another owner, an expired lease, an old or repeated sequence number) throws
     * [InboundNotAllowed], which the caller drops: the input channel is unordered and a desk may stream before or after a
     * grant, so none of these proves a bad peer. (A bad signature or a replayed envelope is refused before this point.)
     */
    @Synchronized
    fun verifyInboundInput(packet: NetworkPacket, wire: WebRtcWireBinding) {
        val current = lease ?: throw InboundNotAllowed("no active lease")
        if (state != WebRtcRemoteSessionState.CONTROLLING) throw InboundNotAllowed("not controlling")
        if (!(current.ownerDeviceId == wire.peerDeviceId && current.generation == wire.generation)) throw InboundNotAllowed("lease owned by another peer")
        if (current.expiresAt <= System.currentTimeMillis()) throw InboundNotAllowed("lease expired")
        if (!(packet.getString(REMOTE_SESSION_ID_FIELD) == sessionId && packet.getString(LEASE_ID_FIELD) == current.id)) throw InboundNotAllowed("session or lease mismatch")
        val sequence = packet.getLong(INPUT_SEQUENCE_FIELD, 0)
        if (!current.sequenceWindow.accept(sequence)) throw InboundNotAllowed("old or repeated sequence")
        current.expiresAt = System.currentTimeMillis() + LEASE_MILLIS
    }

    @Synchronized
    fun grantPeerControl(remoteSessionId: String, wire: WebRtcWireBinding) {
        requireSession(remoteSessionId)
        // Already granted to this peer on this connection: the same lease answers a repeated ask (a new id would orphan
        // the one the viewer holds and its heartbeats, and reset the sequence window mid-stream).
        lease?.let {
            if (state == WebRtcRemoteSessionState.CONTROLLING && it.ownerDeviceId == wire.peerDeviceId && it.generation == wire.generation && it.expiresAt > System.currentTimeMillis()) {
                it.expiresAt = System.currentTimeMillis() + LEASE_MILLIS
                return
            }
        }
        val newLease = Lease(
            id = UUID.randomUUID().toString(),
            ownerDeviceId = wire.peerDeviceId,
            generation = wire.generation,
            expiresAt = System.currentTimeMillis() + LEASE_MILLIS,
        )
        lease = newLease
        state = WebRtcRemoteSessionState.CONTROLLING
    }

    /**
     * The desktop never answered a view request. Ends it, but only if that exact
     * request is still the pending one — a grant that landed in the meantime, or
     * a newer request, must not be torn down by a stale timer.
     */
    @Synchronized
    fun viewRequestTimedOut(remoteSessionId: String): Boolean {
        if (sessionId != remoteSessionId || state != WebRtcRemoteSessionState.REQUESTING_VIEW) {
            return false
        }
        viewerEvent(ScreenViewerEvent.Timeout)
        stopInternal(WebRtcRemoteSessionState.FAILED)
        return true
    }

    /** The desktop never answered a control request: fall back to the view, so
     * the user can simply ask again. */
    @Synchronized
    fun controlRequestTimedOut(remoteSessionId: String): Boolean {
        if (sessionId != remoteSessionId || state != WebRtcRemoteSessionState.REQUESTING_CONTROL) {
            return false
        }
        state = WebRtcRemoteSessionState.VIEWING
        return true
    }

    @Synchronized
    fun stop() {
        viewerEvent(ScreenViewerEvent.Release, fallbackStopped = true)
        stopInternal(WebRtcRemoteSessionState.STOPPED)
    }

    private fun requireSession(value: String) {
        require(sessionId == value) { "DeskLink remote-session ID is stale" }
    }

    private fun nextSequence(): Long {
        val value = nextSequence
        nextSequence = if (nextSequence == Long.MAX_VALUE) 1 else nextSequence + 1
        return value
    }

    private fun clearLease() {
        lease = null
    }

    private fun clearScreen() {
        controlLink = null
        screenWidth = null
        screenHeight = null
    }

    private fun stopInternal(newState: WebRtcRemoteSessionState) {
        controlQueued = false
        controlWanted = false
        clearLease()
        clearScreen()
        sessionId = null
        direction = null
        state = newState
    }

    companion object {
        const val REMOTE_SESSION_ID_FIELD = "desklinkRemoteSessionId"
        const val LEASE_ID_FIELD = "desklinkLeaseId"
        const val INPUT_SEQUENCE_FIELD = "desklinkInputSequence"
        private const val LEASE_MILLIS = 30_000L
    }
}

/**
 * What this phone asks of the desk's screen (V1): its real landscape long side (2400 on a
 * 1080×2400 panel), clamped to the desk's 640..2560, and 60 fps on the LAN when the display runs
 * at 60 Hz or more, else 30.
 */
internal fun desktopViewRequest(displayLongSide: Int, refreshHz: Float, lan: Boolean): Pair<Int, Int> =
    displayLongSide.coerceIn(640, 2560) to (if (lan && refreshHz >= 59f) 60 else 30)
