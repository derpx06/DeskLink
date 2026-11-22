/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.ui.shots

import org.desklink.mobile.R
import org.desklink.mobile.plugins.share.TransferRecord
import org.desklink.mobile.ui.QrScanFlow
import org.desklink.mobile.ui.compose.model.device.DeviceConnection
import org.desklink.mobile.ui.compose.screen.home.AllActionsScreen
import org.desklink.mobile.ui.compose.screen.home.ComputerRow
import org.desklink.mobile.ui.compose.screen.home.HomeActions
import org.desklink.mobile.ui.compose.screen.home.HomeMedia
import org.desklink.mobile.ui.compose.screen.home.HomeScreen
import org.desklink.mobile.ui.compose.screen.home.HomeState
import org.desklink.mobile.ui.compose.screen.home.PaletteScreen
import org.desklink.mobile.ui.compose.screen.onboarding.FinishSetupCard
import org.desklink.mobile.ui.compose.screen.onboarding.GlanceScreen
import org.desklink.mobile.ui.compose.screen.onboarding.OnboardingScreen
import org.desklink.mobile.ui.compose.screen.onboarding.PermissionsChecklistScreen
import org.desklink.mobile.ui.compose.screen.pairing.NearbyComputer
import org.desklink.mobile.ui.compose.screen.pairing.PairCodeScreen
import org.desklink.mobile.ui.compose.screen.pairing.PairCodeState
import org.desklink.mobile.ui.compose.screen.pairing.PairStage
import org.desklink.mobile.ui.compose.screen.pairing.ScanScreen
import org.desklink.mobile.ui.compose.screen.pairing.WelcomeScreen
import org.desklink.mobile.ui.compose.screen.licenses.LicensesScreen
import org.desklink.mobile.ui.compose.screen.settings.PermissionRow
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/** The Home / onboarding / pairing slice (ui3-home) at sw320, sw600, sw840, landscape, and font 2.0. */
abstract class Ui3HomeShots : ShotTest() {
    private val desk = "manas-82xf"
    private val noop = HomeActions({}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {})
    private val computers = listOf(ComputerRow("d1", desk, DeviceConnection.LOCAL), ComputerRow("d2", "work-laptop", DeviceConnection.OFFLINE))
    private fun home(c: DeviceConnection, block: HomeState.() -> HomeState = { this }) = HomeState("d1", desk, c, computers).block()
    private fun file(i: Int, name: String, minutesAgo: Long) =
        TransferRecord("r$i", "d1", desk, name, 482_000, i % 2 == 0, System.currentTimeMillis() - minutesAgo * 60_000, "file:///x/$name", null)
    private val files = listOf(file(1, "Invoice-November.pdf", 4), file(2, "holiday-photo.jpg", 95))
    private val media = HomeMedia(
        player = "Spotify", players = listOf("Spotify"), title = "Lo-fi beats to code to", artist = "Chillhop", playing = true, pending = false,
        canPlayPause = true, canNext = true, canPrevious = true, canSeek = true, lengthMs = 200_000, positionMs = 60_000, positionAt = 0, reportedPlaying = false,
        volume = 60, art = null, desk = desk, subtitleFallback = "On $desk",
    )
    private val missing = listOf(
        PermissionRow(R.drawable.sym_restart_alt, "Keep DeskLink running", "Allow background activity and auto-launch.", false, true, id = "oem") { },
        PermissionRow(R.drawable.sym_accessibility_new, "Accessibility", "Let $desk control this phone", false, id = "accessibility") { },
    )

    @Test fun homeBusy() = shoot("u3-home") {
        HomeScreen(home(DeviceConnection.LOCAL) { copy(rttMs = 23, media = media, recent = files, historyCount = 2, serviceKeepsStopping = true) }, noop) {
            FinishSetupCard(missing, expanded = false, onExpanded = {}, onAllowAll = {})
        }
    }

