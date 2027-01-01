/*
 * SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only OR LicenseRef-KDE-Accepted-GPL
 */
package org.desklink.mobile.plugins.screen

import org.desklink.mobile.ui.compose.components.DeskToast
import android.content.Intent
import android.util.Log
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import org.desklink.mobile.NetworkPacket
import org.desklink.mobile.R
import org.desklink.mobile.plugins.Plugin
import org.desklink.mobile.plugins.PluginFactory.LoadablePlugin
import org.desklink.mobile.protocol.desklinkv9.DeskLinkProtocol
import org.desklink.mobile.ui.compose.sessionPasswordLockedMessage
import org.desklink.mobile.webrtc.SessionPasswordDenial
import org.webrtc.VideoFrame
import org.webrtc.VideoSink
import org.webrtc.VideoTrack
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.atomic.AtomicBoolean

@LoadablePlugin
class ScreenControlPlugin : Plugin() {
    var remoteControlEnabled by mutableStateOf(false)
        private set

    /** The desktop refused control: the screen stops asking by itself until the person asks again (a menu entry), never a 3-second loop. */
    var remoteControlRefused by mutableStateOf(false)
        private set

    /** Why the computer refused control, while it is refused; null otherwise. Shown once per distinct reason. */
    var controlDenial by mutableStateOf<String?>(null)
        private set

    /** True once a frame of the current view has reached a renderer. */
    var remoteLive by mutableStateOf(false)
        private set

    /** How many screens the desktop shares; above one, the view can switch. */
    var remoteScreenCount by mutableStateOf(1)
    /** Which of the computer's screens is showing (0-based); a desktop that does not say starts at 0 and the phone counts its own switches. */
    var remoteScreenIndex by mutableStateOf(0)

    /** F2: what the desk is showing — "extend" (a virtual monitor of this view's size) or "mirror". */
    var remoteDisplay by mutableStateOf(ScreenDisplay.MIRROR)
        private set

    /** F2: the desk could not add a display; a one-off notice for the screen (then cleared). */
    var extendNotice by mutableStateOf<String?>(null)

    /** The desktop's latest text-focus report: the remote screen raises the
     * phone keyboard for an editable one and drops it for one that is not.
     * Every report is a new value, so a second "editable" (another field, or a
     * click into the same one after Back put the keyboard away) raises the
     * keyboard again: a plain Boolean stayed `true` and nothing reacted. */
    var desktopTextFocus by mutableStateOf(DesktopTextFocus())
        private set

    fun onDesktopTextFocus(editable: Boolean) {
        desktopTextFocus = desktopTextFocus.next(editable)
    }

    /** The desktop's own coordinate space (its `screen-ready`), which input must
     * be mapped into. Zero until the desktop has reported it. */
    /** The holder's neutral `control-denied` code behind [controlDenial] (`accessibility_off`, `not_allowed`, `not_supported`), when it sent one. */
    var controlDenialCode by mutableStateOf<String?>(null)

    var remoteScreenWidth by mutableStateOf(0)
        private set
    var remoteScreenHeight by mutableStateOf(0)
        private set

    /** The desktop refused a request for want of its session password: the screen asks for it,
     * clears this, and repeats the request. */
    var passwordPrompt by mutableStateOf<PasswordPrompt?>(null)

    /** The certificate of another full-control helper than the one remembered for this computer: the viewer asks the person about it. */
    var changedHelper by mutableStateOf<ByteArray?>(null)

    /** Full control's helper itself said that one of Windows' own screens is shown (the lock screen, a permission prompt). */
    var windowsScreen by mutableStateOf(false)

    /** Full control ended while the screen is shown: said once, for the input is not sealed any more. */
    var fullControlEnded by mutableStateOf(false)

    /** [control]: the refused request was for control, not the view. */
    data class PasswordPrompt(val wrong: Boolean, val control: Boolean)
    private val frameSeen = AtomicBoolean(false)
    @Volatile
    private var phoneCaptureRequested = false
    @Volatile
    private var promptedAt: Long? = null
    @Volatile
    private var screenSessionActive = false
    override val displayName: String
        get() = context.getString(R.string.pref_plugin_screen_control)

    override val description: String
        get() = context.getString(R.string.pref_plugin_screen_control_desc)

    override fun onCreate(): Boolean {
        current[device.deviceId] = this
        return true
    }

    override fun onDestroy() {
        if (current[device.deviceId] === this) current.remove(device.deviceId)
        // Plugins are unloaded when the computer goes out of reach, and a share then waits for it to come back: the closing connection
        // decides that, on a thread of its own, so "not kept yet" here does not mean "over". Unpairing ends the share by itself.
        if (!device.isPluginEnabled(pluginKey)) stopCaptureIfMine()
        phoneCaptureRequested = false
        screenSessionActive = false
        // Not the remote track: it belongs to the WebRTC peer, which delivers
        // it once, at negotiation. Plugins are reloaded right after the
        // handover, so clearing it here wiped every desktop picture before it
        // started — frames decoded, renderer never fed. The coordinator clears
        // it when the peer closes.
        // Nor the status: an open viewer still shows why its view ended, and it is every device's (another one unloading
        // blanked it, which the viewer took for "connecting" and showed a spinner for good).
        resetView()
        super.onDestroy()
    }

