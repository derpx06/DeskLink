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
import org.desklink.mobile.ui.compose.screen.home.HomeScreen
import org.desklink.mobile.ui.compose.screen.home.HomeState
import org.desklink.mobile.ui.compose.screen.home.HomeTransfer
import org.desklink.mobile.ui.compose.screen.home.LiveSessions
import org.desklink.mobile.ui.compose.screen.home.PaletteScreen
import org.desklink.mobile.ui.compose.screen.home.PhoneFacts
import org.desklink.mobile.ui.compose.screen.onboarding.FinishSetupCard
import org.desklink.mobile.ui.compose.screen.settings.PermissionRow
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/**
 * The Home slice of the redesign: the 88 dp header with three tonal buttons, the 4x2 quick actions, "Recently", and the full
 * "All actions" screen. Tall windows (the whole scroll in one picture), light and dark, 360 and 412 dp wide, at font 1.0, 1.3
 * and 2.0. Review only: nothing compares pixels, but every shot is checked for 48 dp targets, names and words cut mid-way.
 */
abstract class HomeRedesignShots : ShotTest() {
    private val desk = "manas-82xf"
    private val noop = HomeActions({}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {})
    private val computers = listOf(ComputerRow("d1", desk, DeviceConnection.LOCAL), ComputerRow("d2", "work-laptop", DeviceConnection.OFFLINE))
    private fun home(c: DeviceConnection, block: HomeState.() -> HomeState = { this }) = HomeState("d1", desk, c, computers).block()
    private fun file(i: Int, name: String, sent: Boolean, minutesAgo: Long, size: Long) =
        TransferRecord("r$i", "d1", desk, name, size, sent, System.currentTimeMillis() - minutesAgo * 60_000, "file:///x/$name", null)
    private val files = listOf(
        file(1, "Invoice-November.pdf", sent = false, minutesAgo = 4, size = 482_000),
        file(2, "holiday-photo.jpg", sent = true, minutesAgo = 95, size = 3_400_000),
    )
    private val sampleMedia = HomeMedia(
        player = "Spotify", players = listOf("Spotify"), title = "Lo-fi beats to code to", artist = "Chillhop", playing = true, pending = false,
        canPlayPause = true, canNext = true, canPrevious = true, canSeek = true, lengthMs = 200_000, positionMs = 60_000, positionAt = 0, reportedPlaying = false,
        volume = 60, art = null, desk = desk, subtitleFallback = "On $desk",
    )
    private val setupRows = listOf(
        PermissionRow(R.drawable.sym_notifications, "Notification access", "Mirror and reply from your computer", false, id = "notification_access") { },
        PermissionRow(R.drawable.sym_call, "Calls", "Show, answer and dial calls on your computer", false, id = "calls", permissions = listOf("p")) { },
    )

    @Test fun connected() = shoot("h2-connected") {
        HomeScreen(
            home(DeviceConnection.LOCAL) {
                copy(rttMs = 9, media = sampleMedia, recent = files, historyCount = 5, clipboardOn = true, clipboardPreview = "github.com/derpx06/desklink", terminalCount = 1, terminalNewest = "cargo test", terminalLines = listOf("test result: ok. 214 passed"), deskNotifications = 3)
            },
            noop,
        )
    }

    @Test fun connectedWithSetup() = shoot("h2-setup") {
        HomeScreen(home(DeviceConnection.LOCAL) { copy(rttMs = 9, recent = files) }, noop) { FinishSetupCard(setupRows, expanded = false, onExpanded = {}, onAllowAll = {}) }
    }

    @Test fun connectedNothingYet() = shoot("h2-empty") { HomeScreen(home(DeviceConnection.LOCAL) { copy(rttMs = 9) }, noop) }

    @Test fun live() = shoot("h2-live") {
        HomeScreen(
            home(DeviceConnection.AWAY) {
                copy(rttMs = 48, live = LiveSessions(screen = true, terminals = 2), transfer = HomeTransfer("holiday-photos.zip", "42% · fast lane", 0.42f, upload = true), recent = files, terminalAttention = true)
            },
            noop,
        )
    }

    @Test fun connecting() = shoot("h2-connecting") { HomeScreen(home(DeviceConnection.CONNECTING), noop) }

    @Test fun updateNeeded() = shoot("h2-update") { HomeScreen(home(DeviceConnection.LOCAL) { copy(updateNeeded = true, rttMs = 9) }, noop) }

    @Test fun offline() = shoot("h2-offline") { HomeScreen(home(DeviceConnection.OFFLINE) { copy(recent = files, historyCount = 2) }, noop) }

    @Test fun allActions() = shoot("h2-actions") { AllActionsScreen(home(DeviceConnection.LOCAL) { copy(rttMs = 9) }, noop, onBack = {}) }

    @Test fun allActionsWithSteps() = shoot("h2-actions-steps") {
        // A permission missing, the clipboard switch off here, Glide not on: the rows that carry a pill.
        AllActionsScreen(
            home(DeviceConnection.LOCAL) { copy(rttMs = 9, phone = PhoneFacts(missing = setOf("notification_access", "calls"), glide = GlideFacts(on = false, asking = true))) },
            noop, onBack = {},
        )
    }

    @Test fun allActionsOffline() = shoot("h2-actions-offline") { AllActionsScreen(home(DeviceConnection.OFFLINE), noop, onBack = {}) }

    @Test fun allActionsSearch() = shoot("h2-actions-search") {
        PaletteScreen(home(DeviceConnection.LOCAL) { copy(history = files, recent = files) }, noop, onClose = {}, onSendLink = {}, initialQuery = "o", all = true)
    }
}

@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [34], qualifiers = "w412dp-h3400dp-xxhdpi")
class Phone412HomeRedesignShots : HomeRedesignShots() { override val form = "p412" }

@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [34], qualifiers = "w360dp-h3400dp-xhdpi")
class Phone360HomeRedesignShots : HomeRedesignShots() { override val form = "p360" }

@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [34], qualifiers = "w360dp-h4600dp-xhdpi")
class Phone360Font13HomeRedesignShots : HomeRedesignShots() {
    override val form = "p360-f13"
    @Before fun fontScale() = RuntimeEnvironment.setFontScale(1.3f)
}

@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [34], qualifiers = "w360dp-h6000dp-xhdpi")
class Phone360Font20HomeRedesignShots : HomeRedesignShots() {
    override val form = "p360-f20"
    @Before fun fontScale() = RuntimeEnvironment.setFontScale(2.0f)
}

@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [34], qualifiers = "w412dp-h4200dp-xxhdpi")
class Phone412Font13HomeRedesignShots : HomeRedesignShots() {
    override val form = "p412-f13"
    @Before fun fontScale() = RuntimeEnvironment.setFontScale(1.3f)
}

@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [34], qualifiers = "w412dp-h5600dp-xxhdpi")
class Phone412Font20HomeRedesignShots : HomeRedesignShots() {
    override val form = "p412-f20"
    @Before fun fontScale() = RuntimeEnvironment.setFontScale(2.0f)
}

/** Two columns from 560 dp. */
@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [34], qualifiers = "w840dp-h1500dp-xhdpi")
class TabletHomeRedesignShots : HomeRedesignShots() { override val form = "tablet" }

/** Right to left (the glyph, the search button and the chevrons swap sides). */
@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [34], qualifiers = "w360dp-h3400dp-xhdpi")
class RtlHomeRedesignShots : HomeRedesignShots() {
    override val form = "rtl"
    override val rtl = true
}
