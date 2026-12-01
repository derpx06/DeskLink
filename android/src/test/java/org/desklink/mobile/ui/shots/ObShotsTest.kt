/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.ui.shots

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.background
import androidx.compose.runtime.Composable
import org.desklink.mobile.QrPairing
import org.desklink.mobile.R
import org.desklink.mobile.ui.QrScanFlow
import org.desklink.mobile.ui.compose.screen.onboarding.OnboardingScreen
import org.desklink.mobile.ui.compose.screen.onboarding.GlanceScreen
import org.desklink.mobile.ui.compose.screen.guide.GuideScreen
import org.desklink.mobile.ui.compose.screen.onboarding.PermissionsChecklistScreen
import org.desklink.mobile.ui.compose.screen.onboarding.PermissionsSetupScreen
import org.desklink.mobile.ui.compose.screen.onboarding.FinishSetupCard
import org.desklink.mobile.ui.compose.screen.pairing.InstallLinkContent
import org.desklink.mobile.ui.compose.screen.pairing.NearbyComputer
import org.desklink.mobile.ui.compose.screen.pairing.PairCodeScreen
import org.desklink.mobile.ui.compose.screen.pairing.PairCodeState
import org.desklink.mobile.ui.compose.screen.pairing.PairStage
import org.desklink.mobile.ui.compose.screen.pairing.ScanScreen
import org.desklink.mobile.ui.compose.screen.pairing.WelcomeScreen
import org.desklink.mobile.ui.compose.screen.pairing.ShowCodeScreen
import org.desklink.mobile.ui.compose.screen.devices.YourDevice
import org.desklink.mobile.ui.compose.screen.devices.YourDevicesScreen
import org.desklink.mobile.plugins.permissions.PeerKind
import org.desklink.mobile.ui.compose.screen.settings.PermissionRow
import org.desklink.mobile.ui.compose.model.device.DeviceConnection
import org.desklink.mobile.ui.compose.screen.home.ComputerRow
import org.desklink.mobile.ui.compose.screen.home.HomeActions
import org.desklink.mobile.ui.compose.screen.home.HomeScreen
import org.desklink.mobile.ui.compose.screen.home.HomeState
import org.desklink.mobile.ui.compose.tokens
import com.google.zxing.BarcodeFormat
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/**
 * The onboarding redesign board: welcome, glance, tour, pairing, show code, Your devices, guide and setup, in four forms (phone,
 * font 1.3, tablet, landscape). Images land in `~/.cache/android-ui/shots/` as `<form>-ob-<screen>-<theme>.png`.
 */