    /**
     * Installs the current authenticated desktop video track for the screen UI.
     *
     * A track arriving is **not** a picture: it is delivered once per peer, at
     * negotiation time, long before anything is captured. "Live" is claimed only
     * when a frame actually reaches a renderer ([noteRemoteFrame]).
     */
    fun onRemoteVideoTrack(track: VideoTrack) {
        val id = device.deviceId
        synchronized(remoteVideoLock) {
            // Per computer: a second paired computer's track must not take this one's renderers, and its peer closing must
            // not blank this one's picture (the track and the viewers were once one shared field for the whole app).
            remoteVideoTracks[id]?.let { oldTrack ->
                viewersOf(id).forEach { runCatching { oldTrack.removeSink(it.forwarding) } }
            }
            remoteVideoTracks[id] = track
            val waiting = viewersOf(id)
            Log.i(TAG, "Desktop video track installed (${track.id()}), ${waiting.size} renderer(s) waiting")
            waiting.forEach { viewer ->
                runCatching { track.addSink(viewer.forwarding) }
                    .onFailure { Log.w(TAG, "Could not attach a renderer to the desktop track", it) }
            }
        }
    }

    /** Attaches a native WebRTC renderer to the current remote video track. */
    fun attachRemoteVideoSink(sink: VideoSink) {
        synchronized(remoteVideoLock) {
            // Attached twice (it was, on every open), a second forwarder replaced the first in the map while the
            // first stayed on the track: each frame drawn twice, and the first left feeding a released renderer.
            if (remoteVideoSinks.containsKey(sink)) return
            // The renderer outlives this plugin when the link drops and comes back (the device's plugins are rebuilt while it is
            // out of reach, the viewer stays open): each frame is told to the plugin the device has now, or the live one never
            // saw a frame and said "Connecting" over a moving picture, and never asked for control.
            val id = device.deviceId
            val forwardingSink = SizeTrackingVideoSink(sink) { (of(id) ?: this).noteRemoteFrame() }
            remoteVideoSinks[sink] = Viewer(id, forwardingSink)
            val track = remoteVideoTracks[id]
            Log.i(TAG, "Renderer attached; desktop track ${if (track == null) "not yet installed" else "present"}")
            // A track from a peer that has since closed is disposed; touching it
            // throws, and this runs on the UI thread.
            track?.let {
                runCatching { it.addSink(forwardingSink) }
                    .onFailure { Log.w(TAG, "Could not attach a renderer to the desktop track", it) }
            }
        }
    }

    /** Detaches a renderer and stops forwarding frames to it. */
    fun detachRemoteVideoSink(sink: VideoSink) {
        synchronized(remoteVideoLock) {
            remoteVideoSinks.remove(sink)?.let { viewer ->
                remoteVideoTracks[viewer.deviceId]?.let { runCatching { it.removeSink(viewer.forwarding) } }
            }
        }
    }

    fun clearRemoteVideoTrack() {
        val id = device.deviceId
        synchronized(remoteVideoLock) {
            remoteVideoTracks.remove(id)?.let { track ->
                viewersOf(id).forEach { runCatching { track.removeSink(it.forwarding) } }
            }
        }
    }

    /** The viewer's state for a screen asked of a phone or tablet (null for a desktop, or before asking). */
    var viewerState by mutableStateOf<org.desklink.mobile.webrtc.ScreenViewerState?>(null)
        private set

    /** A phone or tablet offered its screen (`offer-view`): shown, never acted on; the person taps View to ask. */
    var offeredBy by mutableStateOf<String?>(null)
        private set

    /** Why the peer ended the share (its neutral `reason` code); null when it gave none. */
    var viewerReason by mutableStateOf<String?>(null)
        private set

    fun onViewerState(state: org.desklink.mobile.webrtc.ScreenViewerState?, reason: String? = null) {
        if (reason != viewerReason) viewerReason = reason
        if (state == viewerState) return
        viewerState = state
    }

    /** [android.os.SystemClock.elapsedRealtime] of the latest frame that reached a renderer; 0 before one. */
    @Volatile
    var lastFrameAt = 0L
        private set

    fun onScreenOffered(name: String) {
        offeredBy = name
        val message = context.getString(R.string.screen_offered_by, name)
        android.os.Handler(android.os.Looper.getMainLooper()).post { DeskToast.show(context, message, false) }
    }

    fun clearOffer() { offeredBy = null }

