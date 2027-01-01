/*
 * SPDX-FileCopyrightText: 2014 Ahmed I. Khalil <ahmedibrahimkhali@gmail.com>
 * SPDX-FileCopyrightText: 2026 DeskLink contributors
 *
 * SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only OR LicenseRef-KDE-Accepted-GPL
 */
package org.desklink.mobile.plugins.mousepad

import org.desklink.mobile.ui.compose.components.DeskToast
import android.content.Intent
import org.desklink.mobile.helpers.DeskNames
import android.content.SharedPreferences
import android.os.Bundle
import android.os.SystemClock
import android.view.HapticFeedbackConstants
import androidx.activity.compose.setContent
import androidx.appcompat.app.AppCompatActivity
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.gestures.detectDragGestures
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.lifecycle.compose.currentStateAsState
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Close
import androidx.compose.material.icons.filled.KeyboardArrowUp
import androidx.compose.material.icons.filled.Refresh
import androidx.compose.material.icons.filled.Send
import androidx.compose.material.icons.filled.Settings
import androidx.compose.material3.Button
import androidx.compose.material3.FilledTonalButton
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextField
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.layout.offset
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.TransformOrigin
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.unit.IntOffset
import androidx.compose.material3.FilterChip
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.foundation.systemGestureExclusion
import androidx.compose.ui.input.pointer.isSecondaryPressed
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.dp
import androidx.compose.ui.viewinterop.AndroidView
import androidx.preference.PreferenceManager
import org.desklink.mobile.DeskLinkApplication
import org.desklink.mobile.NetworkPacket
import org.desklink.mobile.R
import org.desklink.mobile.plugins.screen.ScreenControlPlugin
import org.desklink.mobile.plugins.screen.ScreenCoordinateMapper
import org.desklink.mobile.plugins.screen.ScreenPoint
import org.desklink.mobile.plugins.screen.ViewWait
import org.desklink.mobile.ui.compose.DeskLinkDarkTheme
import androidx.compose.material3.SegmentedButton
import org.desklink.mobile.ui.compose.components.DeskDialog
import org.desklink.mobile.ui.compose.components.DialogAction
import org.desklink.mobile.ui.compose.components.TabularNumbers
import org.desklink.mobile.ui.compose.components.connectionStatsLabel
import org.desklink.mobile.ui.compose.components.rememberConnectionStats
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.graphics.vector.rememberVectorPainter
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.foundation.layout.heightIn
import org.desklink.mobile.ui.compose.DeskLinkTopAppBar
import org.desklink.mobile.ui.compose.SessionPasswordDialog
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.displayCutout
import androidx.compose.foundation.layout.windowInsetsPadding
import org.desklink.mobile.plugins.screen.ExtendLayout
import androidx.compose.foundation.layout.isImeVisible
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.unit.sp
import org.desklink.mobile.ui.compose.MonoFamily
import org.desklink.mobile.plugins.screen.SessionLiveNotification

class MousePadActivity : AppCompatActivity(), SharedPreferences.OnSharedPreferenceChangeListener {
    private var deviceId: String? = null
    private val prefs by lazy { PreferenceManager.getDefaultSharedPreferences(this) }
    private var prefsApplied = false

    // The remote-control surface is a screen viewer first. Trackpad remains
    // available as an explicit mode instead of hiding the phone display.
    private var controlMode by mutableStateOf(ControlMode.Touch)

    private var currentSensitivity = 1.0f
    private var displayDpiMultiplier = 1.0f
    private var scrollDirection = 1
    private var scrollCoefficient = 1.0
    private var autoHideControls by mutableStateOf(true)
    private var haptics = true
    private var accelerationProfile = PointerAccelerationProfileFactory.getProfileWithName("default")
    private val mouseDelta = PointerAccelerationProfile.MouseDelta()

    /**
     * Touches straight to the gesture code, not batched to the next frame: a pointer move leaves
     * one vsync earlier (it is still sent at most once per frame by [PointerMotionCoalescer]).
     */
    override fun dispatchTouchEvent(ev: android.view.MotionEvent): Boolean {
        if (ev.actionMasked == android.view.MotionEvent.ACTION_DOWN) window.decorView.requestUnbufferedDispatch(ev)
        return super.dispatchTouchEvent(ev)
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        // The computer's screen is on this window: no screenshot, recording or recents thumbnail of it by another app.
        org.desklink.mobile.ui.compose.SecureWindows.enter(this)
        deviceId = intent.getStringExtra("deviceId")
        viewTurns = androidx.preference.PreferenceManager.getDefaultSharedPreferences(this).getInt(turnsKey(), 0).mod(4)
        displayDpiMultiplier = STANDARD_DPI / resources.displayMetrics.xdpi

        prefs.registerOnSharedPreferenceChangeListener(this)
        applyPrefs()
        // How the screen starts; the top bar changes both for this session.
        // Fixed defaults: touch mode, the whole desktop shown (no longer settings).
        fillScreen = false
        // Extend is a second monitor of a computer: a phone or tablet's screen is only ever shown as Mirror (a tablet's default is Extend).
        displayMode = org.desklink.mobile.plugins.screen.ScreenDisplay.forPeer(mirrorOnly(), org.desklink.mobile.plugins.screen.ScreenDisplay.requested(this, deviceId.orEmpty()))
        if (displayMode == org.desklink.mobile.plugins.screen.ScreenDisplay.EXTEND) {
            controlMode = ControlMode.Touch
            fillScreen = false
        }
        // A rotation recreates this activity but must not stop/re-request the
        // same authenticated desktop view. The process-level WebRTC peer and
        // renderer keep their session; an explicit refresh remains available
        // for a real retry after permission denial or stream loss.
        // Recreated (the system restoring the task after the process died) with no live view: the session died with
        // the process, so it is asked for again; a plain recreation (dark mode, language) keeps the one that is live.
        if (savedInstanceState == null || screenControlPlugin()?.remoteLive != true) {
            // The phone-side gate first (fingerprint for a remembered password, or the optional
            // phone-only check); the request then carries the password when it is known.
            // The check is asked in the phone's own (portrait) orientation: an in-display fingerprint sensor and face
            // unlock are not offered reliably over a forced-landscape secure window.
            org.desklink.mobile.ui.SessionGate.check(
                this,
                deviceId.orEmpty(),
                onOpen = open@{
                    if (isDestroyed) return@open // the screen is another computer's by now
                    forceLandscape()
                    gateOpen = true
                    if (displayMode == org.desklink.mobile.plugins.screen.ScreenDisplay.EXTEND) {
                        // The area from an earlier session may be another window; the new one is measured once it has settled.
                        org.desklink.mobile.plugins.screen.ScreenDisplay.viewArea = null
                        extendAskPending = true
                    } else {
                        requestDesktopScreen()
                    }
                },
                onDenied = ::finish,
            )
        } else {
            forceLandscape()
            gateOpen = true
        }

        setContent {
            DeskLinkDarkTheme(this) {
                RemoteControlScreen()
            }
        }
    }

    /**
     * A desktop is landscape: asked for either landscape side, full screen like a video. Android 16 ignores this on
     * screens of 600 dp and more (tablets, unfolded foldables, multi-window); Extend then sizes the desk's monitor to
     * the view as it is (see [ExtendLayout]).
     */
    private fun forceLandscape() {
        // A phone or tablet's picture takes its own orientation once its size is known ([lockToPicture]).
        if (peerIsPhone()) return
        requestedOrientation = android.content.pm.ActivityInfo.SCREEN_ORIENTATION_SENSOR_LANDSCAPE
    }

    /**
     * The phone-side gate (fingerprint, phone-only check) has passed. Until then the screen stays black and the
     * activity in the phone's own orientation: nothing of the desk is drawn, and no portrait size is mistaken for the view.
     */
    private var gateOpen by mutableStateOf(false)

    /** Extend: the request waits for a settled view size, because the desk's new monitor is that size. */
    private var extendAskPending by mutableStateOf(false)

    /** The Extend view's size as last laid out, and when it last changed (uptime ms). */
    private var viewMeasured by mutableStateOf<ExtendLayout.Measured?>(null)

    /** The system bars have been asked to hide: until then the first measurements may still include them. */
    private var barsHidden by mutableStateOf(false)

    /** The area the computer was last asked for (null: none sent, or asked without a size). */
    private var sentArea: Pair<Int, Int>? = null

