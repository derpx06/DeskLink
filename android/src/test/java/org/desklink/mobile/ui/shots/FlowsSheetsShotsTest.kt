/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.ui.shots

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.unit.dp
import org.desklink.mobile.R
import org.desklink.mobile.plugins.deskunlock.UnlockOffer
import org.desklink.mobile.plugins.deskunlock.UnlockSheet
import org.desklink.mobile.plugins.desksettings.AskConsentContent
import org.desklink.mobile.plugins.desksettings.Asks
import org.desklink.mobile.ui.about.AboutData
import org.desklink.mobile.ui.about.AboutPerson
import org.desklink.mobile.ui.compose.DeskLinkShape
import org.desklink.mobile.ui.compose.SessionPasswordDialog
import org.desklink.mobile.ui.compose.components.AccessibilityDisclosureDialog
import org.desklink.mobile.ui.compose.components.ConfirmSendDialog
import org.desklink.mobile.ui.compose.components.FirstShareDialog
import org.desklink.mobile.ui.compose.components.IncomingAsksBanner
import org.desklink.mobile.ui.compose.components.LocalInlineDialogs
import org.desklink.mobile.ui.compose.components.PairingProgressDialog
import org.desklink.mobile.ui.compose.components.PickComputerDialog
import org.desklink.mobile.ui.compose.components.ReplacePairingDialog
import org.desklink.mobile.ui.compose.components.UnpairDialog
import org.desklink.mobile.ui.compose.model.device.DeviceConnection
import org.desklink.mobile.ui.compose.model.device.DeviceUiModel
import org.desklink.mobile.ui.compose.screen.about.AboutScreen
import org.desklink.mobile.ui.compose.screen.home.ComputerRow
import org.desklink.mobile.ui.compose.screen.home.ComputersContent
import org.desklink.mobile.ui.compose.screen.home.HomeActions
import org.desklink.mobile.ui.compose.screen.home.HomeState
import org.desklink.mobile.ui.compose.screen.pairing.InstallLinkContent
import org.desklink.mobile.ui.compose.screen.share.ShareScreenRow
import org.desklink.mobile.ui.compose.tokens
import org.desklink.mobile.ui.compose.update.UpdateSheetActions
import org.desklink.mobile.ui.compose.update.UpdateSheetContent
import org.desklink.mobile.ui.compose.update.UpdateSheetModel
import org.desklink.mobile.update.InstallSource
import org.desklink.mobile.update.Note
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/** A sheet as the bottom-sheet window draws it (a window is not in the decor view the harness captures), over a dim page. */
@Composable
private fun Sheet(scrolls: Boolean = true, content: @Composable () -> Unit) {
    Box(Modifier.fillMaxSize().background(tokens.bg)) {
        Box(Modifier.fillMaxSize().background(Color.Black.copy(alpha = 0.32f)))
        Column(
            Modifier.align(Alignment.BottomCenter).widthIn(max = 560.dp).fillMaxWidth().clip(DeskLinkShape.sheet).background(tokens.surface2).then(if (scrolls) Modifier.verticalScroll(rememberScrollState()) else Modifier),
            horizontalAlignment = Alignment.CenterHorizontally,
        ) {
            Box(Modifier.padding(top = 16.dp, bottom = 12.dp).height(4.dp).widthIn(min = 32.dp).background(tokens.hairlineStrong, androidx.compose.foundation.shape.RoundedCornerShape(2.dp)))
            content()
        }
    }
}

/** A dialog over a page, drawn inline (see [LocalInlineDialogs]). */
@Composable
private fun OverPage(content: @Composable () -> Unit) {
    Box(Modifier.fillMaxSize().background(tokens.bg)) { CompositionLocalProvider(LocalInlineDialogs provides true) { content() } }
}

/**
 * The sheets, dialogs and small pieces of the pairing, setup and share flows in every state, for review: the update sheet in each
 * variant, the computers and install-link sheets, unlock, unpair, replace pairing, the session password, the first share, the
 * accessibility disclosure, the share and send-to-computer confirms, pairing progress, the ask banner, the ask consent screen,
 * the share list and About. Every shot also runs the touch-target, name and mid-word checks.
 */