    /** The view ended: a frame still on its way must not bring it back and cover the reason with "Waiting". */
    @Volatile private var viewOver = false

    /** First frame of the current view reached a renderer. */
    private fun noteRemoteFrame() {
        if (viewOver) return
        lastFrameAt = android.os.SystemClock.elapsedRealtime()
        if (frameSeen.compareAndSet(false, true)) {
            Log.i(TAG, "First desktop frame ${viewRequestedAt?.let { ViewWait.clockMs() - it } ?: -1} ms after the view request")
            remoteLive = true
            org.desklink.mobile.BackgroundService.instance?.recheckPowerLease()
            latestStatus = context.getString(R.string.remote_screen_connected)
        }
    }

    /** When the current view request went out ([ViewWait.clockMs]), for [ViewWait]; null before one. */
    var viewRequestedAt by mutableStateOf<Long?>(null)
        private set

    fun onRemoteScreenRequesting() {
        remoteControlEnabled = false
        viewOver = false
        resetView()
        viewRequestedAt = ViewWait.clockMs()
        latestStatus = context.getString(R.string.remote_screen_requesting)
    }

    /** The desktop reports it has started capturing. This is a control-plane
     * claim, not a picture, and carries the desktop's own coordinate space. */
    fun onExtendUnsupported() {
        remoteDisplay = ScreenDisplay.MIRROR
        extendNotice = context.getString(R.string.remote_extend_unsupported, device.name)
    }

    fun onRemoteScreenReady(width: Int?, height: Int?, screenCount: Int? = null, display: String? = null, screenIndex: Int? = null) {
        remoteDisplay = if (display == ScreenDisplay.EXTEND) ScreenDisplay.EXTEND else ScreenDisplay.MIRROR
        if (width != null && height != null) {
            remoteScreenWidth = width
            remoteScreenHeight = height
        }
        if (screenCount != null) remoteScreenCount = screenCount
        if (screenIndex != null) remoteScreenIndex = screenIndex
        viewOver = false
        if (!frameSeen.get()) {
            latestStatus = context.getString(R.string.remote_screen_waiting_frame)
        }
    }

    /** The computer is locked: asking for control goes on meanwhile and must not hide it. */
    val pausedByLock get() = latestStatus == context.getString(R.string.remote_screen_paused)

    fun onRemoteControlRequesting() {
        if (!pausedByLock) latestStatus = context.getString(R.string.remote_control_requesting)
    }

    fun onRemoteControlGranted() {
        controlDenialCode = null
        remoteControlEnabled = true
        remoteControlRefused = false
        controlDenial = null
        latestStatus = context.getString(R.string.remote_control_enabled)
    }

    /**
     * The computer refused control. A grant already held wins over a denial (the answer to an
     * earlier, repeated request arriving late), and the same refusal is announced once.
     */
    fun onRemoteControlDenied(reason: String?, code: String? = null) {
        if (remoteControlEnabled) return
        // The holder's answer to "Set up control" is `accessibility_off`, sent as it put up its prompt: said as asked, not as a new refusal.
        if (stillWaitingFor(controlDenialCode, code)) {
            controlDenialCode = code
            val asked = context.getString(R.string.remote_control_prompted_there, device.name)
            controlDenial = asked
            latestStatus = asked
            return
        }
        controlDenialCode = code
        val text = reason?.takeIf(String::isNotBlank) ?: context.getString(R.string.remote_control_denied)
        if (remoteControlRefused && controlDenial == text) return
        remoteControlRefused = true
        // The computer's own words stay out of the UI (a plain sentence is shown) but not out of the log.
        if (org.desklink.mobile.BuildConfig.DEBUG) Log.d(TAG, "Control refused by the computer: ${reason ?: "(no reason)"}")
        controlDenial = text
        // Never the computer's own words (they are its notes, not ours): a plain sentence.
        latestStatus = if (reason.isNullOrBlank()) text else context.getString(R.string.remote_control_denied_reason)
    }

    /** The phone could not ask (no live view yet, link not ready): not a refusal, so nothing sticks and asking goes on. */
    fun onRemoteControlUnavailable() {
        if (!remoteControlEnabled && !pausedByLock) latestStatus = context.getString(R.string.remote_control_requesting)
    }

    /** A view or control request was refused for the session password. A lockout is only shown:
     * no prompt until it has passed. */
    fun onPasswordDenied(denial: SessionPasswordDenial, control: Boolean) {
        remoteControlEnabled = false
        if (!control) resetView()
        if (denial is SessionPasswordDenial.Locked) {
            passwordPrompt = null
            latestStatus = sessionPasswordLockedMessage(context, denial.seconds)
        } else {
            if (denial == SessionPasswordDenial.Wrong) org.desklink.mobile.ui.SessionGate.forget(context, device.deviceId)
            passwordPrompt = PasswordPrompt(wrong = denial == SessionPasswordDenial.Wrong, control = control)
            latestStatus = context.getString(R.string.session_password_needed)
        }
    }

