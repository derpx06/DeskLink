/*
 * SPDX-License-Identifier: GPL-3.0-or-later
 */
package org.desklink.mobile.webrtc

import org.desklink.mobile.DeviceType
import org.desklink.mobile.plugins.permissions.Grant

/** What a viewer shows about a screen it asked for (docs/ANY-TO-ANY.md section 4; pinned by `screen_exchange.json`). */
enum class ScreenViewerState { Requesting, WaitingForApproval, Live, Declined, TimedOut, Stopped }

enum class ScreenViewerEvent(val wire: String) {
    ViewGranted("view-granted"),
    ViewDenied("view-denied"),
    Timeout("timeout"),
    ScreenReady("screen-ready"),
    ScreenError("screen-error"),
    ScreenStopped("screen-stopped"),
    Release("release"),
}

/** The pure parts of the screen exchange: neutral `screenOf`, the viewer's state table, and the holder's decisions. */
object ScreenExchange {
    const val ME = "me"
    const val YOU = "you"

    /** A viewer waits this long for any answer, and this long from `view-granted` for `screen-ready` (as long as the holder's prompt stays up). */
    const val REQUEST_TIMEOUT_SECONDS = 150L
    const val GRANTED_TIMEOUT_SECONDS = 60L

    /** A viewer that sent `wantControl` waits this long after `screen-ready` for the holder's control answer before asking as before. */
    const val VIEWER_GRACE_SECONDS = 3L

    /** Same-kind pairs (phone or tablet on both ends) speak `screenOf`; a desktop peer keeps the old direction names. */
    fun neutralPeer(peer: DeviceType): Boolean = peer == DeviceType.PHONE || peer == DeviceType.TABLET

    /** The sender's `screenOf` as this device's direction: the sender's own screen ("me") is the peer's, so this device views. */
    fun localDirection(screenOf: String): WebRtcScreenDirection? = when (screenOf) {
        ME -> WebRtcScreenDirection.DESKTOP_TO_PHONE
        YOU -> WebRtcScreenDirection.PHONE_TO_DESKTOP
        else -> null
    }

    /** This device's direction as the `screenOf` it sends. */
    fun screenOf(local: WebRtcScreenDirection): String =
        if (local == WebRtcScreenDirection.PHONE_TO_DESKTOP) ME else YOU

    /** The viewer table; null when [event] is not a transition from [from]. */
    fun next(from: ScreenViewerState, event: ScreenViewerEvent): ScreenViewerState? = when (from) {
        ScreenViewerState.Requesting -> when (event) {
            ScreenViewerEvent.ViewGranted -> ScreenViewerState.WaitingForApproval
            ScreenViewerEvent.ViewDenied -> ScreenViewerState.Declined
            ScreenViewerEvent.Timeout -> ScreenViewerState.TimedOut
            else -> null
        }
        ScreenViewerState.WaitingForApproval -> when (event) {
            ScreenViewerEvent.ScreenReady -> ScreenViewerState.Live
            ScreenViewerEvent.ViewDenied -> ScreenViewerState.Declined
            ScreenViewerEvent.Timeout -> ScreenViewerState.TimedOut
            ScreenViewerEvent.ScreenError -> ScreenViewerState.Stopped
            else -> null
        }
        ScreenViewerState.Live -> when (event) {
            ScreenViewerEvent.ScreenStopped, ScreenViewerEvent.ScreenError, ScreenViewerEvent.Release -> ScreenViewerState.Stopped
            else -> null
        }
        else -> null
    }

    fun isEnded(state: ScreenViewerState?) =
        state == ScreenViewerState.Declined || state == ScreenViewerState.TimedOut || state == ScreenViewerState.Stopped

    /**
     * One video session per peer pair, either direction: a neutral peer's request for this screen is refused as busy while this
     * device is viewing (or being viewed in) a different session the other way. A repeat in the same direction replaces.
     */
    fun busy(neutral: Boolean, current: WebRtcRemoteSessionController.Snapshot, incomingId: String, incoming: WebRtcScreenDirection): Boolean =
        neutral && current.remoteSessionId != null && current.remoteSessionId != incomingId && current.direction != incoming &&
            current.state in LIVE_STATES

    private val LIVE_STATES = setOf(
        WebRtcRemoteSessionState.REQUESTING_VIEW, WebRtcRemoteSessionState.VIEWING, WebRtcRemoteSessionState.REQUESTING_CONTROL,
        WebRtcRemoteSessionState.CONTROLLING, WebRtcRemoteSessionState.PAUSED_LOCKED,
    )