abstract class FlowsSheetsShots : ShotTest() {
    private val notes = listOf(
        Note("Faster reconnects", "Back online in seconds after a Wi-Fi change.", "refresh"),
        Note("Pairing from the phone fixed", "No more waiting after you pair.", "swap"),
        Note("Clearer Terminals", "A plain message when the computer is offline.", "terminal"),
    )

    private fun update(source: InstallSource, required: Boolean = false, beta: Boolean = true) = UpdateSheetModel(
        version = "0.4.0", installed = "0.3.0", beta = beta, notes = notes, source = source,
        sizeText = if (source == InstallSource.GITHUB) "24 MB" else null,
        sha256 = if (source == InstallSource.GITHUB) "3f9a7c41d8e2b6055a1c9d4e7f20b3a86c5d1e9f04a7b2c8d3e6f1a09b5c1d2e" else null,
        required = required, requiredMajorMinor = "0.4",
    )

    private val noUpdate = UpdateSheetActions({}, {}, {}, {})

    @Test fun updateGithub() = shoot("sh-update-github") { Sheet { UpdateSheetContent(update(InstallSource.GITHUB), noUpdate) } }
    @Test fun updateGithubVerify() = shoot("sh-update-verify") { Sheet { UpdateSheetContent(update(InstallSource.GITHUB), noUpdate, verifyOpen = true) } }
    @Test fun updatePlay() = shoot("sh-update-play") { Sheet { UpdateSheetContent(update(InstallSource.GOOGLE_PLAY, beta = false), noUpdate) } }
    @Test fun updateFdroid() = shoot("sh-update-fdroid") { Sheet { UpdateSheetContent(update(InstallSource.FDROID), noUpdate) } }
    @Test fun updateRequired() = shoot("sh-update-required") { Sheet { UpdateSheetContent(update(InstallSource.GOOGLE_PLAY, required = true), noUpdate) } }

    private val state = HomeState("d1", "arch-desk", DeviceConnection.LOCAL, listOf(ComputerRow("d1", "arch-desk", DeviceConnection.LOCAL), ComputerRow("d2", "office-desk", DeviceConnection.OFFLINE)))
    private val none = HomeActions({}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {})

    @Test fun computers() = shoot("sh-computers") { Sheet(scrolls = false) { ComputersContent(state, {}, none) } }
    @Test fun installLink() = shoot("sh-install-link") { Sheet { InstallLinkContent() } }
    @Test fun unlock() = shoot("sh-unlock") { Box(Modifier.fillMaxSize().background(tokens.bg)) { UnlockSheet("arch-desk", UnlockOffer.REASON_BUTTON, {}, {}) } }

    @Test fun unpair() = shoot("sh-unpair") { OverPage { UnpairDialog("arch-desk", {}, {}) } }
    @Test fun replacePairing() = shoot("sh-replace") { OverPage { ReplacePairingDialog("arch-desk", {}, {}) } }
    @Test fun sessionPassword() = shoot("sh-password") { OverPage { SessionPasswordDialog(wrong = false, onSubmit = {}, onDismiss = {}) } }
    @Test fun sessionPasswordWrong() = shoot("sh-password-wrong") { OverPage { SessionPasswordDialog(wrong = true, onSubmit = {}, onDismiss = {}) } }
    @Test fun firstShare() = shoot("sh-first-share") { OverPage { FirstShareDialog("arch-desk", { _, _ -> }, {}) } }
    @Test fun a11yDisclosure() = shoot("sh-a11y") { OverPage { AccessibilityDisclosureDialog({}, {}) } }
    @Test fun confirmShare() = shoot("sh-confirm-share") { OverPage { ConfirmSendDialog("arch-desk", "2 files: holiday.mov, report.pdf", armed = true, onSend = {}, onCancel = {}) } }
    @Test fun confirmText() = shoot("sh-confirm-text") {
        OverPage { ConfirmSendDialog("arch-desk", "A selected paragraph of text that is sent whole, so it is all shown, however long it is.\n\n94 characters", armed = true, onSend = {}, onCancel = {}) }
    }
    @Test fun pickComputer() = shoot("sh-pick") { OverPage { PickComputerDialog("hello\n5 characters", listOf("arch-desk", "office-desk"), armed = true, onPick = {}, onCancel = {}) } }
    @Test fun progressVerifying() = shoot("sh-progress") { OverPage { PairingProgressDialog("Verifying with arch-desk…", paired = false, onCancel = {}) } }
    @Test fun progressPaired() = shoot("sh-progress-paired") { OverPage { PairingProgressDialog("Paired with arch-desk", paired = true, onCancel = {}) } }