    /** Control ended but the view is still there. */
    fun onRemoteControlStopped() {
        remoteControlEnabled = false
        latestStatus = context.getString(
            if (frameSeen.get()) R.string.remote_screen_connected else R.string.remote_screen_waiting_frame,
        )
    }

    fun onRemotePaused() {
        remoteControlEnabled = false
        latestStatus = context.getString(R.string.remote_screen_paused)
    }

    /** The view is over (released, denied, failed, or the connection went). */
    fun onRemoteSessionEnded(reason: String? = null) {
        viewOver = true
        remoteControlEnabled = false
        resetView()
        latestStatus = reason?.takeIf(String::isNotBlank)
            ?: context.getString(R.string.remote_screen_stopped)
    }

    /** The WebRTC peer carrying the phone's capture is gone, and its capturer
     * with it. Left as it was, the service kept running and the plugin still
     * thought capture was live — so the next request from the desktop was
     * skipped: no prompt, no picture, "waiting" forever. */
    fun onCapturePeerClosed(kept: Boolean = false) {
        // [kept]: the capture waits for the next connection (ParkedScreen), and the service with its Stop stays up with it.
        if (!kept) stopCaptureIfMine()
        phoneCaptureRequested = false
        promptedAt = null
        screenSessionActive = false
    }

    fun onRemoteViewFailed(reason: String?) {
        // The desk answers this phone's own Share screen with "busy" while another session runs.
        if (reason == REASON_BUSY) {
            val message = context.getString(R.string.screen_offer_busy, device.name)
            android.os.Handler(android.os.Looper.getMainLooper()).post {
                DeskToast.show(context, message, true)
            }
            onRemoteSessionEnded(message)
            return
        }
        onRemoteSessionEnded(
            reason?.takeIf(String::isNotBlank) ?: context.getString(R.string.remote_screen_error),
        )
    }

    /** Nothing answered a request in time; the user must act on the desktop. */
    fun onRemoteRequestTimedOut(control: Boolean) {
        if (!control) resetView()
        remoteControlEnabled = false
        latestStatus = context.getString(
            if (control) R.string.remote_control_timeout else R.string.remote_screen_timeout,
        )
    }

    /** The person asked for control again. */
    fun askControlAgain() { remoteControlRefused = false }

    /**
     * The person pressed "Ask <holder> to turn it on" on a live share: the holder was asked for control on that share and shows its
     * person what to turn on. Said here as waiting (never as view only with nothing happening); control comes by itself when allowed.
     */
    fun onControlAskSent(holderName: String) {
        if (remoteControlEnabled) return
        remoteControlRefused = true // no automatic asking meanwhile: the holder answers this one
        controlDenialCode = CODE_WAITING
        val waiting = context.getString(R.string.remote_control_waiting_accessibility, holderName)
        controlDenial = waiting
        latestStatus = waiting
    }

    private fun resetView() {
        changedHelper = null
        windowsScreen = false
        fullControlEnded = false
        remoteControlRefused = false
        controlDenial = null
        desktopTextFocus = DesktopTextFocus()
        frameSeen.set(false)
        lastFrameAt = 0L
        remoteLive = false
        org.desklink.mobile.BackgroundService.instance?.recheckPowerLease()
        remoteScreenWidth = 0
        remoteScreenHeight = 0
    }

    override fun onPacketReceived(np: NetworkPacket): Boolean {
        when (np.type) {
            PACKET_TYPE_SCREEN_REQUEST -> {
                if (np.getString("role", "") == ROLE_PHONE_SCREEN) {
                    askForCapture(np.getBoolean(OFFERED_FIELD, false), capturing = phoneCaptureRequested)
                }
            }
            PACKET_TYPE_SCREEN_READY -> {
                screenSessionActive = true
                latestStatus = context.getString(R.string.remote_screen_connected)
            }
            PACKET_TYPE_SCREEN_ERROR -> {
                latestStatus = np.getString("message", context.getString(R.string.remote_screen_error))
            }
            PACKET_TYPE_SCREEN_STOP -> {
                // `screen.request` carries a `role`; `screen.stop` historically
                // did not, so stopping either direction stopped both. Closing
                // the desktop-screen viewer therefore killed the phone's own
                // MediaProjection capture — which cannot resume without the
                // user granting Android's consent dialog again.
                //
                // `WebRtcSessionCoordinator` already gets this right for the
                // control-plane path by checking the previous direction; this
                // is the same rule for the packet path. A stop with no role is
                // an older peer, and still stops both.
                val role = np.getString("role", "")
                if (role != ROLE_DESKTOP_SCREEN) {
                    stopCaptureIfMine()
                    phoneCaptureRequested = false
                }
                screenSessionActive = false
                remoteControlEnabled = false
                latestStatus = context.getString(R.string.remote_screen_stopped)
            }
        }
        return np.type in SCREEN_PACKET_TYPES
    }

