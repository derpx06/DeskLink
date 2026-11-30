/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.ui.shots

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import org.desklink.mobile.plugins.desksettings.DeskSettingsState
import org.desklink.mobile.ui.compose.DeskLinkType
import org.desklink.mobile.ui.compose.components.DialogAction
import org.desklink.mobile.ui.compose.components.DeskDialog
import org.desklink.mobile.ui.compose.components.DeskSnackbar
import org.desklink.mobile.ui.compose.components.DeskTextField
import org.desklink.mobile.ui.compose.components.LocalInlineDialogs
import org.desklink.mobile.ui.compose.components.frosted
import org.desklink.mobile.ui.compose.components.frostSource
import org.desklink.mobile.ui.compose.components.glass
import org.desklink.mobile.ui.compose.components.rememberFrostSource
import org.desklink.mobile.ui.compose.model.device.DeviceConnection
import org.desklink.mobile.ui.compose.screen.guide.GuideScreen
import org.desklink.mobile.ui.compose.screen.home.ComputerRow
import org.desklink.mobile.ui.compose.screen.home.HomeState
import org.desklink.mobile.ui.compose.screen.settings.DeskSettings
import org.desklink.mobile.ui.compose.screen.settings.GUIDE_ROUTE
import org.desklink.mobile.ui.compose.screen.settings.SettingsActions
import org.desklink.mobile.ui.compose.screen.settings.SettingsTab
import org.desklink.mobile.ui.compose.tokens
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/** Dialogs, the Get started guide (page and Settings pane) and the frosted bar, for review. */
abstract class ChromeShots : ShotTest() {
    @Composable
    private fun Over(content: @Composable () -> Unit) {
        Box(Modifier.fillMaxSize()) {
            Column(Modifier.fillMaxSize().padding(24.dp)) { repeat(8) { Text("A page behind the dialog, row $it", style = DeskLinkType.rowTitle, color = tokens.text, modifier = Modifier.padding(8.dp)) } }
            CompositionLocalProvider(LocalInlineDialogs provides true) { content() }
        }
    }

    @Test fun inputEmpty() = shoot("ch-dialog-input-empty") {
        Over {
            DeskDialog({}, "Send a link", DialogAction("Send", enabled = false) {}, DialogAction("Cancel") {}) {
                DeskTextField("", {}, Modifier.fillMaxWidth(), singleLine = true, placeholder = "https://", name = "Send a link")
            }
        }
    }

    @Test fun inputFilled() = shoot("ch-dialog-input-filled") {
        Over {
            DeskDialog({}, "Send a link", DialogAction("Send") {}, DialogAction("Cancel") {}) {
                DeskTextField("https://example.com/docs", {}, Modifier.fillMaxWidth(), singleLine = true, placeholder = "https://", name = "Send a link")
            }
        }
    }

    @Test fun inputError() = shoot("ch-dialog-input-error") {
        Over {
            DeskDialog({}, "Rename folder", DialogAction("Rename", enabled = false) {}, DialogAction("Cancel") {}) {
                DeskTextField("a/b", {}, Modifier.fillMaxWidth(), singleLine = true, label = "Name", isError = true, supportingText = "A name cannot contain a slash")
            }
        }
    }

    @Test fun confirmDestructive() = shoot("ch-dialog-confirm") {
        Over { DeskDialog({}, "Unpair arch-desk?", DialogAction("Unpair", destructive = true) {}, DialogAction("Cancel") {}) { Text("Files and clipboard stop syncing until you pair again.") } }
    }

    @Test fun threeButtons() = shoot("ch-dialog-three") {
        Over { DeskDialog({}, "Open this link?", DialogAction("Open") {}, DialogAction("Cancel") {}, extra = DialogAction("App info") {}) { Text("It opens in the browser on this device.") } }
    }

    @Test fun inform() = shoot("ch-dialog-info") {
        Over { DeskDialog({}, "Encryption", DialogAction("OK") {}) { Text("Both fingerprints match.") } }
    }

    @Test fun snackbar() = shoot("ch-snackbar") {
        Over { Box(Modifier.fillMaxSize().padding(12.dp), contentAlignment = Alignment.BottomCenter) { DeskSnackbar("Moved 3 files to Bucket", actionLabel = "Undo") } }
    }

    private val state = HomeState("d1", "arch-desk", DeviceConnection.LOCAL, listOf(ComputerRow("d1", "arch-desk", DeviceConnection.LOCAL)))

    @Test fun guidePage() = shoot("ch-guide") { GuideScreen(state, onBack = {}, onAction = {}) }
    @Test fun guideUnpaired() = shoot("ch-guide-unpaired") { GuideScreen(null, onBack = {}, onAction = {}) }

    private val desk = DeskSettings(
        id = "d1", name = "arch-desk", clipboardOn = true, notificationsOn = true, key = "3C:91:0B:7E",
        remote = DeskSettingsState(keepAwake = true, clipboard = true, notifications = true, relayConfigured = true, relay = false, commandAlerts = true, unlockNearby = false, sessionPasswordSet = true),
        callsOn = true, deskSoundOn = true, deskSoundVolume = 70, glideOn = true, accessibilityOn = false, contactsOn = true,
        contactsReadable = true, ready = true, peerVersion = "0.3.0",
    )
    private val noop = SettingsActions(onPhoneClipboard = {}, onPhoneNotifications = {}, onDeskSetting = { _, _ -> }, onPhoneMedia = {}, onUnpair = {}, onEncryptionInfo = {}, onRecreate = {}, onMessage = {})

    @Test fun guideInSettingsPane() = shoot("ch-guide-pane") {
        SettingsTab(desk, noop, GUIDE_ROUTE, onOpen = {}, onBack = {}, waitingPermissions = 0, about = {}, guide = { back -> GuideScreen(state, back, {}) })
    }

    @Test fun frostedBar() = shoot("ch-frosted-bar") {
        val source = rememberFrostSource()
        Box(Modifier.fillMaxSize()) {
            Column(Modifier.fillMaxSize().frostSource(source).verticalScroll(rememberScrollState()).padding(16.dp)) {
                repeat(14) { Box(Modifier.fillMaxWidth().padding(vertical = 6.dp).height(64.dp).glass(RoundedCornerShape(16.dp), strong = it % 2 == 0)) { Text("Row $it", Modifier.padding(20.dp), color = tokens.text) } }
            }
            Box(Modifier.align(Alignment.BottomCenter).navigationBarsPadding().padding(12.dp).fillMaxWidth().height(64.dp).frosted(source, RoundedCornerShape(26.dp)), contentAlignment = Alignment.Center) {
                Text("Frosted bar", color = tokens.text)
            }
        }
    }
}

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w412dp-h900dp-xxhdpi")
class ChromePhoneShots : ChromeShots() { override val form = "p412" }

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w360dp-h900dp-xhdpi")
class ChromePhone360Shots : ChromeShots() { override val form = "p360" }

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w1066dp-h712dp-mdpi")
class ChromeTabletLandShots : ChromeShots() { override val form = "tab-land" }

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w712dp-h1066dp-mdpi")
class ChromeTabletPortShots : ChromeShots() { override val form = "tab-port" }

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w360dp-h900dp-xhdpi")
class ChromeRtlShots : ChromeShots() { override val form = "rtl"; override val rtl = true }