abstract class ObShots : ShotTest() {
    private val state = HomeState("d1", "arch-desk", DeviceConnection.LOCAL, listOf(ComputerRow("d1", "arch-desk", DeviceConnection.LOCAL)))
    @Test fun welcome() = shoot("ob-welcome") { WelcomeScreen(onPair = {}, onSettings = {}, onShowCode = {}) }
    @Test fun choose() = shoot("ob-choose") { org.desklink.mobile.ui.compose.screen.pairing.PairChooseScreen({}, {}, {}, {}) }
    @Test fun primer() = shoot("ob-primer") { org.desklink.mobile.ui.compose.screen.pairing.CameraPrimerScreen({}, {}, {}) }
    @Test fun success() = shoot("ob-success") { org.desklink.mobile.ui.compose.screen.pairing.PairSuccessScreen("arch-desk", {}, {}) }
    @Test fun typeAddress() = shoot("ob-type-address") { org.desklink.mobile.ui.compose.screen.legacy.CustomDevicesScreen(listOf(org.desklink.mobile.ui.compose.screen.legacy.CustomHostRow("192.168.1.20", "Pinged in 4 milliseconds")), androidx.compose.material3.SnackbarHostState(), {}, { _, _ -> }, {}) }
    @Test fun accessGuide() = shoot("ob-access-guide") { org.desklink.mobile.ui.compose.screen.onboarding.AccessibilityGuideScreen(false, {}, {}, {}) }
    @Test fun setupSheet() = shoot("ob-setup-sheet") { androidx.compose.foundation.layout.Box(androidx.compose.ui.Modifier.fillMaxSize().background(tokens.surface2)) { org.desklink.mobile.ui.compose.screen.onboarding.SetupStepsContentForShot(rows) } }
    @Test fun devicesSheet() = shoot("ob-devices-sheet") { androidx.compose.foundation.layout.Box(androidx.compose.ui.Modifier.fillMaxSize().background(tokens.surface2)) { org.desklink.mobile.ui.compose.screen.devices.YourDevicesSheetContent(listOf(dev("a", "arch-desk", PeerKind.DESKTOP, DeviceConnection.LOCAL, 8, 12), dev("b", "Pixel 9", PeerKind.PHONE, DeviceConnection.OFFLINE, null, 0)), {}) } }
    @Test fun glance() = shoot("ob-glance") { GlanceScreen(onStart = {}, onSkip = {}) }
    @Test fun tour1() = shoot("ob-tour-1") { OnboardingScreen(0, {}, paired = false, onFinish = {}, onSkip = {}) }
    @Test fun tour3() = shoot("ob-tour-3") { OnboardingScreen(2, {}, paired = false, onFinish = {}, onSkip = {}) }
    @Test fun codes() = shoot("ob-codes") { PairCodeScreen(PairCodeState("arch-desk", "482913", PairStage.ASKED), {}, {}, {}) }
    @Test fun codesWaiting() = shoot("ob-codes-waiting") { PairCodeScreen(PairCodeState("arch-desk", "482913", PairStage.WAITING), {}, {}, {}) }
    @Test fun codesRefused() = shoot("ob-codes-refused") { PairCodeScreen(PairCodeState("arch-desk", null, PairStage.IDLE, "arch-desk said no. Try again, and accept the request on your computer."), {}, {}, {}) }
    @Test fun showCode() = shoot("ob-show-code") {
        val m = com.google.zxing.qrcode.QRCodeWriter().encode("desklink-demo-code-0123456789", BarcodeFormat.QR_CODE, 0, 0)
        ShowCodeScreen(m, "realme", {}, {})
    }
    private fun dev(id: String, name: String, kind: PeerKind, c: DeviceConnection, rtt: Int?, n: Int) = YourDevice(id, name, kind, c, rtt, n, 14, if (kind == PeerKind.PHONE) listOf("terminals", "unlock") else emptyList(), true)
    @Test fun devices() = shoot("ob-devices") {
        YourDevicesScreen(listOf(dev("a", "arch-desk", PeerKind.DESKTOP, DeviceConnection.LOCAL, 8, 12), dev("b", "Pixel 9", PeerKind.PHONE, DeviceConnection.OFFLINE, null, 0)), {}, {})
    }
    @Test fun devicesEmpty() = shoot("ob-devices-empty") { YourDevicesScreen(emptyList(), {}, {}) }
    @Test fun guide() = shoot("ob-guide") { GuideScreen(state, onBack = {}, onAction = {}) }
    @Test fun guideUnpaired() = shoot("ob-guide-unpaired") { GuideScreen(null, onBack = {}, onAction = {}) }
    private fun r(id: String, icon: Int, title: String, summary: String, granted: Boolean, perms: List<String> = emptyList(), unknown: Boolean = false) =
        PermissionRow(icon, title, summary, granted, unknown, id = id, permissions = perms) { }
    private val rows = listOf(
        r("notifications", R.drawable.sym_notifications_active, "Notifications", "Transfers, pairing and live sessions", true, listOf("n")),
        r("camera", R.drawable.sym_qr_code_scanner, "Camera", "Scan the code to pair", false, listOf("c")),
        r("notification_access", R.drawable.sym_notifications, "Notification access", "Mirror and reply from your computer", false),
        r("contacts", R.drawable.sym_person, "Contacts", "Share contacts with your computer", false, listOf("k")),
        r("battery", R.drawable.sym_battery_full, "Unrestricted battery", "Stay reachable in the background", false),
        r("oem", R.drawable.sym_restart_alt, "Keep DeskLink running", "Allow background activity and auto-launch so your computer stays connected.", false, unknown = true),
    )
    @Test fun setup() = shoot("ob-setup") { PermissionsSetupScreen(rows, onAllowAll = {}, onDone = {}) }
    @Test fun finish() = shoot("ob-finish") {
        HomePage(state, HomeActions({}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {})) { FinishSetupCard(rows, expanded = true, onExpanded = {}, onAllowAll = {}) }
    }
}

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w360dp-h780dp-xhdpi")
class PhoneObShots : ObShots() { override val form = "obphone" }

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w360dp-h780dp-xhdpi")
class Font13ObShots : ObShots() { override val form = "obfont"; @Before fun f() = RuntimeEnvironment.setFontScale(1.3f) }

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w840dp-h1180dp-mdpi")
class TabletObShots : ObShots() { override val form = "obtablet" }

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w780dp-h360dp-xhdpi")
class LandscapeObShots : ObShots() { override val form = "oblandscape" }
