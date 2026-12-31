/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.ui.shots

import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Paint
import androidx.compose.foundation.background
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.unit.dp
import org.desklink.mobile.R
import org.desklink.mobile.plugins.capture.CaptureAction
import org.desklink.mobile.plugins.capture.CaptureActions
import org.desklink.mobile.plugins.capture.CaptureFrame
import org.desklink.mobile.plugins.capture.CapturePicture
import org.desklink.mobile.plugins.capture.CropOverlay
import org.desklink.mobile.plugins.capture.FilterBar
import org.desklink.mobile.plugins.capture.PageStrip
import org.desklink.mobile.plugins.capture.QrResultCard
import org.desklink.mobile.plugins.capture.Quad
import org.desklink.mobile.plugins.capture.ScanFilter
import org.desklink.mobile.plugins.capture.TextCheck
import org.desklink.mobile.plugins.mousepad.ControlMode
import org.desklink.mobile.plugins.mousepad.DeskControls
import org.desklink.mobile.plugins.mousepad.DeskKeyRow
import org.desklink.mobile.plugins.mousepad.StageStrip
import org.desklink.mobile.plugins.mousepad.ViewerStatus
import org.desklink.mobile.ui.compose.DeskLinkDarkTheme
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/**
 * The activity screens, state by state: the desk screen (toolbar, notices, stage strips, the status card before the picture)
 * on its fake desktop, always dark, and the Insert-from-phone screen (photo, crop, page, text, QR). The camera and the
 * permission prompt are the system's and are not drawn here.
 * `./gradlew testDebugUnitTest --tests "*ActivitiesShots*" -Ddesklink.shots=<dir>`.
 */
abstract class ActivitiesShots : ShotTest() {
    private val desk = "manas-82xf"
    private val ctx get() = compose.activity

    // ---- the desk screen ----------------------------------------------------------------------

    @Composable
    private fun Desktop(content: @Composable () -> Unit) {
        Box(Modifier.fillMaxSize().background(Brush.linearGradient(listOf(Color(0xFF2B3A67), Color(0xFF0F1426))))) { DeskLinkDarkTheme(ctx) { content() } }
    }

    private fun controls(
        mode: ControlMode = ControlMode.Touch, granted: Boolean = true, visible: Boolean = true, display: String = "mirror", soundOn: Boolean = false, fill: Boolean = false,
        keys: Boolean = false, reason: String? = null, askAgain: Boolean = false, asking: Boolean = true, hint: String? = null,
    ) = @Composable {
        val keyMods = androidx.compose.runtime.remember { org.desklink.mobile.plugins.mousepad.StickyModifiers().apply { ctrl = true } }
        Desktop {
            DeskControls(
                visible = visible, deviceName = desk, rttMs = 9, live = true, controlEnabled = granted, mode = mode,
                onMode = {}, onBack = {}, onEnd = {}, onLeft = {}, onRight = {}, onKeyboard = {}, onMore = {},
                reason = reason, onAllowControl = if (askAgain) ({}) else null, asking = asking, display = display, soundOn = soundOn, fill = fill, hint = hint,
                keys = { if (keys) DeskKeyRow(granted, keyMods, onKey = {}, onMod = {}, onModHold = {}) },
            )
        }
    }

    @Test fun deskTouch() = shootDark("a-desk-touch", controls(soundOn = true))
    @Test fun deskTouchpad() = shootDark("a-desk-touchpad", controls(ControlMode.Trackpad, fill = true))
    @Test fun deskView() = shootDark("a-desk-view", controls(ControlMode.View))
    @Test fun deskAsking() = shootDark("a-desk-asking", controls(granted = false))
    @Test fun deskViewOnlyAskAgain() = shootDark("a-desk-refused", controls(granted = false, askAgain = true, reason = "$desk's desktop lets this device watch its screen but not control it."))
    @Test fun deskDeclinedPassword() = shootDark("a-desk-declined", controls(granted = false, asking = false))
    @Test fun deskKeys() = shootDark("a-desk-keys", controls(ControlMode.Trackpad, keys = true))
    @Test fun deskHint() = shootDark("a-desk-hint", controls(hint = "These buttons control $desk, not this device"))
    @Test fun deskHidden() = shootDark("a-desk-hidden", controls(visible = false, granted = false, askAgain = true, reason = "Allow remote interaction on $desk"))
    @Test fun deskExtend() = shootDark("a-desk-extend", controls(display = "extend", soundOn = true))
    @Test fun deskExtendRefused() = shootDark("a-desk-extend-refused", controls(display = "extend", granted = false, askAgain = true, reason = "Allow remote interaction on $desk"))

