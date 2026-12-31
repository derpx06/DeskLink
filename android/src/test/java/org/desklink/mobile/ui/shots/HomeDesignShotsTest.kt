/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.ui.shots

import org.desklink.mobile.R
import org.desklink.mobile.plugins.share.TransferRecord
import org.desklink.mobile.ui.compose.model.device.DeviceConnection
import org.desklink.mobile.ui.compose.screen.home.AllActionsScreen
import org.desklink.mobile.ui.compose.screen.home.ComputerRow
import org.desklink.mobile.ui.compose.screen.home.GlideFacts
import org.desklink.mobile.ui.compose.screen.home.HomeActions
import org.desklink.mobile.ui.compose.screen.home.HomeMedia
import org.desklink.mobile.ui.compose.screen.home.HomeState
import org.desklink.mobile.ui.compose.screen.home.HomeTransfer
import org.desklink.mobile.ui.compose.screen.home.LiveSessions
import org.desklink.mobile.ui.compose.screen.home.PaletteScreen
import org.desklink.mobile.ui.compose.screen.home.PhoneFacts
import org.desklink.mobile.ui.compose.screen.onboarding.FinishSetupCard
import org.desklink.mobile.ui.compose.screen.settings.PermissionRow
import org.desklink.mobile.ui.compose.DeskLinkPaletteTheme
import org.desklink.mobile.ui.compose.HighContrastDarkTokens
import org.desklink.mobile.ui.compose.HighContrastLightTokens
import org.desklink.mobile.ui.compose.LocalReducedMotion
import org.desklink.mobile.ui.compose.tokens
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/**
 * Home as designed (docs/design/home-design.html), inside the shell: greeting, the computer with no card, Now Playing chip, three
 * buttons, four-column shortcuts, Notes above Just arrived, Terminals preview. Tall windows (the whole scroll in one picture),
 * light and dark, at phone 360/411, sw600 and sw840 in both orientations, a floating-window width, font 1.3 and 2.0, high
 * contrast, right to left and reduced motion. Review only: nothing compares pixels, but every shot is checked for 48 dp
 * targets, names and words cut mid-way.
 */
abstract class HomeDesignShots : ShotTest() {
    private val desk = "manas-82xf"
    private val noop = HomeActions({}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {})
    private val computers = listOf(ComputerRow("d1", desk, DeviceConnection.LOCAL), ComputerRow("d2", "work-laptop", DeviceConnection.OFFLINE))
    private fun home(c: DeviceConnection, block: HomeState.() -> HomeState = { this }) = HomeState("d1", desk, c, computers).block()

    /** A real picture on disk, so the "Just arrived" tile shows a true thumbnail. */
    private fun picture(): String {
        val f = java.io.File(compose.activity.cacheDir, "holiday-photo.png")
        val b = android.graphics.Bitmap.createBitmap(240, 320, android.graphics.Bitmap.Config.ARGB_8888)
        val c = android.graphics.Canvas(b)
        c.drawColor(0xFF2D6CDF.toInt())
        c.drawCircle(170f, 90f, 50f, android.graphics.Paint().apply { color = 0xFFFFD36B.toInt() })
        c.drawRect(0f, 220f, 240f, 320f, android.graphics.Paint().apply { color = 0xFF1B8A5A.toInt() })
        java.io.FileOutputStream(f).use { b.compress(android.graphics.Bitmap.CompressFormat.PNG, 100, it) }
        return android.net.Uri.fromFile(f).toString()
    }

    private fun file(i: Int, name: String, minutesAgo: Long, size: Long, uri: String = "file:///x/$name") =
        TransferRecord("r$i", "d1", desk, name, size, i % 2 == 0, System.currentTimeMillis() - minutesAgo * 60_000, uri, null)

    private fun files() = listOf(
        file(1, "SciPyNumPy (2).pdf", 4, 4_400_000),
        file(2, "holiday-photo.png", 95, 3_400_000, picture()),
        file(3, "AI Roadmap Certificate.pdf", 600, 1_300_000),
    )

    private val sampleMedia = HomeMedia(
        player = "Chrome", players = listOf("Chrome"), title = "Chatbot Reply (A2UI)", artist = "Better Stack", playing = true, pending = false,
        canPlayPause = true, canNext = true, canPrevious = true, canSeek = true, lengthMs = 489_000, positionMs = 17_000, positionAt = 0, reportedPlaying = false,
        volume = 60, art = null, desk = desk, subtitleFallback = "On $desk",
    )
    private val setupRows = listOf(
        PermissionRow(R.drawable.sym_notifications, "Notification access", "Mirror and reply from your computer", false, id = "notification_access") { },
        PermissionRow(R.drawable.sym_call, "Calls", "Show, answer and dial calls on your computer", false, id = "calls", permissions = listOf("p")) { },
    )
    private fun busy() = home(DeviceConnection.LOCAL) {
        copy(
            rttMs = 33, media = sampleMedia, recent = files(), historyCount = 5, clipboardOn = true, canUnlock = true,
            live = LiveSessions(terminals = 2), terminalCount = 2, terminalNewest = "popquest",
            terminalLines = listOf("10:42 \u2713 build installed", "$ npm run refill-test", "PASS out-of-lives sheet", "$"), deskNotifications = 3,
        )
    }