    @Test fun asksBanner() = shoot("sh-asks") {
        Column(Modifier.fillMaxSize().background(tokens.bg)) {
            IncomingAsksBanner(listOf(Asks.Incoming("desk", "arch-desk", Asks.Feature.CALLS, 0), Asks.Incoming("desk", "arch-desk", Asks.Feature.CONTACTS, 0)), {}, {})
        }
    }
    @Test fun askConsent() = shoot("sh-ask-consent") { AskConsentContent("arch-desk asks to see your contacts", "Android asks next: tap Allow there.") {} }

    @Test fun shareList() = shoot("sh-share-list") {
        Column(Modifier.fillMaxSize().background(tokens.bg).padding(horizontal = 16.dp)) {
            ShareScreenRow(DeviceUiModel("d1", R.drawable.ic_device_laptop_32dp, "arch-desk", 0, isReachable = true, isPaired = true)) {}
            ShareScreenRow(DeviceUiModel("d2", R.drawable.ic_device_laptop_32dp, "office-desk", 0, isReachable = false, isPaired = true)) {}
        }
    }

    private val about = AboutData(
        name = "DeskLink", icon = R.drawable.desklink_mark, versionName = "0.3.0", build = "20300 · debug", developer = "derpx06",
        developerURL = "https://github.com/derpx06", bugURL = "https://github.com/derpx06/desklink-mobile/issues",
        sourceCodeURL = "https://github.com/derpx06/desklink-mobile", privacyURL = "https://example.org/privacy",
        upstreamAuthors = listOf(AboutPerson("KDE Connect author", R.string.developer)),
    )
    @Test fun aboutPage() = shoot("sh-about") { Box(Modifier.fillMaxSize().background(tokens.bg)) { AboutScreen(about, {}, {}, {}, onReplayTour = {}) } }
    @Test fun aboutWhatsNew() = shoot("sh-about-new") { Box(Modifier.fillMaxSize().background(tokens.bg)) { AboutScreen(about, {}, {}, {}, onReplayTour = {}, whatsNewOpen = true) } }
}

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w360dp-h860dp-xhdpi")
class Sheets360Shots : FlowsSheetsShots() { override val form = "p360" }

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w412dp-h900dp-xxhdpi")
class Sheets412Shots : FlowsSheetsShots() { override val form = "p412" }

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w360dp-h1200dp-xhdpi")
class Sheets360Font13Shots : FlowsSheetsShots() {
    override val form = "p360-f13"
    @Before fun fontScale() = RuntimeEnvironment.setFontScale(1.3f)
}

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w360dp-h1700dp-xhdpi")
class Sheets360Font20Shots : FlowsSheetsShots() {
    override val form = "p360-f20"
    @Before fun fontScale() = RuntimeEnvironment.setFontScale(2.0f)
}

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w412dp-h1200dp-xxhdpi")
class Sheets412Font13Shots : FlowsSheetsShots() {
    override val form = "p412-f13"
    @Before fun fontScale() = RuntimeEnvironment.setFontScale(1.3f)
}

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w412dp-h1700dp-xxhdpi")
class Sheets412Font20Shots : FlowsSheetsShots() {
    override val form = "p412-f20"
    @Before fun fontScale() = RuntimeEnvironment.setFontScale(2.0f)
}

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w840dp-h1100dp-xhdpi")
class SheetsTabletShots : FlowsSheetsShots() { override val form = "tablet" }

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w360dp-h860dp-xhdpi")
class SheetsRtlShots : FlowsSheetsShots() {
    override val form = "rtl"
    override val rtl = true
}