    fun requestDesktopScreen(
        maxDimension: Int = DEFAULT_MAX_DIMENSION,
        fps: Int = DEFAULT_FPS,
        quality: Int = DEFAULT_QUALITY
    ) {
        screenSessionActive = true
        viewOver = false
        remoteControlEnabled = false
        latestStatus = context.getString(R.string.remote_screen_requesting)
        device.sendPacket(
            createScreenRequestPacket(
                role = ROLE_DESKTOP_SCREEN,
                maxDimension = maxDimension,
                fps = fps,
                quality = quality
            )
        )
    }

    /**
     * The phone's capture serves one desk ([PhoneScreenCaptureService.sharingDeviceId]); only that desk's plugin ends it. Another
     * desk's unload or peer close used to stop it too, and the person had to consent again (a projection grant is single use).
     */
    private fun stopCaptureIfMine() {
        if (PhoneScreenCaptureService.sharingDeviceId == device.deviceId) {
            context.stopService(Intent(context, PhoneScreenCaptureService::class.java))
        }
    }

    fun stopScreen() {
        if (screenSessionActive) {
            device.sendPacket(NetworkPacket(PACKET_TYPE_SCREEN_STOP))
        }
        stopCaptureIfMine()
        phoneCaptureRequested = false
        screenSessionActive = false
    }

    /**
     * A desk asks to see this phone's screen. [capturing] is whether the capture really runs (the transport's word, from the
     * coordinator): a flag of this plugin's own used to say "already sharing" after the share had been stopped by the phone's
     * own Desk screen or a reconnect, and every later ask from the desk was ignored with nothing shown (owner, 11-14).
     */
    fun askForCapture(offered: Boolean, capturing: Boolean, withControl: Boolean = false) {
        if (capturing) return
        // One projection serves one desk: another desk's ask is answered busy now, not after two prompts the person taps for nothing.
        PhoneScreenCaptureService.sharingDeviceId?.takeIf { it != device.deviceId }?.let {
            org.desklink.mobile.helpers.ThreadHelper.execute {
                runCatching { org.desklink.mobile.DeskLinkApplication.getInstance().reportWebRtcScreenCaptureFailure(device.deviceId, REASON_BUSY) }
            }
            return
        }
        phoneCaptureRequested = false
        screenSessionActive = true
        promptForCapture(offered, withControl)
    }

    /** The desk's ask (heads-up and pop-up) is moot: a share that ended or failed must not leave an Allow that ends in nothing. */
    private fun dismissAsk() {
        cancelAsk(context, device.deviceId)
        ScreenAskActivity.finishFor(device.deviceId)
    }

    /** The share ended, however (the phone's own stop, End, a reconnect): the next ask from a desk prompts again. */
    fun onPhoneCaptureEnded() {
        dismissAsk()
        phoneCaptureRequested = false
        promptedAt = null
    }

    /**
     * A desk's ask: a pop-up over whatever is open ([ScreenAskActivity]) when Android lets this app start one from the
     * background ([askRoute]); otherwise, and whenever the pop-up did not come up, the heads-up notification with Allow and
     * Not now. A locked or sleeping phone gets that notification on its lock screen like any other, never a full-screen
     * intent (Play grants it to calling and alarm apps only), so the ask can time out unseen. Offered from this phone's own Share screen, the
     * person is already in the app: Android's consent prompt at once. One per desk, gone when answered or after
     * [PROMPT_TIMEOUT_MS] (the desk's own wait).
     */
    private fun promptForCapture(offered: Boolean, withControl: Boolean = false) {
        val now = android.os.SystemClock.elapsedRealtime()
        // Not twice within the window: a second prompt would stack on the first.
        if (promptedAt?.let { now - it < PROMPT_PENDING_MS } == true) {
            if (ScreenAskActivity.showing != device.deviceId) postAsk(AskRoute.NOTICE, withControl)
            return
        }
        promptedAt = now
        val route = askRoute(
            inFront = org.desklink.mobile.helpers.LifecycleHelper.isInForeground,
            overlayAllowed = android.provider.Settings.canDrawOverlays(context),
            companion = hasCompanionAssociation(context),
        )
        Log.i(TAG, "The desk asks to see this screen: $route")
        // Android's sheet at once (offered here, or consented within the window), but only where Android lets this app
        // start it: from the background (a desk asking again while the person is in another app) the start is dropped
        // without a word. The heads-up then, whose Allow opens the same sheet.
        if (route != AskRoute.POPUP) return postAsk(route, withControl)
        if (offered) {
            runCatching { context.startActivity(projectionIntent(context, device.deviceId)) }
                .onFailure { Log.w(TAG, "Could not open the screen-sharing prompt", it) }
            return
        }
        runCatching { context.startActivity(askIntent(context, device.deviceId, withControl)) }
            .onFailure { Log.w(TAG, "Could not open the screen-sharing pop-up", it) }
        // Android may refuse a background start without a word: the notification then, unless the pop-up is up.
        android.os.Handler(android.os.Looper.getMainLooper()).postDelayed({
            if (!ScreenAskActivity.shownSince(device.deviceId, now) && promptedAt == now) postAsk(AskRoute.NOTICE, withControl)
        }, POPUP_GRACE_MS)
    }