    @Test fun connected() = shoot("hd-connected") { HomePage(busy(), noop) }

    @Test fun connectedNoMedia() = shoot("hd-nomedia") { HomePage(busy().copy(media = null), noop) }

    @Test fun connectedWithSetup() = shoot("hd-setup") {
        HomePage(busy().copy(serviceKeepsStopping = true, notificationsOff = true), noop) { FinishSetupCard(setupRows, expanded = false, onExpanded = {}, onAllowAll = {}) }
    }

    @Test fun connectedNothingYet() = shoot("hd-empty") { HomePage(home(DeviceConnection.LOCAL) { copy(rttMs = 9) }, noop) }

    @Test fun live() = shoot("hd-live") {
        HomePage(
            busy().copy(
                connection = DeviceConnection.AWAY, rttMs = 48, live = LiveSessions(screen = true, terminals = 2),
                transfer = HomeTransfer("holiday-photos.zip", "fast, over Wi-Fi", 0.42f, upload = true), terminalAttention = true,
            ),
            noop,
        )
    }

    @Test fun connecting() = shoot("hd-connecting") { HomePage(home(DeviceConnection.CONNECTING) { copy(recent = files()) }, noop) }

    @Test fun updateNeeded() = shoot("hd-update") { HomePage(busy().copy(updateNeeded = true), noop) }

    @Test fun offline() = shoot("hd-offline") { HomePage(home(DeviceConnection.OFFLINE) { copy(recent = files(), historyCount = 2, terminalCount = 1, terminalNewest = "popquest", terminalLines = listOf("$ npm test")) }, noop) }

    @Test fun unreachable() = shoot("hd-unreachable") { HomePage(home(DeviceConnection.UNAVAILABLE) { copy(recent = files(), historyCount = 2) }, noop) }

    @Test fun highContrast() = shoot("hd-hc") {
        DeskLinkPaletteTheme(if (tokens.isDark) HighContrastDarkTokens else HighContrastLightTokens) { HomePage(busy(), noop) }
    }

    @Test fun reducedMotion() = shoot("hd-reduced") {
        androidx.compose.runtime.CompositionLocalProvider(LocalReducedMotion provides true) { HomePage(busy(), noop) }
    }

    @Test fun allActions() = shoot("hd-actions") { AllActionsScreen(home(DeviceConnection.LOCAL) { copy(rttMs = 9) }, noop, onBack = {}) }

    @Test fun allActionsWithSteps() = shoot("hd-actions-steps") {
        AllActionsScreen(
            home(DeviceConnection.LOCAL) { copy(rttMs = 9, phone = PhoneFacts(missing = setOf("notification_access", "calls"), glide = GlideFacts(on = false, asking = true))) },
            noop, onBack = {},
        )
    }

    @Test fun allActionsOffline() = shoot("hd-actions-offline") { AllActionsScreen(home(DeviceConnection.OFFLINE), noop, onBack = {}) }

    @Test fun allActionsSearch() = shoot("hd-actions-search") {
        PaletteScreen(home(DeviceConnection.LOCAL) { copy(history = files(), recent = files()) }, noop, onClose = {}, onSendLink = {}, initialQuery = "o", all = true)
    }
}

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w411dp-h2300dp-xxhdpi")
class Phone411HomeDesignShots : HomeDesignShots() { override val form = "p411" }

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w360dp-h2300dp-xhdpi")
class Phone360HomeDesignShots : HomeDesignShots() { override val form = "p360" }

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w360dp-h2300dp-xhdpi")
class Phone360RtlHomeDesignShots : HomeDesignShots() {
    override val form = "p360-rtl"
    override val rtl = true
}

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w360dp-h2700dp-xhdpi")
class Phone360Font13HomeDesignShots : HomeDesignShots() {
    override val form = "p360-f13"
    @Before fun fontScale() = RuntimeEnvironment.setFontScale(1.3f)
}

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w360dp-h4600dp-xhdpi")
class Phone360Font20HomeDesignShots : HomeDesignShots() {
    override val form = "p360-f20"
    @Before fun fontScale() = RuntimeEnvironment.setFontScale(2.0f)
}

/** A floating window: narrow and short, no status bar. */
@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w320dp-h2400dp-xhdpi")
class FloatingHomeDesignShots : HomeDesignShots() { override val form = "float320" }

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w600dp-h1500dp-mdpi")
class Sw600PortHomeDesignShots : HomeDesignShots() { override val form = "sw600p" }

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w960dp-h700dp-land-mdpi")
class Sw600LandHomeDesignShots : HomeDesignShots() { override val form = "sw600l" }

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w840dp-h1280dp-mdpi")
class Sw840PortHomeDesignShots : HomeDesignShots() { override val form = "sw840p" }

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w1280dp-h900dp-land-mdpi")
class Sw840LandHomeDesignShots : HomeDesignShots() { override val form = "sw840l" }