    override fun onResume() {
        super.onResume()
        applyPrefs()
        // Here, not in onStart: a new intent for another computer comes between the two, and this one must not be asked again.
        if (stoppedForScreenOff) {
            stoppedForScreenOff = false
            requestDesktopScreen()
        }
    }

    /** Opened for another computer (a widget, Home): the view of this one ends, its held keys let go, before the other is asked. */
    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        if (!isAnotherComputer(deviceId, intent.getStringExtra("deviceId"))) return
        stoppedForScreenOff = false
        sendStopScreen()
        SessionLiveNotification.refresh(this, deviceId)
        setIntent(intent)
        recreate()
    }

    /** The view stopped because the screen went dark: nobody is watching, so no video keeps coming. */
    private var stoppedForScreenOff = false

    private val backgroundHandler = android.os.Handler(android.os.Looper.getMainLooper())
    private val endInBackground = Runnable {
        // Also a view that waits for its connection: it would start again by itself later, with nobody here to see it.
        if (screenControlPlugin()?.remoteLive == true || DeskLinkApplication.getInstance().viewResumesByItself(deviceId)) {
            stoppedForScreenOff = true
            sendStopScreen()
        }
    }

    override fun onStop() {
        super.onStop()
        val interactive = getSystemService(android.os.PowerManager::class.java)?.isInteractive != false
        val plugin = screenControlPlugin()
        val live = plugin?.remoteLive == true || DeskLinkApplication.getInstance().viewResumesByItself(deviceId)
        // Asked and not answered yet (a prompt waiting at the computer): left running, a link bounce would ask
        // again and put the computer's dialog up for a viewer nobody is looking at; coming back asks again.
        val stage = ScreenControlPlugin.latestStatus
        val pending = !live && plugin?.viewRequestedAt != null &&
            // Or the computer is locked and shows itself once unlocked.
            stage in setOf(R.string.remote_screen_requesting, R.string.remote_screen_waiting_frame, R.string.remote_screen_paused).map(::getString)
        val extendLive = plugin?.remoteDisplay == org.desklink.mobile.plugins.screen.ScreenDisplay.EXTEND
        when (backgroundAction(interactive, isFinishing, isChangingConfigurations, live, pending, extendLive)) {
            BackgroundAction.END_NOW -> {
                stoppedForScreenOff = true
                sendStopScreen()
            }
            // Left for another app: the desk keeps encoding and the phone decoding at full rate to nobody, so after a grace
            // period (coming back within it changes nothing) the view ends; the live notification can end it sooner.
            BackgroundAction.END_AFTER_GRACE -> backgroundHandler.postDelayed(endInBackground, if (extendLive) EXTEND_BACKGROUND_GRACE_MS else BACKGROUND_GRACE_MS)
            BackgroundAction.NONE -> Unit
        }
    }

    override fun onStart() {
        super.onStart()
        backgroundHandler.removeCallbacks(endInBackground)
    }

    /** Leaving the viewer hands the orientation back at once (the phone must not stay on its side); also in [onDestroy]. */
    override fun finish() {
        restoreOrientation()
        super.finish()
    }

    private fun restoreOrientation() {
        if (requestedOrientation == android.content.pm.ActivityInfo.SCREEN_ORIENTATION_SENSOR_LANDSCAPE ||
            requestedOrientation == android.content.pm.ActivityInfo.SCREEN_ORIENTATION_SENSOR_PORTRAIT
        ) {
            requestedOrientation = android.content.pm.ActivityInfo.SCREEN_ORIENTATION_UNSPECIFIED
        }
    }

    override fun onDestroy() {
        if (isFinishing) restoreOrientation()
        backgroundHandler.removeCallbacks(endInBackground)
        prefs.unregisterOnSharedPreferenceChangeListener(this)
        org.desklink.mobile.ui.compose.SecureWindows.leave(this)
        if (isFinishing && !isChangingConfigurations) {
            sendStopScreen()
            SessionLiveNotification.refresh(this, deviceId)
        }
        super.onDestroy()
    }

    override fun onSharedPreferenceChanged(sharedPreferences: SharedPreferences, key: String?) {
        prefsApplied = false
    }

    @Composable
    private fun RemoteControlScreen() {
        if (!gateOpen) {
            Box(Modifier.fillMaxSize().background(Color.Black))
            return
        }
        val plugin = screenControlPlugin()
        val controlEnabled = plugin?.remoteControlEnabled == true
        val live = plugin?.remoteLive == true
        val prompt = plugin?.passwordPrompt
        // Control follows the picture: once the desktop is visible, ask for
        // control and keep asking until it is granted — no extra button. The
        // desktop grants at once when its portal approved input, which it does
        // in the same dialog as the screen. Not while the password is being
        // asked for, nor once the person declined to give it.
        val viewOnly = controlMode == ControlMode.View
        val refused = plugin?.remoteControlRefused == true
        LaunchedEffect(live, controlEnabled, prompt, controlPasswordDeclined, viewOnly, refused) {
            var first = true
            while (live && !controlEnabled && prompt == null && !controlPasswordDeclined && !viewOnly && !refused) {
                // Retries keep quiet: a refusal's reason (e.g. "allow remote
                // interaction on the computer") must stay shown.
                if (DeskLinkApplication.getInstance().requestRemoteControl(deviceId) && first) {
                    screenControlPlugin()?.onRemoteControlRequesting()
                }
                first = false
                kotlinx.coroutines.delay(CONTROL_RETRY_MS)
            }
        }
        LaunchedEffect(Unit) { setSystemBarsHidden(true); barsHidden = true }
        HiddenKeyboard()
        val input = controlInputEnabled(controlEnabled, controlMode)
        // A text field on the other side took focus: up comes the keyboard, the way it does for this phone's own fields,
        // and down when focus leaves. The owner relies on this; the keyboard button works as well.
        val textFocus = plugin?.desktopTextFocus
        // Keyed on the report itself, not its Boolean: each report runs this again, and counts once. An old one must not
        // bring the keyboard up when only the mode changed (View, then Touch).
        LaunchedEffect(textFocus, input) {
            if (textFocus === seenTextFocus) return@LaunchedEffect
            seenTextFocus = textFocus
            keyboardForTextFocus(textFocus, input)?.let(::setKeyboardShown)
        }
        // View sends nothing: the keyboard goes away and what is still typed is dropped.
        LaunchedEffect(input) {
            keyboardView?.setInputEnabled(input)
            if (!input) {
                setKeyboardShown(false)
                keyboardView?.clearFocus()
            }
        }
        LaunchedEffect(live) { SessionLiveNotification.refresh(this@MousePadActivity, deviceId) }
        // F2: the desk could not extend — say so once; the screen now mirrors.
        val notice = plugin?.extendNotice
        LaunchedEffect(notice) {
            if (notice != null) {
                displayMode = org.desklink.mobile.plugins.screen.ScreenDisplay.MIRROR
                DeskToast.show(this@MousePadActivity, notice, true)
                plugin.extendNotice = null
            }
        }
        val fullControlEnded = plugin?.fullControlEnded == true
        LaunchedEffect(fullControlEnded) {
            if (fullControlEnded) {
                DeskToast.show(this@MousePadActivity, getString(R.string.full_control_ended, DeskNames.of(deviceId)), true)
                plugin.fullControlEnded = false
            }
        }
        // F2: an extended display follows this view's size (a fold, multi-window, a late inset): compared with what the
        // computer was actually asked for, so a request sent without a size is corrected too. Debounced.
        val measured = viewMeasured?.area
        LaunchedEffect(measured, displayMode, live, extendAskPending) {
            if (displayMode == org.desklink.mobile.plugins.screen.ScreenDisplay.EXTEND && live && !extendAskPending &&
                ExtendLayout.needsReask(measured, sentArea)
            ) {
                kotlinx.coroutines.delay(REASK_DEBOUNCE_MS)
                // The keyboard shrinking the view (adjustResize, API 34 and older) is not a new layout: the monitor must not be recreated under the windows.
                val imeUp = androidx.core.view.ViewCompat.getRootWindowInsets(window.decorView)
                    ?.isVisible(androidx.core.view.WindowInsetsCompat.Type.ime()) == true
                if (!imeUp) requestDesktopScreen()
            }
        }
        // Extend: ask once the view's size has settled (or after a short wait), so the computer adds a monitor that fits.
        LaunchedEffect(extendAskPending) {
            if (!extendAskPending) return@LaunchedEffect
            ExtendLayout.awaitAsk(
                startMs = SystemClock.uptimeMillis(),
                now = SystemClock::uptimeMillis,
                measured = { viewMeasured },
                barsHidden = { barsHidden },
                pause = { kotlinx.coroutines.delay(it) },
            )
            extendAskPending = false
            requestDesktopScreen()
        }
        ImmersiveDesktop(controlEnabled, live)
        // The password typed last, and whether it was for control: right once what it was asked for is there.
        var typed by remember { mutableStateOf<Pair<String, Boolean>?>(null) }
        org.desklink.mobile.ui.SessionGate.OfferOnceAccepted(
            this@MousePadActivity, deviceId.orEmpty(), typed?.first, accepted = prompt == null && if (typed?.second == true) controlEnabled else live,
        ) { typed = null }
        if (plugin != null && prompt != null) {
            SessionPasswordDialog(
                wrong = prompt.wrong,
                onSubmit = { password ->
                    DeskLinkApplication.getInstance().setSessionPassword(deviceId, password)
                    typed = password to prompt.control
                    plugin.passwordPrompt = null
                    // Control is asked for again by the loop above as the prompt clears;
                    // asking here as well would spend two guesses on one password.
                    if (!prompt.control) requestDesktopScreen()
                },
                onDismiss = {
                    plugin.passwordPrompt = null
                    // Without the password there is no view to stay on; a refused control
                    // still leaves the picture.
                    if (prompt.control) controlPasswordDeclined = true else finish()
                },
            )
        }
        // Another full-control helper answered than the one remembered for this computer: only the person can say whether it is theirs.
        val changedHelper = plugin?.changedHelper
        if (plugin != null && prompt == null && changedHelper != null) {
            DeskDialog(
                onDismissRequest = { plugin.changedHelper = null },
                title = stringResource(R.string.full_control_changed_title),
                // Continue trusts what it names: not on a tap through another window.
                protectTouches = true,
                text = { Text(stringResource(R.string.full_control_changed_text, DeskNames.of(deviceId))) },
                confirm = DialogAction(stringResource(R.string.full_control_changed_continue)) {
                    plugin.changedHelper = null
                    mousePadPlugin()?.trustHelper(changedHelper)
                },
                dismiss = DialogAction(stringResource(R.string.full_control_changed_not_now)) { plugin.changedHelper = null },
            )
        }
    }

    /** The person's quarter turns of a phone or tablet's picture (Rotate), remembered per device. */
    private var viewTurns by mutableStateOf(0)

    private fun turnsKey() = "viewer_turns_$deviceId"

    private fun rotateView() {
        viewTurns = (viewTurns + 1) % 4
        androidx.preference.PreferenceManager.getDefaultSharedPreferences(this).edit().putInt(turnsKey(), viewTurns).apply()
    }

    /** [content] laid out at the turned size and drawn turned by [turns] quarter turns ([quarterTurn]); its input arrives unturned. */
    @Composable
    private fun Turned(turns: Int, modifier: Modifier, content: @Composable () -> Unit) {
        androidx.compose.ui.layout.Layout(content = content, modifier = modifier.clipToBounds()) { measurables, constraints ->
            val (w, h) = turnedSize(turns, constraints.maxWidth, constraints.maxHeight)
            val placeables = measurables.map { it.measure(androidx.compose.ui.unit.Constraints.fixed(w, h)) }
            layout(constraints.maxWidth, constraints.maxHeight) {
                val q = quarterTurn(turns, constraints.maxWidth.toFloat(), constraints.maxHeight.toFloat())
                placeables.forEach {
                    it.placeWithLayer(0, 0) {
                        transformOrigin = TransformOrigin(0f, 0f)
                        rotationZ = q.degrees
                        translationX = q.tx
                        translationY = q.ty
                    }
                }
            }
        }
    }

    /**
     * A phone or tablet's picture in its own orientation: this viewer is locked to the side that fits it best (a portrait phone
     * shown portrait), turned by Rotate. Android 16 ignores the lock on screens of 600 dp and more; Rotate turns the picture there.
     */
    private fun lockToPicture(width: Int, height: Int) {
        if (width <= 0 || height <= 0 || !peerIsPhone()) return
        val portrait = (height > width) != (viewTurns % 2 == 1)
        requestedOrientation = if (portrait) android.content.pm.ActivityInfo.SCREEN_ORIENTATION_SENSOR_PORTRAIT
        else android.content.pm.ActivityInfo.SCREEN_ORIENTATION_SENSOR_LANDSCAPE
    }

    /** The person cancelled the password prompt for control: stop asking for it. */
    private var controlPasswordDeclined by mutableStateOf(false)

    private val stickyModifiers = StickyModifiers()
    private var zoomTransform by mutableStateOf(DesktopViewTransform())
    private var keyboardView: KeyListenerView? = null

    /** The computer's last text-field report that was acted on. */
    private var seenTextFocus: org.desklink.mobile.plugins.screen.DesktopTextFocus? = null

    /**
     * The desktop, full width, zoomable. Touches act on the desktop where they
     * land (see [detectDesktopGestures]); pinch zooms the picture on the phone.
     */
    @Composable
    private fun DesktopScreen(
        modifier: Modifier,
        controlEnabled: Boolean,
        rounded: Boolean = true,
        fill: Boolean = false,
        onBarsTapped: () -> Unit = {},
    ) {
        val plugin = screenControlPlugin()
        val desktopWidth = plugin?.remoteScreenWidth ?: 0
        val desktopHeight = plugin?.remoteScreenHeight ?: 0
        var size by remember { mutableStateOf(IntSize.Zero) }
        // The source's orientation, followed live (it rotates: its size changes), and the person's turn.
        LaunchedEffect(desktopWidth, desktopHeight, viewTurns) { lockToPicture(desktopWidth, desktopHeight) }
        // Fill (no bars, edges cropped) or fit; recomputed when the view or the
        // desktop changes size, e.g. on rotation.
        LaunchedEffect(fill, size, desktopWidth, desktopHeight) {
            zoomTransform = if (fill) {
                DesktopViewTransform.filling(size.width, size.height, desktopWidth, desktopHeight)
            } else {
                DesktopViewTransform()
            }
        }
        val density = LocalDensity.current
        // Interim predicted cursor: where this phone just put the desk's pointer, drawn at once
        // instead of waiting for the next frame to show the real one. Read in draw only.
        val localCursor = remember { mutableStateOf<Offset?>(null) }

        val sink = object : DesktopGestureSink {
            private fun point(at: Offset) = desktopPointFor(
                at.x, at.y, zoomTransform, size.width, size.height, desktopWidth, desktopHeight,
            ).also { if (it != null && controlEnabled && !trackpad) localCursor.value = at }
            // A release that had nowhere to go (control missing for a moment): sent the next time there is.
            private var releaseOwed = false
            private fun pad() = (if (controlEnabled) mousePadPlugin() else null)?.also {
                if (releaseOwed) {
                    releaseOwed = false
                    it.sendSingleRelease()
                }
            }

            private val trackpad get() = controlMode == ControlMode.Trackpad

            override fun tap(at: Offset) {
                // The dark bars beside the picture are not the desktop: a tap
                // there shows or hides the controls, like a video player.
                // The touchpad has no picture under the finger: a tap is a click, wherever it lands.
                if (trackpad) {
                    pad()?.sendLeftClick()
                    return
                }
                if (point(at) == null || controlMode == ControlMode.View) {
                    onBarsTapped()
                    return
                }
                feedback(HapticFeedbackConstants.KEYBOARD_TAP)
                val p = point(at)
                android.util.Log.i(
                    "DeskLink/RemoteDesktop",
                    "tap $at in ${size.width}x${size.height} -> $p on ${desktopWidth}x$desktopHeight control=$controlEnabled",
                )
                p ?: return
                pad()?.sendScreenTap(p.x.toInt(), p.y.toInt())
            }
            override fun rightClick(at: Offset) {
                if (trackpad) {
                    pad()?.sendRightClick()
                    return
                }
                val p = point(at) ?: return
                pad()?.apply {
                    sendMousePosition(p.x.toInt(), p.y.toInt())
                    sendRightClick(p.x.toInt(), p.y.toInt())
                }
            }
            private var lastDrag = Offset.Zero
            /** The last touch-mode spot of a drag / the scroll's start: sent on the reliable packet that follows (R-INPUT-3). */
            private var lastDragPoint: ScreenPointF? = null
            private var scrollAt: ScreenPointF? = null

            override fun dragStart(at: Offset, held: Boolean) {
                lastDrag = at
                // Touchpad: a quick drag moves the pointer; press-and-hold, then move, drags with the button down.
                if (trackpad) {
                    if (held) pad()?.sendSingleHold()
                    return
                }
                val p = point(at) ?: return
                lastDragPoint = p
                pad()?.sendScreenHold(p.x.toInt(), p.y.toInt())
            }
            override fun dragMove(to: Offset) {
                if (trackpad) {
                    // A trackpad moves the pointer by the finger's travel.
                    if (controlEnabled) sendAcceleratedDelta(to - lastDrag)
                    lastDrag = to
                    return
                }
                val p = point(to) ?: return
                lastDragPoint = p
                pad()?.sendMousePosition(p.x.toInt(), p.y.toInt())
            }
            override fun dragEnd(held: Boolean) {
                if (trackpad && !held) return
                val plugin = if (controlEnabled) mousePadPlugin() else null
                val at = if (trackpad) null else lastDragPoint
                if (plugin != null) plugin.sendSingleRelease(at?.x?.toInt(), at?.y?.toInt()) else releaseOwed = true
            }
            override fun scrollStart(at: Offset) {
                // The desktop scrolls whatever is under its pointer.
                if (trackpad) return
                val p = point(at) ?: return
                scrollAt = p
                pad()?.sendMousePosition(p.x.toInt(), p.y.toInt())
            }
            override fun scroll(by: Offset) {
                // Natural scrolling: content follows the fingers, at the same
                // speed whatever the zoom.
                val k = desktopPixelsPerViewPixel(zoomTransform, size.width, size.height, desktopWidth, desktopHeight) *
                    scrollCoefficient * scrollDirection
                val first = scrollAt
                scrollAt = null
                val (dx, dy) = scrollToSend(by.x * k, by.y * k, peerIsPhone())
                pad()?.sendScroll(dx, dy, first?.x?.toInt(), first?.y?.toInt())
            }
            override fun zoom(factor: Float, focus: Offset) {
                zoomTransform = zoomTransform.zoomedBy(
                    factor, focus.x, focus.y, size.width.toFloat(), size.height.toFloat(),
                )
            }
            override fun pan(by: Offset) {
                zoomTransform = zoomTransform.pannedBy(by.x, by.y, size.width.toFloat(), size.height.toFloat())
            }
            override fun longPressFeedback() {
                feedback(HapticFeedbackConstants.LONG_PRESS)
            }
        }

        Box(
            modifier = modifier
                .clip(RoundedCornerShape(if (rounded) 12.dp else 0.dp))
                .background(Color.Black)
                .clipToBounds()
                .onSizeChanged {
                    size = it
                    // F2: Extend sizes the desk's virtual monitor to this view; only a change restarts the settling clock.
                    if (it.width > 0 && it.height > 0 && viewMeasured?.area != (it.width to it.height)) {
                        viewMeasured = ExtendLayout.Measured(it.width to it.height, SystemClock.uptimeMillis())
                    }
                }
                // A drag that starts at the screen's edge is the picture's, not the system's Back gesture (the system caps
                // this at 200 dp per edge, which is all that is asked for).
                .then(if (controlEnabled) Modifier.systemGestureExclusion() else Modifier)
                .pointerInput(controlEnabled, desktopWidth, desktopHeight, size) {
                    detectDesktopGestures(sink)
                }
                // A hardware mouse (a tablet, a Chromebook): the secondary button is a right click, the wheel scrolls the
                // desk under the pointer, and the hidden key view takes focus so a physical keyboard types into the desk.
                .pointerInput(controlEnabled, desktopWidth, desktopHeight, size) {
                    if (!controlEnabled) return@pointerInput
                    awaitPointerEventScope {
                        while (true) {
                            val event = awaitPointerEvent(androidx.compose.ui.input.pointer.PointerEventPass.Initial)
                            val change = event.changes.firstOrNull() ?: continue
                            if (change.type != androidx.compose.ui.input.pointer.PointerType.Mouse) continue
                            when (event.type) {
                                androidx.compose.ui.input.pointer.PointerEventType.Press -> {
                                    keyboardView?.requestFocus()
                                    if (event.buttons.isSecondaryPressed) {
                                        sink.rightClick(change.position)
                                        event.changes.forEach { it.consume() }
                                    }
                                }
                                androidx.compose.ui.input.pointer.PointerEventType.Scroll -> {
                                    val d = change.scrollDelta
                                    sink.scrollStart(change.position)
                                    // A wheel notch is about three lines of the desk.
                                    mousePadPlugin()?.sendScroll(d.x * 3.0 * 40.0, d.y * 3.0 * 40.0)
                                    event.changes.forEach { it.consume() }
                                }
                                else -> Unit
                            }
                        }
                    }
                },
        ) {
            // The picture, letterboxed to the desktop's aspect ratio (16:9
            // until the desktop reports its size), then zoomed.
            val aspectW = if (desktopWidth > 0) desktopWidth else 16
            val aspectH = if (desktopHeight > 0) desktopHeight else 9
            val fit = if (size.width > 0 && size.height > 0) {
                minOf(size.width.toFloat() / aspectW, size.height.toFloat() / aspectH)
            } else {
                0f
            }
            val fittedW = aspectW * fit
            val fittedH = aspectH * fit
            val left = (size.width - fittedW) / 2f
            val top = (size.height - fittedH) / 2f
            // Touchpad: the pad covers the picture (the pointer is seen on the computer). The picture stays composed
            // underneath, so going back to View shows it at once: removed, its new surface stayed blank until the
            // computer next changed (a still desktop sends nothing).
            val padOnly = controlEnabled && controlMode == ControlMode.Trackpad
            if (fit > 0f) {
                RemoteDesktopView(
                    modifier = Modifier
                        .offset { IntOffset(left.toInt(), top.toInt()) }
                        .size(with(density) { fittedW.toDp() }, with(density) { fittedH.toDp() })
                        .graphicsLayer {
                            // Box point = unzoomed point * scale + offset; this
                            // view starts at (left, top) of the unzoomed box.
                            transformOrigin = TransformOrigin(0f, 0f)
                            scaleX = zoomTransform.scale
                            scaleY = zoomTransform.scale
                            translationX = left * (zoomTransform.scale - 1f) + zoomTransform.offsetX
                            translationY = top * (zoomTransform.scale - 1f) + zoomTransform.offsetY
                        },
                )
            }
            if (padOnly) TouchpadSurface()
            if (controlEnabled && controlMode != ControlMode.Trackpad) {
                Spacer(
                    Modifier.matchParentSize().drawWithContent {
                        val at = localCursor.value ?: return@drawWithContent
                        drawCircle(Color.Black.copy(alpha = 0.55f), 8.dp.toPx(), at)
                        drawCircle(Color.White, 5.5.dp.toPx(), at)
                    },
                )
            }
            // Live but without control, the amber notice says so (see ImmersiveDesktop).
            val locked = plugin?.pausedByLock == true
            if (plugin?.remoteLive == true && !locked) FrameStallStrip(plugin, Modifier.align(Alignment.TopCenter))
            if (plugin?.remoteLive != true || locked) {
                StatusOverlay(live = plugin?.remoteLive == true, modifier = Modifier.align(if (plugin?.remoteLive == true) Alignment.TopCenter else Alignment.Center))
            }
        }
    }

    /**
     * The touchpad: the whole area is the pad. What it does is written on it and read out to a screen reader, since
     * there is no picture to look at.
     */
    @Composable
    private fun TouchpadSurface() {
        val hint = stringResource(R.string.remote_touchpad_hint)
        val t = org.desklink.mobile.ui.compose.tokens
        Column(
            Modifier
                .fillMaxSize()
                .background(t.surface)
                .semantics(mergeDescendants = true) { contentDescription = hint },
            verticalArrangement = Arrangement.Center,
            horizontalAlignment = Alignment.CenterHorizontally,
        ) {
            Icon(painterResource(R.drawable.sym_touchpad_mouse), contentDescription = null, tint = t.textDim, modifier = Modifier.size(56.dp))
            Spacer(Modifier.height(16.dp))
            Text(stringResource(R.string.remote_mode_trackpad), color = t.text, fontSize = 20.sp)
            Spacer(Modifier.height(8.dp))
            Text(
                hint,
                color = t.textDim,
                fontSize = 15.sp,
                lineHeight = 22.sp,
                textAlign = androidx.compose.ui.text.style.TextAlign.Center,
                modifier = Modifier.padding(horizontal = 32.dp).widthIn(max = 420.dp),
            )
        }
    }

    /**
     * Before the picture: a spinner and "Connecting to manas-82xf…", with the stage below. A stage
     * that is not progress (a refusal, a timeout) shows without the spinner, with Try again. Once
     * the picture is up, a control refusal sits in a bar at the top.
     */
    @Composable
    private fun StatusOverlay(live: Boolean, modifier: Modifier) {
        val plugin = screenControlPlugin()
        val requesting = ScreenControlPlugin.latestStatus == getString(R.string.remote_screen_requesting)
        // No answer to the request: the computer may be waiting for someone to allow it there.
        val requestedAt = plugin?.viewRequestedAt
        var now by remember { mutableStateOf(ViewWait.clockMs()) }
        LaunchedEffect(requesting, requestedAt) {
            while (requesting && requestedAt != null) {
                now = ViewWait.clockMs()
                kotlinx.coroutines.delay(500)
            }
        }
        val wait = if (requesting && requestedAt != null) ViewWait.of(requestedAt, now) else ViewWait.ASKING
        val stage = if (extendAskPending) getString(R.string.remote_screen_requesting) else when (wait) {
            ViewWait.LOOK_AT_DESK -> getString(R.string.remote_screen_look_at_desk, deviceName())
            ViewWait.NOTHING_HAPPENED -> getString(R.string.remote_screen_nothing_happened, deviceName())
            ViewWait.ASKING -> ScreenControlPlugin.latestStatus
        }
        val waiting = wait != ViewWait.NOTHING_HAPPENED && (stage.isBlank() || stage in setOf(
            getString(R.string.remote_screen_requesting),
            getString(R.string.remote_screen_look_at_desk, deviceName()),
            getString(R.string.remote_screen_waiting_frame),
            getString(R.string.remote_screen_paused),
            getString(R.string.remote_control_requesting),
            getString(R.string.remote_screen_connected),
        ))
        // A phone or tablet's screen: the exchange's own states (Requesting, waiting for its approval, declined, timed out, stopped).
        val viewerState = plugin?.viewerState
        if (!live && viewerState != null && viewerState != org.desklink.mobile.webrtc.ScreenViewerState.Live && peerIsPhone()) {
            PeerViewerStatus(viewerState, deviceName(), onRetry = { requestDesktopScreen() }, onClose = { finish() }, modifier = modifier, reason = plugin.viewerReason)
            return
        }
        if (live) {
            if (stage.isBlank()) return
            StageStrip(stage, modifier.padding(top = 80.dp, start = 24.dp, end = 24.dp).widthIn(max = 520.dp))
            return
        }
        ViewerStatus(
            // Asked for Extend; once the computer's screen-ready says it mirrors instead (an older desk), the tag follows it.
            extend = displayMode == org.desklink.mobile.plugins.screen.ScreenDisplay.EXTEND &&
                !(stage == getString(R.string.remote_screen_waiting_frame) && plugin?.remoteDisplay != org.desklink.mobile.plugins.screen.ScreenDisplay.EXTEND),
            deviceName = deviceName(),
            stage = stage,
            waiting = waiting,
            timedOut = wait == ViewWait.NOTHING_HAPPENED,
            onRetry = { requestDesktopScreen() },
            onClose = { finish() },
            modifier = modifier,
        )
    }

    /** Live, but no frame for [org.desklink.mobile.webrtc.ScreenExchange.FRAME_STALL_MS]: say so instead of showing black. Gone when frames resume. */
    @Composable
    private fun FrameStallStrip(plugin: ScreenControlPlugin, modifier: Modifier) {
        var stalled by remember { mutableStateOf(false) }
        LaunchedEffect(plugin) {
            while (true) {
                stalled = org.desklink.mobile.webrtc.ScreenExchange.frameStalled(plugin.lastFrameAt, android.os.SystemClock.elapsedRealtime())
                kotlinx.coroutines.delay(1000)
            }
        }
        if (stalled) StageStrip(getString(R.string.viewer_waiting_frames, deviceName()), modifier.padding(top = 80.dp, start = 24.dp, end = 24.dp).widthIn(max = 520.dp))
    }

    private fun deviceName(): String = DeskNames.of(deviceId)

    private fun peerIsPhone(): Boolean =
        DeskLinkApplication.getInstance().getDevice(deviceId)?.deviceType?.let(org.desklink.mobile.webrtc.ScreenExchange::neutralPeer) == true

    /** A phone or tablet's screen, or a computer that cannot add a second screen: Extend is greyed. */
    private fun mirrorOnly(): Boolean =
        peerIsPhone() || DeskLinkApplication.getInstance().getDevice(deviceId)?.cannot(org.desklink.mobile.protocol.desklinkv9.Caps.EXTEND_NONE) == true

    /**
     * Only while the activity is started: a stopped one (screen off, another app) releases its
     * EglRenderer, which otherwise kept running and logging 0-frame statistics, and stops feeding
     * frames to it. Back in front, a fresh renderer attaches.
     */
    @Composable
    private fun RemoteDesktopView(modifier: Modifier) {
        val lifecycle = androidx.lifecycle.compose.LocalLifecycleOwner.current.lifecycle
        val state by lifecycle.currentStateAsState()
        if (state.isAtLeast(androidx.lifecycle.Lifecycle.State.STARTED)) {
            StartedRemoteDesktopView(modifier)
        } else {
            Box(modifier)
        }
    }

    @Composable
    private fun StartedRemoteDesktopView(modifier: Modifier) {
        var renderer by remember { mutableStateOf<RemoteTextureRenderer?>(null) }
        val plugin = screenControlPlugin()
        DisposableEffect(renderer, plugin) {
            val current = renderer
            if (current == null || plugin == null) {
                return@DisposableEffect onDispose { }
            }
            plugin.attachRemoteVideoSink(current)
            onDispose { plugin.detachRemoteVideoSink(current) }
        }
        AndroidView(
            modifier = modifier,
            factory = { context -> RemoteTextureRenderer(context).also { renderer = it } },
            onRelease = { it.release() },
        )
    }

    /**
     * Keys a phone keyboard lacks; over the picture while the keyboard is up. The design's key row: rounded caps
     * (40 dp to see, 48 dp to touch), mono labels, Ctrl and Alt latch.
     */
    @Composable
    private fun KeyBar(controlEnabled: Boolean, modifier: Modifier = Modifier, onUsed: () -> Unit = {}) {
        val prefs = remember { androidx.preference.PreferenceManager.getDefaultSharedPreferences(this@MousePadActivity) }
        var hint by remember { mutableStateOf(!prefs.getBoolean(KEYS_HINT_SEEN, false)) }
        fun used() {
            onUsed()
            if (hint) { hint = false; prefs.edit().putBoolean(KEYS_HINT_SEEN, true).apply() }
        }
        DeskKeyRow(
            enabled = controlEnabled,
            mods = stickyModifiers,
            onKey = { key ->
                used()
                pressSpecial(specialKeyCode(key))
            },
            onMod = { m ->
                used()
                // A second tap on a one-shot Super is the Super key on its own (the desk's Activities).
                if (m == Mod.SUPER && stickyModifiers[Mod.SUPER] == Latch.ONCE) {
                    pressSpecial(SPECIAL_SUPER)
                } else {
                    stickyModifiers.tap(m, SystemClock.uptimeMillis())
                }
            },
            onModHold = { used(); stickyModifiers.hold(it) },
            modifier = modifier,
            showSuper = !peerIsPhone(),
            onPaste = { used(); pasteClipboard() },
            onMiddleClick = if (peerIsPhone()) null else ({ used(); mousePadPlugin()?.sendMiddleClick() ?: controlNotReady() }),
            hint = if (hint) getString(R.string.remote_keys_hint) else null,
        )
    }

    /** The phone's clipboard text, typed at the computer in chunks (an empty clipboard is said, not ignored). */
    private fun pasteClipboard() {
        val clip = getSystemService(android.content.ClipboardManager::class.java)?.primaryClip
        val text = clip?.takeIf { it.itemCount > 0 }?.getItemAt(0)?.coerceToText(this)?.toString().orEmpty()
        if (text.isEmpty()) {
            org.desklink.mobile.ui.compose.components.DeskToast.show(this, R.string.remote_paste_empty)
            return
        }
        val plugin = mousePadPlugin() ?: return controlNotReady()
        plugin.sendText(text) // in 200-char packets
        keyboardView?.resetTextMirror()
    }

    /** One desk key with the latched modifiers; a Super latch that no key followed goes out with it. */
    private fun pressSpecial(code: Int) {
        val np = NetworkPacket(MousePadPlugin.PACKET_TYPE_MOUSEPAD_REQUEST)
        np["specialKey"] = code
        stickyModifiers.applyTo(np)
        val plugin = mousePadPlugin()
        if (plugin == null) controlNotReady() else plugin.sendPacket(np)
        keyboardView?.resetTextMirror()
    }

    /** The view the soft keyboard types into; composed in every layout so a
     * rotation or full-screen switch does not drop the keyboard. */
    @Composable
    private fun HiddenKeyboard() {
        AndroidView(
            modifier = Modifier.size(1.dp),
            factory = { context ->
                KeyListenerView(context, null).also {
                    it.setDeviceId(deviceId)
                    it.setInputEnabled(controlInputEnabled(screenControlPlugin()?.remoteControlEnabled == true, controlMode))
                    it.setStickyModifiers(stickyModifiers)
                    keyboardView = it
                }
            },
        )
    }

    /**
     * The desktop filling the screen, like a video in landscape, with the design's floating pills:
     * back, name and latency top left; End top right; the amber notice while control is not
     * granted; and the mode, clicks and keyboard at the bottom (Super is a key cap while the keyboard is up). They fade after a few
     * seconds; the handle in the corner (or a tap on the bars beside the picture) brings them back.
     */
    @OptIn(androidx.compose.foundation.layout.ExperimentalLayoutApi::class)
    @Composable
    private fun ImmersiveDesktop(controlEnabled: Boolean, live: Boolean) {
        var controlsVisible by remember { mutableStateOf(true) }
        var lastUse by remember { mutableStateOf(0L) }
        var more by remember { mutableStateOf(false) }
        val touch = { lastUse = SystemClock.uptimeMillis() }
        // Never hidden while a screen reader is on: a control that vanishes cannot be found by touch exploring.
        val screenReader = remember { getSystemService(android.view.accessibility.AccessibilityManager::class.java)?.isTouchExplorationEnabled == true }
        // A tap on the touchpad is a click, so nothing could bring a hidden bar back: it stays up in that mode.
        LaunchedEffect(controlMode) { if (controlMode == ControlMode.Trackpad) controlsVisible = true }
        LaunchedEffect(controlsVisible, lastUse, autoHideControls, more, controlMode) {
            if (controlsVisible && autoHideControls && !more && !screenReader && controlMode != ControlMode.Trackpad) {
                kotlinx.coroutines.delay(CONTROLS_HIDE_MS)
                controlsVisible = false
            }
        }
        val deviceName = remember { deviceName() }
        // A phone or tablet's shared screen brings its sound by itself (the button mutes it); a desk's sound is the old switch.
        val peerIsPhone = remember { peerIsPhone() }
        var shareMuted by remember { mutableStateOf(org.desklink.mobile.plugins.audio.PhoneAudio.shareSoundMuted(this@MousePadActivity, deviceId.orEmpty())) }
        val (deskSound, toggleDeskSound) = org.desklink.mobile.ui.compose.screen.sound.deskSoundSwitch(deviceId.orEmpty(), deviceName)
        val soundOn = if (peerIsPhone) !shareMuted else deskSound
        val onSoundToggle: () -> Unit = {
            touch()
            if (peerIsPhone) {
                shareMuted = !shareMuted
                org.desklink.mobile.plugins.audio.PhoneAudio.setShareSoundMuted(this@MousePadActivity, deviceId.orEmpty(), shareMuted)
                DeskLinkApplication.getInstance().webRtcCoordinator(deviceId)?.let { if (shareMuted) it.stopDeskSound() else it.requestDeskSound() }
            } else toggleDeskSound()
        }
        val input = controlInputEnabled(controlEnabled, controlMode)
        val keyboardUp = WindowInsets.isImeVisible
        var keysShown by remember { mutableStateOf(false) }
        // The strip is dismissed by the person or after a while, once per distinct state (a new refusal is a new
        // state); control granted clears it at once, and a later loss of control may show it again.
        val plugin = screenControlPlugin()
        val denial = plugin?.controlDenial
        val noticeKey = (denial ?: "waiting") + "/" + controlMode.name
        var dismissedKey by remember { mutableStateOf<String?>(null) }
        LaunchedEffect(controlEnabled, noticeKey) {
            if (controlEnabled && controlMode != ControlMode.View) {
                dismissedKey = null
            } else if (denial == null) {
                // Only "asking" goes by itself: a refusal says why it is view only until it is dismissed or answered.
                kotlinx.coroutines.delay(NOTICE_AUTO_HIDE_MS)
                dismissedKey = noticeKey
            }
        }
        // What the bottom pill is for, said once.
        val hintPrefs = remember { androidx.preference.PreferenceManager.getDefaultSharedPreferences(this@MousePadActivity) }
        var hint by remember { mutableStateOf(if (hintPrefs.getBoolean("remote_toolbar_hint_seen", false)) null else getString(R.string.remote_toolbar_hint, deviceName)) }
        LaunchedEffect(live) {
            if (live && hint != null) {
                kotlinx.coroutines.delay(HINT_MS)
                hint = null
                hintPrefs.edit().putBoolean("remote_toolbar_hint_seen", true).apply()
            }
        }
        Box(modifier = Modifier.fillMaxSize().background(Color.Black)) {
            // A phone or tablet's picture can be turned by the person (Rotate); touches reach it in its own, turned space.
            Turned(
                turns = if (peerIsPhone()) viewTurns else 0,
                // The picture keeps out of the camera cutout (black beside it) unless "edge to edge" asks to fill; Extend
                // measures this box, so the computer's new monitor is exactly what can be seen.
                modifier = Modifier.fillMaxSize().then(
                    if (fillScreen) Modifier else Modifier.windowInsetsPadding(WindowInsets.displayCutout),
                ),
            ) {
                DesktopScreen(
                    modifier = Modifier.fillMaxSize(),
                    controlEnabled = input,
                    rounded = false,
                    fill = fillScreen,
                    onBarsTapped = {
                        controlsVisible = !controlsVisible
                        touch()
                    },
                )
            }
            if (plugin?.windowsScreen == true) WindowsScreenMark(Modifier.align(Alignment.TopCenter))
            DeskControls(
                visible = controlsVisible,
                deviceName = deviceName,
                rttMs = rememberConnectionStats(deviceId)?.roundTripTimeMs,
                live = live,
                controlEnabled = controlEnabled,
                mode = controlMode,
                onMode = { touch(); controlMode = it },
                // Extend is a second monitor: the arrow puts the viewer away (the session lives on, End stops it) so a stray tap does not remove the monitor.
                onBack = { if (displayMode == org.desklink.mobile.plugins.screen.ScreenDisplay.EXTEND && live) moveTaskToBack(true) else finish() },
                onEnd = { finish() },
                onLeft = { touch(); mousePadPlugin()?.sendLeftClick() },
                onRight = { touch(); mousePadPlugin()?.sendRightClick() },
                onKeyboard = { touch(); toggleKeyboard() },
                fill = fillScreen,
                onFill = { touch(); fillScreen = !fillScreen },
                soundOn = soundOn,
                onSound = onSoundToggle,
                keys = { if (keyboardUp || keysShown) KeyBar(input, onUsed = touch) },
                keysShown = keysShown,
                onKeys = { touch(); keysShown = !keysShown },
                onMore = { touch(); more = true },
                screenLabel = screenControlPlugin()?.takeIf { it.remoteScreenCount > 1 }?.let { stringResource(R.string.remote_screen_of, it.remoteScreenIndex + 1, it.remoteScreenCount) },
                onSwitchScreen = { touch(); DeskLinkApplication.getInstance().switchRemoteScreen(deviceId) },
                reason = denial,
                noticeVisible = dismissedKey != noticeKey && plugin?.pausedByLock != true,
                onDismissNotice = { dismissedKey = noticeKey },
                // A holder that only needs Accessibility turned on is asked again with its own name for it: the new request makes the
                // holder say it once more (a notification that opens the setup).
                onAllowControl = when (controlAsk(plugin?.remoteControlRefused == true, plugin?.controlDenialCode, peerIsPhone() && plugin?.remoteLive == true)) {
                    ControlAsk.NONE -> null
                    ControlAsk.ON_THIS_SHARE -> ({ askHolderForControl() })
                    ControlAsk.NEW_VIEW -> ({ requestDesktopScreen() })
                },
                allowLabel = if (plugin?.controlDenialCode == org.desklink.mobile.webrtc.ScreenExchange.REASON_ACCESSIBILITY_OFF) stringResource(R.string.remote_ask_turn_on, deviceName()) else null,
                // The same conditions as the asking loop: not while the password is asked for or was declined, nor in View.
                asking = controlMode != ControlMode.View && !controlPasswordDeclined && plugin?.passwordPrompt == null,
                hint = hint,
                display = displayMode,
                touchHolder = peerIsPhone(),
                onRotate = { touch(); rotateView() },
                onBackKey = { touch(); mousePadPlugin()?.sendBackClick() },
                onHome = { touch(); mousePadPlugin()?.sendMiddleClick() },
                onRecents = { touch(); mousePadPlugin()?.sendForwardClick() },
                extendUnavailableOn = if (mirrorOnly()) deviceName() else null,
                onDisplay = { mode ->
                    touch()
                    if (mode != displayMode) {
                        displayMode = mode
                        org.desklink.mobile.plugins.screen.ScreenDisplay.choose(this@MousePadActivity, deviceId.orEmpty(), mode)
                        if (mode == org.desklink.mobile.plugins.screen.ScreenDisplay.EXTEND) {
                            // A monitor of its own: touch where you mean, 1:1, no crop. Its size is what is visible once the
                            // picture box has changed to match, so the request goes out through the measured-area path.
                            controlMode = ControlMode.Touch
                            fillScreen = false
                            extendAskPending = true
                        } else {
                            requestDesktopScreen()
                        }
                    }
                },
                moreMenu = { compact ->
                    androidx.compose.material3.DropdownMenu(expanded = more, onDismissRequest = { more = false }) {
                        if (compact) {
                            // The bottom pill is too narrow for these two: same switches, same names (Extend never crops, so no Fit).
                            if (displayMode != org.desklink.mobile.plugins.screen.ScreenDisplay.EXTEND) androidx.compose.material3.DropdownMenuItem(
                                text = { Text(stringResource(R.string.remote_zoom_fill)) },
                                trailingIcon = { androidx.compose.material3.Switch(checked = fillScreen, onCheckedChange = null) },
                                onClick = { more = false; touch(); fillScreen = !fillScreen },
                            )
                            androidx.compose.material3.DropdownMenuItem(
                                text = { Text(stringResource(R.string.remote_desk_sound)) },
                                trailingIcon = { androidx.compose.material3.Switch(checked = soundOn, onCheckedChange = null) },
                                onClick = { more = false; onSoundToggle() },
                            )
                        }
                        if (zoomTransform.scale > 1f) {
                            androidx.compose.material3.DropdownMenuItem(
                                text = { Text(stringResource(R.string.remote_zoom_reset)) },
                                onClick = { more = false; fillScreen = false; zoomTransform = DesktopViewTransform() },
                            )
                        }
                        if ((screenControlPlugin()?.remoteScreenCount ?: 1) > 1) {
                            androidx.compose.material3.DropdownMenuItem(
                                text = { Text(stringResource(R.string.remote_switch_screen)) },
                                onClick = { more = false; DeskLinkApplication.getInstance().switchRemoteScreen(deviceId) },
                            )
                        }
                        androidx.compose.material3.DropdownMenuItem(
                            text = { Text(stringResource(if (screenControlPlugin()?.remoteControlRefused == true) R.string.remote_ask_again else R.string.remote_screen_retry)) },
                            // Both start the view again, which brings the computer's permission prompt back.
                            onClick = { more = false; requestDesktopScreen() },
                        )
                        androidx.compose.material3.DropdownMenuItem(
                            text = { Text(stringResource(R.string.settings)) },
                            onClick = { more = false; openSettings() },
                        )
                    }
                },
            )
            if (!controlsVisible) {
                Bar(
                    Modifier
                        .align(Alignment.BottomEnd)
                        .windowInsetsPadding(WindowInsets.displayCutout)
                        .padding(16.dp),
                ) {
                    PillIcon(R.drawable.sym_expand_less, stringResource(R.string.remote_show_controls)) {
                        controlsVisible = true; touch()
                    }
                }
            }
        }
    }

    /** F2: what this screen asks the desk for (the switch shows it; a refusal falls back to mirror). */
    private var displayMode by mutableStateOf(org.desklink.mobile.plugins.screen.ScreenDisplay.MIRROR)

    /** "Edge to edge": fill the phone, cropping a little — never stretching.
     * Off by default: the whole desktop is visible at its true aspect. */
    private var fillScreen by mutableStateOf(false)

    private fun setSystemBarsHidden(hidden: Boolean) {
        // Edge to edge means the camera cutout's strip too: by default Android
        // keeps landscape apps out of it, leaving a black band on that side.
        if (android.os.Build.VERSION.SDK_INT >= android.os.Build.VERSION_CODES.P) {
            window.attributes = window.attributes.apply {
                layoutInDisplayCutoutMode = if (hidden) {
                    android.view.WindowManager.LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_SHORT_EDGES
                } else {
                    android.view.WindowManager.LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_DEFAULT
                }
            }
        }
        val controller = androidx.core.view.WindowCompat.getInsetsController(window, window.decorView)
        if (hidden) {
            controller.systemBarsBehavior =
                androidx.core.view.WindowInsetsControllerCompat.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE
            controller.hide(androidx.core.view.WindowInsetsCompat.Type.systemBars())
        } else {
            controller.show(androidx.core.view.WindowInsetsCompat.Type.systemBars())
        }
    }

    /** Whether the keyboard is on screen now — not whether our view has
     * focus: it keeps focus after Back dismisses the keyboard, and toggling on
     * focus then "hid" an already hidden keyboard. */
    private fun keyboardVisible(): Boolean =
        androidx.core.view.ViewCompat.getRootWindowInsets(window.decorView)
            ?.isVisible(androidx.core.view.WindowInsetsCompat.Type.ime()) == true

    private fun toggleKeyboard() {
        setKeyboardShown(!keyboardVisible())
    }

    private fun setKeyboardShown(shown: Boolean) {
        val view = keyboardView ?: return
        val controller = androidx.core.view.WindowCompat.getInsetsController(window, view)
        if (shown) {
            view.requestFocus()
            controller.show(androidx.core.view.WindowInsetsCompat.Type.ime())
        } else {
            controller.hide(androidx.core.view.WindowInsetsCompat.Type.ime())
        }
    }

    private fun feedback(kind: Int) {
        if (haptics) window.decorView.performHapticFeedback(kind)
    }

    private var lastNotReadyNotice = 0L

    /** Control is not ready (the link is being rebuilt, or the device has not announced it yet): say so and keep the picture. */
    private fun controlNotReady() {
        val now = SystemClock.uptimeMillis()
        if (now - lastNotReadyNotice < 3_000) return
        lastNotReadyNotice = now
        android.util.Log.w("DeskLink/MousePad", "no mousepad plugin for $deviceId: control is not ready")
        org.desklink.mobile.ui.compose.components.DeskToast.show(this, R.string.remote_control_not_ready, true)
    }

    private fun sendAcceleratedDelta(dragAmount: Offset) {
        // Never close the viewer because control is not ready: the person would see the screen vanish the moment they try to move the pointer.
        val plugin = mousePadPlugin() ?: run {
            controlNotReady()
            return
        }
        accelerationProfile.touchMoved(
            dragAmount.x * displayDpiMultiplier * currentSensitivity,
            dragAmount.y * displayDpiMultiplier * currentSensitivity,
            SystemClock.uptimeMillis()
        )
        val delta = accelerationProfile.commitAcceleratedMouseDelta(mouseDelta)
        if (delta.x != 0f || delta.y != 0f) {
            plugin.sendMouseDelta(delta.x, delta.y)
        }
    }

    /**
     * "Ask <holder> to turn it on" on a phone or tablet's live share: a control request on that share, never a new view. A new view
     * ended the share, and the holder's Android asked its person to share the screen again (single-use consent) while control was
     * still off: the "it only gives the share screen option" of 2026-12-09. The holder now posts "<this> wants to control this
     * device" with Turn on, and grants on this share by itself once the service is up.
     */
    private fun askHolderForControl() {
        screenControlPlugin()?.onControlAskSent(deviceName())
        if (!DeskLinkApplication.getInstance().requestRemoteControl(deviceId, explicit = true)) {
            screenControlPlugin()?.onRemoteControlDenied(getString(R.string.remote_screen_not_ready))
        }
    }

    private fun requestDesktopScreen() {
        controlPasswordDeclined = false
        // Extend: the view as it is now is what the computer is asked for (the coordinator reads it, now and on later re-asks).
        if (displayMode == org.desklink.mobile.plugins.screen.ScreenDisplay.EXTEND) {
            sentArea = viewMeasured?.area
            org.desklink.mobile.plugins.screen.ScreenDisplay.viewArea = sentArea
        }
        // No plugin: the computer is out of reach. Asked all the same: the coordinator says so and asks again once it is back.
        screenControlPlugin()?.onRemoteScreenRequesting()
        val requested = DeskLinkApplication.getInstance().requestRemoteView(
            deviceId,
            org.desklink.mobile.webrtc.WebRtcScreenDirection.DESKTOP_TO_PHONE,
        )
        if (!requested) ScreenControlPlugin.unreachable(getString(R.string.remote_screen_error))
    }

    private fun sendStopScreen() {
        DeskLinkApplication.getInstance().stopRemoteSession(deviceId)
    }

    private fun openSettings() {
        // Pointer speed and scroll direction live in Settings, Control.
        startActivity(
            Intent(this, org.desklink.mobile.ui.MainActivity::class.java)
                .putExtra(org.desklink.mobile.ui.MainActivity.EXTRA_SETTINGS_PAGE, org.desklink.mobile.ui.compose.screen.settings.SettingsPage.CONTROL.route)
                .addFlags(Intent.FLAG_ACTIVITY_REORDER_TO_FRONT),
        )
    }

    private fun mousePadPlugin(): MousePadPlugin? =
        DeskLinkApplication.getInstance().getDevicePlugin(deviceId, MousePadPlugin::class.java)

    /** Read as Compose state ([ScreenControlPlugin.of]): a plugin rebuilt after a reconnect redraws this screen. */
    private fun screenControlPlugin(): ScreenControlPlugin? =
        ScreenControlPlugin.of(deviceId) ?: DeskLinkApplication.getInstance().getDevicePlugin(deviceId, ScreenControlPlugin::class.java)

    private fun applyPrefs() {
        if (prefsApplied) {
            return
        }

        scrollDirection = if (prefs.getBoolean(getString(R.string.mousepad_scroll_direction), false)) {
            -1
        } else {
            1
        }

        // A percentage: 100 moves the content exactly with the fingers.
        scrollCoefficient = 1.0
        // Fixed defaults (no longer settings): the controls hide, the screen stays on.
        autoHideControls = true
        haptics = true
        window.addFlags(android.view.WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)

        val sensitivitySetting = prefs.getString(
            getString(R.string.mousepad_sensitivity_key),
            getString(R.string.mousepad_default_sensitivity)
        )
        currentSensitivity = when (sensitivitySetting) {
            "slowest" -> 0.2f
            "aboveSlowest" -> 0.5f
            "default" -> 1.0f
            "aboveDefault" -> 1.5f
            "fastest" -> 2.0f
            else -> 1.0f
        }

        accelerationProfile =
            PointerAccelerationProfileFactory.getProfileWithName(getString(R.string.mousepad_default_acceleration_profile))
        prefsApplied = true
    }

    /** What leaving the screen does to a live view of the desk. */
    enum class BackgroundAction { NONE, END_NOW, END_AFTER_GRACE }

    companion object {
        /** Whether an intent naming [asked] is for another computer than the one [shown]; one that names none is not. */
        internal fun isAnotherComputer(shown: String?, asked: String?): Boolean = asked != null && asked != shown

        /**
         * What a text-focus report does to the keyboard while control is held: up for a text field (every report, also after
         * Back put it away), down for anything else. Null (no control, or no report yet): leave it as it is.
         */
        fun keyboardForTextFocus(focus: org.desklink.mobile.plugins.screen.DesktopTextFocus?, input: Boolean): Boolean? =
            focus?.takeIf { input && it.serial > 0 }?.editable

        /** The desktop's `specialKey` code for a key of the key row (pinned by a literal table in a test). */
        fun specialKeyCode(key: DeskKey): Int = when (key) {
            DeskKey.ESCAPE -> SPECIAL_ESCAPE
            DeskKey.TAB -> SPECIAL_TAB
            DeskKey.SUPER -> SPECIAL_SUPER
            DeskKey.LEFT -> SPECIAL_LEFT
            DeskKey.UP -> SPECIAL_UP
            DeskKey.DOWN -> SPECIAL_DOWN
            DeskKey.RIGHT -> SPECIAL_RIGHT
            DeskKey.ENTER -> 12
            DeskKey.BACKSPACE -> 1
            DeskKey.DELETE -> 13
            DeskKey.HOME -> 10
            DeskKey.END -> 11
            DeskKey.PAGE_UP -> 8
            DeskKey.PAGE_DOWN -> 9
            DeskKey.PRINT -> 15
            DeskKey.INSERT -> 17
            DeskKey.CAPS_LOCK -> 18
            else -> 21 + (key.ordinal - DeskKey.F1.ordinal) // F1..F12
        }

        /** A view of the desk left running behind another app ends after this long. */
        const val BACKGROUND_GRACE_MS = 60_000L

        /** An Extend monitor holds the computer's windows: ending it moves them, so it gets a longer grace, screen off too. */
        const val EXTEND_BACKGROUND_GRACE_MS = 300_000L

        fun backgroundAction(
            interactive: Boolean,
            finishing: Boolean,
            changingConfiguration: Boolean,
            live: Boolean,
            pending: Boolean = false,
            extend: Boolean = false,
        ): BackgroundAction = when {
            finishing || changingConfiguration -> BackgroundAction.NONE
            !live -> if (pending) BackgroundAction.END_NOW else BackgroundAction.NONE
            !interactive && !extend -> BackgroundAction.END_NOW
            else -> BackgroundAction.END_AFTER_GRACE
        }

        private const val STANDARD_DPI = 240.0f
        private const val REASK_DEBOUNCE_MS = 500L
        private const val CONTROL_RETRY_MS = 3_000L
        private const val NOTICE_AUTO_HIDE_MS = 12_000L

        /**
         * What the strip's button does after control was refused ([code], the holder's reason). The person's own View only and a
         * holder that cannot be controlled get none; a phone or tablet whose share is live ([liveHolderShare]) is asked on that share;
         * anything else asks for the view again (a desk asks its portal anew).
         */
        @JvmStatic
        fun controlAsk(refused: Boolean, code: String?, liveHolderShare: Boolean): ControlAsk = when {
            !refused -> ControlAsk.NONE
            code == org.desklink.mobile.webrtc.ScreenExchange.REASON_NOT_ALLOWED || code == org.desklink.mobile.webrtc.ScreenExchange.REASON_NOT_SUPPORTED -> ControlAsk.NONE
            liveHolderShare -> ControlAsk.ON_THIS_SHARE
            else -> ControlAsk.NEW_VIEW
        }
        private const val HINT_MS = 7_000L
        private const val CONTROLS_HIDE_MS = 4_000L
        // Desktop `specialKey` codes (KeyListenerView.SpecialKeysMap, and the
        // desktop's `special_key_to_keysym`).
        private const val KEYS_HINT_SEEN = "remote_keys_hint_seen"
        private const val SPECIAL_TAB = 2
        private const val SPECIAL_LEFT = 4
        private const val SPECIAL_UP = 5
        private const val SPECIAL_RIGHT = 6
        private const val SPECIAL_DOWN = 7
        private const val SPECIAL_ESCAPE = 14
        private const val SPECIAL_SUPER = 40
    }
}

/** What the viewer's strip button does after control was refused ([MousePadActivity.controlAsk]). */
enum class ControlAsk { NONE, ON_THIS_SHARE, NEW_VIEW }