    private fun postAsk(route: AskRoute, withControl: Boolean = false) {
        // Notifications off: nobody can see the ask, so the desk is told now, not after its own minute.
        if (org.desklink.mobile.helpers.RequestReach.check(context, org.desklink.mobile.helpers.NotificationHelper.Channels.REQUESTS) ==
            org.desklink.mobile.helpers.RequestReach.Verdict.NOTIFICATIONS_OFF
        ) {
            Log.w(TAG, "The screen-sharing ask was not shown: notifications are off")
            promptedAt = null
            val id = device.deviceId
            org.desklink.mobile.helpers.ThreadHelper.execute {
                runCatching { org.desklink.mobile.DeskLinkApplication.getInstance().reportWebRtcScreenCaptureFailure(id, REASON_NOTIFICATIONS_OFF) }
            }
            return
        }
        @android.annotation.SuppressLint("MissingPermission")
        fun post() = androidx.core.app.NotificationManagerCompat.from(context).notify(
            askTag(device.deviceId), PROMPT_NOTIFICATION_ID,
            askNotice(context, device.deviceId, device.name, withControl),
        )
        runCatching { post() }.onFailure { Log.w(TAG, "The screen-sharing prompt could not be shown (${it.javaClass.simpleName})") }
    }

    fun onPhoneCapturePermissionFinished(granted: Boolean) {
        // Android's consent result is single use (API 34+): it cannot be kept for the next share. What is kept, for
        // ScreenExchange.CONSENT_WINDOW_MS, is that the person just said yes, so DeskLink's own prompt does not repeat.
        if (granted) org.desklink.mobile.webrtc.ScreenExchange.Consent.markAllowed(device.deviceId)
        promptedAt = null
        phoneCaptureRequested = granted
        screenSessionActive = granted
        if (!granted) {
            latestStatus = context.getString(R.string.remote_screen_error)
        }
    }

    /**
     * MediaProjection can be revoked by lock screen, system privacy controls,
     * or process lifecycle without unpairing the DeskLink device. Reset only
     * the capture state so the user can explicitly request fresh Android
     * consent after unlock; do not leave the plugin stuck as "requested".
     */
    fun onPhoneCaptureStopped(reason: String) {
        dismissAsk()
        phoneCaptureRequested = false
        screenSessionActive = false
        latestStatus = reason.ifBlank { context.getString(R.string.remote_screen_error) }
    }

    /** Not now on a desk's ask. Not exported: no other app may answer for the person. */
    class AskReceiver : android.content.BroadcastReceiver() {
        override fun onReceive(context: android.content.Context, intent: Intent) {
            val deviceId = intent.getStringExtra(EXTRA_DEVICE) ?: return
            if (intent.action == ACTION_NOT_NOW) declined(context, deviceId)
        }
    }

    override val supportedPacketTypes: Array<String> = SCREEN_PACKET_TYPES
    override val outgoingPacketTypes: Array<String> = SCREEN_PACKET_TYPES

    /** How a desk's ask reaches the person. */
    enum class AskRoute { POPUP, NOTICE }