    /** What the holder does with a neutral peer's request for its screen, from its own per-peer `screen` grant. */
    enum class HolderAnswer { DENY, ASK_PERSON, SKIP_OWN_PROMPT }

    fun holderAnswer(screenGrant: Grant): HolderAnswer = when (screenGrant) {
        Grant.OFF -> HolderAnswer.DENY
        Grant.ASK -> HolderAnswer.ASK_PERSON
        Grant.ON -> HolderAnswer.SKIP_OWN_PROMPT
    }

    /** What the holder does for one request for its screen (docs/ANY-TO-ANY.md section 4, "Prompts"). */
    enum class HolderPlan { NOTHING, DENY, SYSTEM_DIALOG, ASK_THEN_SYSTEM }

    /**
     * The whole decision, pure. Android's own capture consent can never be skipped or reused (API 34+: a MediaProjection result
     * is single use), so the most any plan removes is DeskLink's own prompt in front of it.
     * - grant `off` denies first, then [capturing] (the share is live): nothing to ask again.
     * - [offeredHere]: the person offered it from this device; that tap was the consent.
     * - grant `off` denies without UI; `on`, or a consent still valid ([recentAllow]), goes straight to the system dialog;
     *   a denial of this session ([recentDeny], `ask` grant) is refused without asking again; else ONE prompt.
     * [neutral] false (a desktop peer has no `screen` grant): `ask`.
     */
    fun holderPlan(neutral: Boolean, grant: Grant, offeredHere: Boolean, capturing: Boolean, recentAllow: Boolean, recentDeny: Boolean): HolderPlan {
        val g = if (neutral) grant else Grant.ASK
        return when {
            g == Grant.OFF -> HolderPlan.DENY
            capturing -> HolderPlan.NOTHING
            offeredHere || g == Grant.ON || recentAllow -> HolderPlan.SYSTEM_DIALOG
            neutral && recentDeny -> HolderPlan.DENY
            else -> HolderPlan.ASK_THEN_SYSTEM
        }
    }

    /** Why a holder's `control-denied` says no (neutral reasons; anything else renders generically). */
    const val REASON_ACCESSIBILITY_OFF = "accessibility_off"
    const val REASON_NOT_SUPPORTED = "not_supported"

    /** What the holder does about the control a viewer wanted with its view (`request-view{wantControl}`), decided once at screen-ready. */
    sealed interface ControlDecision {
        data object None : ControlDecision
        data object Grant : ControlDecision
        data class Deny(val reason: String) : ControlDecision
    }

    /**
     * The control table (`screen_exchange.json` `control.decisions`), in order: not wanted -> none; not [supported] -> not_supported;
     * grant `off` -> not_allowed; grant `ask` without [allowed] (the person said yes in the combined prompt, or within
     * [CONSENT_WINDOW_MS]) -> not_allowed; no [hostCapable] (Accessibility running) -> accessibility_off; else grant.
     */
    fun controlDecision(wanted: Boolean, grant: Grant, allowed: Boolean, supported: Boolean, hostCapable: Boolean): ControlDecision = when {
        !wanted -> ControlDecision.None
        !supported -> ControlDecision.Deny(REASON_NOT_SUPPORTED)
        grant == Grant.OFF || (grant == Grant.ASK && !allowed) -> ControlDecision.Deny(REASON_NOT_ALLOWED)
        !hostCapable -> ControlDecision.Deny(REASON_ACCESSIBILITY_OFF)
        else -> ControlDecision.Grant
    }

    /** The one DeskLink prompt the holder's person sees before the OS dialog. */
    enum class HolderPrompt { DENY, NONE, VIEW, VIEW_AND_CONTROL }

    /**
     * `control.prompts`: [screen] `off` refuses; a viewer that [wanted] control while the control grant is `ask`, Accessibility is
     * there ([hostCapable]) and no answer is remembered ([controlMemory] null) gets the combined prompt, whatever the screen grant;
     * otherwise the screen plan decides (`ask` -> the view prompt, else none). A remembered answer never asks again.
     */
    fun holderPrompt(screen: Grant, control: Grant, wanted: Boolean, hostCapable: Boolean, controlMemory: Boolean?): HolderPrompt = when {
        screen == Grant.OFF -> HolderPrompt.DENY
        wanted && control == Grant.ASK && hostCapable && controlMemory == null -> HolderPrompt.VIEW_AND_CONTROL
        screen == Grant.ASK -> HolderPrompt.VIEW
        else -> HolderPrompt.NONE
    }

    /** Consent and refusal remembered in memory per peer for this long (a process restart forgets, which is the safe side). */
    const val CONSENT_WINDOW_MS = 10 * 60_000L