    // A browser tab with no track: the title is the player's name, so the subtitle must not repeat it.
    @Test fun homeBareBrowserMedia() = shoot("u3-home-chrome") {
        HomeScreen(home(DeviceConnection.LOCAL) { copy(rttMs = 23, media = this@Ui3HomeShots.media.copy(player = "Chrome", players = listOf("Chrome"), title = "Chrome", artist = "", subtitleFallback = "On $desk"), recent = files) }, noop)
    }

    @Test fun homeSetupOpen() = shoot("u3-home-open") {
        HomeScreen(home(DeviceConnection.LOCAL) { copy(rttMs = 23, recent = files) }, noop) {
            FinishSetupCard(missing, expanded = true, onExpanded = {}, onAllowAll = {})
        }
    }

    @Test fun homeOffline() = shoot("u3-home-offline") { HomeScreen(home(DeviceConnection.OFFLINE) { copy(recent = files) }, noop) }

    @Test fun allActions() = shoot("u3-actions") { AllActionsScreen(home(DeviceConnection.LOCAL) { copy(rttMs = 9) }, noop, onBack = {}) }

    @Test fun paletteNothing() = shoot("u3-palette-none") {
        PaletteScreen(home(DeviceConnection.LOCAL), noop, onClose = {}, onSendLink = {}, initialQuery = "zzzqq", focusSearch = false)
    }

    @Test fun scan() = shoot("u3-scan") {
        ScanScreen(listOf(NearbyComputer("d1", desk)), camera = false, cameraBlocked = true, onAllowCamera = {}, onCode = {}, onPairNearby = {}, onClose = {})
    }

    @Test fun scanStopped() = shoot("u3-scan-stopped") {
        ScanScreen(listOf(NearbyComputer("d1", desk)), camera = true, scanning = false, stopped = QrScanFlow.State.Stopped("That is not a DeskLink code."), onAllowCamera = {}, onCode = {}, onPairNearby = {}, onClose = {})
    }

    @Test fun pairCode() = shoot("u3-code") { PairCodeScreen(PairCodeState(desk, "482913", PairStage.ASKED), {}, {}, {}) }

    @Test fun pairCodeRefused() = shoot("u3-code-refused") {
        PairCodeScreen(PairCodeState(desk, null, PairStage.IDLE, "$desk said no. Try again, and accept the request on your computer."), {}, {}, {})
    }

    @Test fun welcome() = shoot("u3-welcome") { WelcomeScreen(onPair = {}, onSettings = {}) }

    @Test fun glance() = shoot("u3-glance") { GlanceScreen(onStart = {}, onSkip = {}) }

    @Test fun tour0() = shoot("u3-tour0") { OnboardingScreen(0, {}, false, {}, {}) }
    @Test fun tour1() = shoot("u3-tour1") { OnboardingScreen(1, {}, false, {}, {}) }
    @Test fun tour2() = shoot("u3-tour2") { OnboardingScreen(2, {}, false, {}, {}) }

    @Test fun checklistXiaomi() = shoot("u3-checklist") {
        PermissionsChecklistScreen(desk, missing + PermissionRow(R.drawable.sym_battery_full, "Unrestricted battery", "Stay reachable", true, id = "battery") { }, manufacturer = "Xiaomi", onDone = {})
    }

    @Test fun licenses() = shoot("u3-licenses") { LicensesScreen(kotlinx.coroutines.flow.MutableSharedFlow()) }
}

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w320dp-h900dp-xhdpi")
class Sw320Ui3Home : Ui3HomeShots() { override val form = "sw320" }

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w600dp-h960dp-mdpi")
class Sw600Ui3Home : Ui3HomeShots() { override val form = "sw600" }

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w840dp-h900dp-mdpi")
class Sw840Ui3Home : Ui3HomeShots() { override val form = "sw840" }

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w700dp-h340dp-land-xhdpi")
class LandUi3Home : Ui3HomeShots() { override val form = "land" }

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w320dp-h1800dp-xhdpi")
class Font2Ui3Home : Ui3HomeShots() {
    override val form = "font2"
    @Before fun fontScale() = RuntimeEnvironment.setFontScale(2.0f)
}