    companion object {
        /** [controlDenialCode] while the holder was asked to turn control on and has not answered with a grant (local, never on the wire). */
        const val CODE_WAITING = "waiting"

        /** A denial that only repeats what the holder was just asked to fix: "it was asked", with Set up control as the retry. */
        @JvmStatic
        fun stillWaitingFor(current: String?, incoming: String?): Boolean =
            current == CODE_WAITING && incoming == org.desklink.mobile.webrtc.ScreenExchange.REASON_ACCESSIBILITY_OFF

        private const val TAG = "DeskLink/ScreenControl"
        const val PACKET_TYPE_SCREEN_REQUEST = DeskLinkProtocol.PACKET_TYPE_SCREEN_REQUEST
        const val PACKET_TYPE_SCREEN_READY = DeskLinkProtocol.PACKET_TYPE_SCREEN_READY
        const val PACKET_TYPE_SCREEN_STOP = DeskLinkProtocol.PACKET_TYPE_SCREEN_STOP
        const val PACKET_TYPE_SCREEN_ERROR = DeskLinkProtocol.PACKET_TYPE_SCREEN_ERROR

        const val ROLE_PHONE_SCREEN = "phone-screen"

        /** Local-only flag on the synthesised request: the share was offered from this phone. */
        const val OFFERED_FIELD = "offeredHere"
        const val REASON_BUSY = "busy"
        const val PROMPT_NOTIFICATION_ID = 1702
        private const val PROMPT_PENDING_MS = 30_000L

        /** The prompt goes after this long; the desk stops waiting then too (`remote_control::ASK_WAIT`). */
        const val PROMPT_TIMEOUT_MS = 60_000L

        /** `reason` of the `screen-error` sent for "Not now" (the desk says "Not allowed on <phone>"). */
        const val REASON_DECLINED = "declined"
        const val REASON_NOTIFICATIONS_OFF = "notifications_off"

        const val ACTION_NOT_NOW = "org.desklink.mobile.screen.NOT_NOW"
        const val EXTRA_DEVICE = "deviceId"

        @JvmStatic
        fun askTag(deviceId: String) = "screen-ask-$deviceId"

        /** How long a pop-up started from the background has to appear before the notification is posted instead. */
        private const val POPUP_GRACE_MS = 1_500L

        /**
         * Pure. A pop-up when Android lets this app start an activity from the background: it is in front, it may draw over
         * other apps (the person granted Display over other apps), or it has a companion-device association. Otherwise
         * a heads-up notification (high-importance channel) with Allow and Not now. Never a full-screen intent: Play
         * grants USE_FULL_SCREEN_INTENT to calling and alarm apps only.
         */
        @JvmStatic
        fun askRoute(inFront: Boolean, overlayAllowed: Boolean, companion: Boolean): AskRoute = when {
            inFront || overlayAllowed || companion -> AskRoute.POPUP
            else -> AskRoute.NOTICE
        }

        private fun hasCompanionAssociation(context: android.content.Context): Boolean {
            if (android.os.Build.VERSION.SDK_INT < 26) return false
            return runCatching {
                val manager = context.getSystemService(android.companion.CompanionDeviceManager::class.java) ?: return false
                if (android.os.Build.VERSION.SDK_INT >= 33) manager.myAssociations.isNotEmpty()
                else @Suppress("DEPRECATION") manager.associations.isNotEmpty()
            }.getOrDefault(false)
        }

        @JvmStatic
        fun askIntent(context: android.content.Context, deviceId: String, withControl: Boolean = false): Intent =
            Intent(context, ScreenAskActivity::class.java)
                .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
                .putExtra(ScreenAskActivity.EXTRA_DEVICE_ID, deviceId)
                .putExtra(ScreenAskActivity.EXTRA_WITH_CONTROL, withControl)

        @JvmStatic
        fun cancelAsk(context: android.content.Context, deviceId: String) =
            androidx.core.app.NotificationManagerCompat.from(context).cancel(askTag(deviceId), PROMPT_NOTIFICATION_ID)

        @JvmStatic
        fun projectionIntent(context: android.content.Context, deviceId: String, control: Boolean? = null): Intent =
            Intent(context, ScreenProjectionActivity::class.java)
                .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
                .putExtra(ScreenProjectionActivity.EXTRA_DEVICE_ID, deviceId)
                .also { i -> control?.let { i.putExtra(ScreenProjectionActivity.EXTRA_CONTROL_ANSWER, it) } }

        /** "<desk> wants to see your screen" with Allow (Android's own consent prompt next) and Not now. */
        @JvmStatic
        fun askNotice(
            context: android.content.Context,
            deviceId: String,
            deskName: String,
            withControl: Boolean = false,
        ): android.app.Notification {
            val code = askTag(deviceId).hashCode()
            val flags = android.app.PendingIntent.FLAG_UPDATE_CURRENT or android.app.PendingIntent.FLAG_IMMUTABLE
            val allow = android.app.PendingIntent.getActivity(context, code, projectionIntent(context, deviceId, control = true.takeIf { withControl }), flags)
            val viewOnly = android.app.PendingIntent.getActivity(context, code + 2, projectionIntent(context, deviceId, control = false), flags)
            val notNow = android.app.PendingIntent.getBroadcast(
                context, code + 1,
                Intent(context, AskReceiver::class.java).setAction(ACTION_NOT_NOW).putExtra(EXTRA_DEVICE, deviceId),
                flags,
            )
            val text = if (withControl) context.getString(R.string.screen_control_prompt_text, deskName) else context.getString(R.string.screen_share_prompt_text)
            val builder = androidx.core.app.NotificationCompat.Builder(context, org.desklink.mobile.helpers.NotificationHelper.Channels.REQUESTS)
                .setSmallIcon(R.drawable.ic_notification)
                .setContentTitle(context.getString(if (withControl) R.string.screen_control_prompt_title else R.string.screen_share_prompt_title, deskName))
                .setContentText(text)
                .setStyle(androidx.core.app.NotificationCompat.BigTextStyle().bigText(text))
                // Heads-up: the channel is high importance; this is the same for Android 7.
                .setPriority(androidx.core.app.NotificationCompat.PRIORITY_HIGH)
                .setContentIntent(allow)
                .addAction(
                    androidx.core.app.NotificationCompat.Action.Builder(0, context.getString(if (withControl) R.string.screen_control_prompt_allow else R.string.screen_share_prompt_allow), allow)
                        // Never from the lock screen without unlocking: the desk would see this phone.
                        .setAuthenticationRequired(true)
                        .build(),
                )
                .also { b ->
                    if (withControl) b.addAction(
                        androidx.core.app.NotificationCompat.Action.Builder(0, context.getString(R.string.screen_control_prompt_view_only), viewOnly)
                            .setAuthenticationRequired(true)
                            .build(),
                    )
                }
                .addAction(0, context.getString(R.string.screen_share_prompt_not_now), notNow)
                .setAutoCancel(true)
                .setTimeoutAfter(PROMPT_TIMEOUT_MS)
            return builder.build()
        }

        /** "Not now": the prompt goes and the desk hears it was declined (it stops waiting and says so). */
        @JvmStatic
        fun declined(context: android.content.Context, deviceId: String) {
            cancelAsk(context, deviceId)
            // Not asked again this session (ScreenExchange.holderPlan: a repeat is refused as not_allowed).
            org.desklink.mobile.webrtc.ScreenExchange.Consent.markDenied(deviceId)
            val app = org.desklink.mobile.DeskLinkApplication.getInstance()
            app.getDevicePlugin(deviceId, ScreenControlPlugin::class.java)?.onPhoneCaptureEnded()
            org.desklink.mobile.helpers.ThreadHelper.execute {
                runCatching { app.reportWebRtcScreenCaptureFailure(deviceId, REASON_DECLINED) }
            }
        }
        const val ROLE_DESKTOP_SCREEN = "desktop-screen"
        const val DEFAULT_MAX_DIMENSION = 1280
        const val DEFAULT_FPS = 6
        const val DEFAULT_QUALITY = 60
        var latestFrameWidth: Int by mutableStateOf(1280)
            private set

        var latestFrameHeight: Int by mutableStateOf(720)
            private set

        var latestStatus: String by mutableStateOf("")
            private set

        /** The view could not be asked for: the device is out of reach, so it has no plugin to say it. */
        fun unreachable(why: String) { latestStatus = why }

        /** Each device's loaded plugin, as Compose state. */
        private val current = androidx.compose.runtime.mutableStateMapOf<String, ScreenControlPlugin>()

        /**
         * The device's plugin now. The desk screen reads it through this, so a plugin rebuilt after a reconnect (the device
         * was out of reach for a moment) recomposes the screen: read through the device it was not state, and the screen kept
         * the old plugin, its "Connecting" and no control, over a picture that was moving.
         */
        fun of(deviceId: String?): ScreenControlPlugin? = deviceId?.let { current[it] }

        private val remoteVideoLock = Any()
        private val remoteVideoTracks = ConcurrentHashMap<String, VideoTrack>()

        /** A renderer shown for one computer, and the forwarder that feeds it that computer's frames. */
        private class Viewer(val deviceId: String, val forwarding: VideoSink)
        private val remoteVideoSinks = ConcurrentHashMap<VideoSink, Viewer>()
        private fun viewersOf(deviceId: String) = remoteVideoSinks.values.filter { it.deviceId == deviceId }

        private class SizeTrackingVideoSink(
            private val downstream: VideoSink,
            private val onFrameArrived: () -> Unit,
        ) : VideoSink {
            override fun onFrame(frame: VideoFrame) {
                latestFrameWidth = frame.rotatedWidth
                latestFrameHeight = frame.rotatedHeight
                onFrameArrived()
                downstream.onFrame(frame)
            }
        }

        val SCREEN_PACKET_TYPES = arrayOf(
            PACKET_TYPE_SCREEN_REQUEST,
            PACKET_TYPE_SCREEN_READY,
            PACKET_TYPE_SCREEN_STOP,
            PACKET_TYPE_SCREEN_ERROR
        )

        fun createScreenRequestPacket(
            role: String,
            maxDimension: Int,
            fps: Int,
            quality: Int
        ): NetworkPacket {
            return NetworkPacket(PACKET_TYPE_SCREEN_REQUEST).apply {
                this["role"] = role
                this["maxDimension"] = maxDimension
                this["fps"] = fps
                this["quality"] = quality
            }
        }
    }
}

/** One text-focus report from the desktop; [serial] tells repeated reports apart. */
data class DesktopTextFocus(val editable: Boolean = false, val serial: Int = 0) {
    fun next(editable: Boolean) = DesktopTextFocus(editable, serial + 1)
}