    object Consent {
        private val allowedAt = java.util.concurrent.ConcurrentHashMap<String, Long>()
        private val deniedAt = java.util.concurrent.ConcurrentHashMap<String, Long>()
        private fun within(map: Map<String, Long>, id: String, now: Long) = map[id]?.let { now - it in 0 until CONSENT_WINDOW_MS } == true

        fun allowed(id: String, now: Long = android.os.SystemClock.elapsedRealtime()) = within(allowedAt, id, now)
        fun denied(id: String, now: Long = android.os.SystemClock.elapsedRealtime()) = within(deniedAt, id, now)
        fun markAllowed(id: String, now: Long = android.os.SystemClock.elapsedRealtime()) { allowedAt[id] = now; deniedAt.remove(id) }
        fun markDenied(id: String, now: Long = android.os.SystemClock.elapsedRealtime()) { deniedAt[id] = now; allowedAt.remove(id) }
        private val controlAllowedAt = java.util.concurrent.ConcurrentHashMap<String, Long>()
        private val controlDeniedAt = java.util.concurrent.ConcurrentHashMap<String, Long>()

        /** The control answer for this peer: true yes, false no, null none within the window. A denial is never asked again. */
        fun control(id: String, now: Long = android.os.SystemClock.elapsedRealtime()): Boolean? = when {
            within(controlAllowedAt, id, now) -> true
            within(controlDeniedAt, id, now) -> false
            else -> null
        }
        fun markControl(id: String, allowed: Boolean, now: Long = android.os.SystemClock.elapsedRealtime()) {
            if (allowed) { controlAllowedAt[id] = now; controlDeniedAt.remove(id) } else { controlDeniedAt[id] = now; controlAllowedAt.remove(id) }
        }
        fun clear() { allowedAt.clear(); deniedAt.clear(); controlAllowedAt.clear(); controlDeniedAt.clear() }
    }

    /**
     * Neutral `reason` on a holder's `screen-stopped` (additive: any other string renders generically, an old peer ignores it).
     * The holder sends one whenever its capture ends, for any cause.
     */
    const val STOP_DEVICE_LOCKED = "device_locked"
    const val STOP_SYSTEM = "system"
    const val STOP_USER = "user"

    fun stopReason(deviceLocked: Boolean) = if (deviceLocked) STOP_DEVICE_LOCKED else STOP_SYSTEM

    /** A live view whose frames stop for this long shows "Waiting for <peer>" instead of black. */
    const val FRAME_STALL_MS = 5_000L

    fun frameStalled(lastFrameAtMs: Long, nowMs: Long) = lastFrameAtMs > 0 && nowMs - lastFrameAtMs >= FRAME_STALL_MS

    const val REASON_NOT_ALLOWED = "not_allowed"

    /** The desk's `control-denied` for a heartbeat of a lease it no longer holds: ask again, not a refusal. */
    const val REASON_LEASE_EXPIRED = "lease-expired"
    const val REASON_BUSY = "busy"

    /** Sound of a shared screen is asked by the viewer and served by the holder only while the holder's screen is the video. */
    fun audioMayStart(neutral: Boolean, shareLive: Boolean): Boolean = !neutral || shareLive

    /**
     * A desktop viewer's `audio-request {phone-to-desk, source:system}` that arrived while the share was still starting is held and
     * answered when `screen-ready` goes out: null = start the sound on the share's projection, else the `audio-denied` reason.
     */
    fun heldAudioAnswer(shareLive: Boolean, micPermission: Boolean): String? = when {
        !shareLive -> "no_share"
        !micPermission -> "permission"
        else -> null
    }

    /** Audio `direction` on a same-kind link: `you` in a request (the recipient's sound), `me` in audio-ready (the sender's own). */
    const val AUDIO_YOU = "you"
    const val AUDIO_ME = "me"

    /** This device's audio direction (old names: DESK_TO_PHONE = this device hears) as sent to a phone or tablet. */
    fun audioWire(local: String) = if (local == WebRtcRemoteSessionControlMessage.DESK_TO_PHONE) AUDIO_YOU else AUDIO_ME

    /** A phone or tablet's `you`/`me` as this device's old-name direction; any other value unchanged. */
    fun audioLocal(wire: String?): String? = when (wire) {
        AUDIO_YOU -> WebRtcRemoteSessionControlMessage.PHONE_TO_DESK
        AUDIO_ME -> WebRtcRemoteSessionControlMessage.DESK_TO_PHONE
        else -> wire
    }
}