    private fun stage(text: String) = @Composable { Desktop { Box(Modifier.fillMaxSize(), contentAlignment = Alignment.TopCenter) { StageStrip(text, Modifier.padding(top = 80.dp, start = 24.dp, end = 24.dp)) } } }

    @Test fun stageRequesting() = shootDark("a-stage-requesting", stage("Requesting live screen"))
    @Test fun stageLook() = shootDark("a-stage-look", stage("Waiting for you to allow it on $desk. Look at its screen."))
    @Test fun stageWaitingFrame() = shootDark("a-stage-waiting-frame", stage("Screen approved, waiting for the first picture…"))
    @Test fun stageConnected() = shootDark("a-stage-connected", stage("Live screen connected"))
    @Test fun stageControl() = shootDark("a-stage-control", stage("Remote control enabled"))
    @Test fun stagePaused() = shootDark("a-stage-paused", stage("The computer is locked. Its screen shows here once it is unlocked."))
    @Test fun stageStopped() = shootDark("a-stage-stopped", stage("Screen sharing stopped"))
    @Test fun stageInterrupted() = shootDark("a-stage-interrupted", stage("The connection to the computer was interrupted"))

    private fun status(extend: Boolean, waiting: Boolean, stage: String, timedOut: Boolean = false) = @Composable {
        Desktop { Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) { ViewerStatus(extend, desk, stage, waiting, {}, {}, timedOut = timedOut) } }
    }

    @Test fun statusMirrorAsking() = shootDark("a-status-mirror-asking", status(false, true, "Requesting live screen"))
    @Test fun statusMirrorLook() = shootDark("a-status-mirror-look", status(false, true, "Waiting for you to allow it on $desk. Look at its screen."))
    @Test fun statusMirrorTimeout() = shootDark("a-status-mirror-timeout", status(false, false, "The computer has not answered. Approve the screen-sharing prompt on your computer, then tap Try again.", timedOut = true))
    @Test fun statusMirrorError() = shootDark("a-status-mirror-error", status(false, false, "Could not show live screen"))
    @Test fun statusExtendAsking() = shootDark("a-status-extend-asking", status(true, true, "Requesting live screen"))
    @Test fun statusExtendNothing() = shootDark("a-status-extend-nothing", status(true, false, "Nobody has allowed it on manas-82xf yet. Allow it there, or try again.", timedOut = true))
    @Test fun statusExtendStopped() = shootDark("a-status-extend-stopped", status(true, false, "The link to $desk dropped."))

    // ---- Insert from phone --------------------------------------------------------------------

    /** A page on a table: a pale sheet with grey lines, tilted by being drawn in a darker photo. */
    private fun photo(): Bitmap = Bitmap.createBitmap(900, 1200, Bitmap.Config.ARGB_8888).also { b ->
        val c = Canvas(b); val p = Paint(Paint.ANTI_ALIAS_FLAG)
        c.drawColor(0xFF3B2F26.toInt())
        p.color = 0xFFF2EEE4.toInt(); c.drawRect(120f, 180f, 790f, 1040f, p)
        p.color = 0xFF9AA0B5.toInt()
        for (i in 0 until 14) c.drawRect(170f, 260f + i * 52f, 740f - (i % 3) * 90f, 280f + i * 52f, p)
        p.color = 0xFF2A2F45.toInt(); c.drawRect(170f, 215f, 480f, 240f, p)
    }
    private val quad = Quad(listOf(110f to 170f, 800f to 190f, 790f to 1050f, 120f to 1040f))

    private fun capture(kind: String, content: @Composable () -> Unit, secondary: String?, primary: String?, primaryEnabled: Boolean = true, target: String = "clipboard") = @Composable {
        val subtitle = when {
            kind == "text" || kind == "qr" -> "The text goes to the computer, nothing else"
            kind == "scan" && target == "file" -> "It goes to the computer as a PDF"
            else -> "It goes to the computer's clipboard"
        }
        val title = ctx.getString(org.desklink.mobile.plugins.capture.PhoneCapture.titleFor(kind), desk)
        DeskLinkDarkTheme(ctx) {
            CaptureFrame(
                onBack = {}, title = title, subtitle = subtitle,
                actions = { CaptureActions(secondary?.let { CaptureAction(it) {} }, primary?.let { CaptureAction(it) {} }, enabled = true, primaryEnabled = primaryEnabled) },
            ) { content() }
        }
    }

    @Test fun capturePhoto() = shootDark("c-photo", capture("photo", { CapturePicture(remember { photo() }, "The photo to send") }, "Retake", "Send"))
    @Test fun captureCorners() = shootDark("c-corners", capture("scan", { CropOverlay(remember { photo() }, quad, {}) }, "Retake", "Crop page", target = "file"))
    @Test fun capturePage() = shootDark("c-page", capture("scan", {
        androidx.compose.foundation.layout.Column(Modifier.fillMaxSize(), verticalArrangement = Arrangement.spacedBy(12.dp)) {
            Box(Modifier.weight(1f).fillMaxWidth()) { CapturePicture(remember { photo() }, "Page 3") }
            FilterBar(ScanFilter.GREY, {})
            PageStrip(remember { listOf(photo(), photo()) })
        }
    }, "Add page", "Send 3 pages", target = "file"))
    @Test fun captureTextFilled() = shootDark("c-text", capture("text", { TextCheck("Invoice 2041\nTotal due: 1,240.00\nPay by 30 Nov", {}, busy = false) }, "Retake", "Send"))
    @Test fun captureTextEmpty() = shootDark("c-text-empty", capture("text", { TextCheck("", {}, busy = false) }, "Retake", "Send", primaryEnabled = false))
    @Test fun captureQr() = shootDark("c-qr", capture("qr", { QrResultCard("https://github.com/derpx06/desklink/pull/42") }, "Scan again", "Send"))
    @Test fun captureQrWifi() = shootDark("c-qr-wifi", capture("qr", { QrResultCard("WIFI:S:Home-5G;T:WPA;P:correct-horse;;") }, "Scan again", "Send"))
}


@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w412dp-h800dp-xxhdpi")
class Phone412ActShots : ActivitiesShots() { override val form = "p412" }

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w360dp-h760dp-xhdpi")
class Phone360ActShots : ActivitiesShots() { override val form = "p360" }

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w360dp-h760dp-xhdpi")
class Phone360Font13ActShots : ActivitiesShots() {
    override val form = "p360-f13"
    @Before fun fontScale() = RuntimeEnvironment.setFontScale(1.3f)
}

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w360dp-h760dp-xhdpi")
class Phone360Font20ActShots : ActivitiesShots() {
    override val form = "p360-f20"
    @Before fun fontScale() = RuntimeEnvironment.setFontScale(2.0f)
}

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w412dp-h800dp-xxhdpi")
class Phone412Font13ActShots : ActivitiesShots() {
    override val form = "p412-f13"
    @Before fun fontScale() = RuntimeEnvironment.setFontScale(1.3f)
}

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w412dp-h800dp-xxhdpi")
class Phone412Font20ActShots : ActivitiesShots() {
    override val form = "p412-f20"
    @Before fun fontScale() = RuntimeEnvironment.setFontScale(2.0f)
}

/** A phone on its side: the desk screen's real orientation. */
@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w800dp-h360dp-xxhdpi")
class LandscapeActShots : ActivitiesShots() { override val form = "landscape" }

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w800dp-h360dp-xxhdpi")
class LandscapeFont13ActShots : ActivitiesShots() {
    override val form = "landscape-f13"
    @Before fun fontScale() = RuntimeEnvironment.setFontScale(1.3f)
}

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w640dp-h320dp-xhdpi")
class LandscapeFont20ActShots : ActivitiesShots() {
    override val form = "landscape-f20"
    @Before fun fontScale() = RuntimeEnvironment.setFontScale(2.0f)
}

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w840dp-h1000dp-xhdpi")
class TabletActShots : ActivitiesShots() { override val form = "tablet" }

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w412dp-h800dp-xxhdpi")
class RtlActShots : ActivitiesShots() {
    override val form = "rtl"
    override val rtl = true
}
