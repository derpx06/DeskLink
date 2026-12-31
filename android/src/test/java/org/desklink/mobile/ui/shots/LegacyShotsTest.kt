/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.ui.shots

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.ComposeView
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.compose.ui.viewinterop.AndroidView
import org.desklink.mobile.R
import org.desklink.mobile.ui.compose.components.AlertDialogCompose
import org.desklink.mobile.ui.compose.components.DeskDialog
import org.desklink.mobile.ui.compose.components.DeskSnackbar
import org.desklink.mobile.ui.compose.components.DialogAction
import org.desklink.mobile.ui.compose.components.EncryptionDialog
import org.desklink.mobile.ui.compose.components.LocalInlineDialogs
import org.desklink.mobile.ui.compose.components.LocalNoTapDelay
import org.desklink.mobile.ui.compose.components.ShareContactsDialog
import org.desklink.mobile.ui.compose.components.TilePickerDialog
import org.desklink.mobile.ui.compose.screen.legacy.AddressDialog
import org.desklink.mobile.ui.compose.screen.legacy.AppPrivacy
import org.desklink.mobile.ui.compose.screen.legacy.CustomDevicesScreen
import org.desklink.mobile.ui.compose.screen.legacy.CustomHostRow
import org.desklink.mobile.ui.compose.screen.legacy.FilterApp
import org.desklink.mobile.ui.compose.screen.legacy.NotificationFilterScreen
import org.desklink.mobile.ui.compose.screen.legacy.TrustedNetworksScreen
import org.desklink.mobile.ui.compose.tokens
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

@Composable
private fun OverPage(content: @Composable () -> Unit) {
    Box(Modifier.fillMaxSize().background(tokens.bg)) { CompositionLocalProvider(LocalInlineDialogs provides true, LocalNoTapDelay provides true) { content() } }
}

/**
 * The legacy dialogs and screens in the new chrome, for review: the ported system dialogs (contacts consent, encryption, the tile
 * picker, the fragment card, the screen-ask and audio-consent pop-ups), the toast bar, and the rebuilt address list, trusted
 * networks and notification apps. Every shot also runs the touch-target, name and mid-word checks.
 */
abstract class LegacyShots : ShotTest() {
    @Test fun contacts() = shoot("lg-contacts") { OverPage { ShareContactsDialog("arch-desk", {}, {}) } }
    @Test fun encryption() = shoot("lg-encryption") {
        OverPage { EncryptionDialog("My fingerprint\n3F:9A:7C:41:D8:E2:B6:05:5A:1C\n\narch-desk's fingerprint\n8E:20:B3:A8:6C:5D:1E:9F:04:A7\n\nProtocol version 9") {} }
    }
    @Test fun tiles() = shoot("lg-tiles") { OverPage { TilePickerDialog(listOf("Lock computer", "Keep awake", "Ring computer", "Send clipboard"), {}, {}) } }
    @Test fun fragmentCard() = shoot("lg-fragment") {
        Box(Modifier.fillMaxSize().background(tokens.bg), contentAlignment = Alignment.Center) {
            CompositionLocalProvider(LocalNoTapDelay provides true) {
                AndroidView(factory = { ctx ->
                    ComposeView(ctx).also { AlertDialogCompose.bind(it, "Allow location access", "DeskLink reads the Wi-Fi name with it, so it can look for computers only on the networks you trust.", "OK", "Cancel", {}, {}, {}) }
                })
            }
        }
    }
    @Test fun screenAsk() = shoot("lg-screen-ask") {
        OverPage { DeskDialog({}, title = stringResource(R.string.screen_share_prompt_title, "arch-desk"), text = { Text(stringResource(R.string.screen_share_prompt_text)) },
            confirm = DialogAction(stringResource(R.string.screen_share_prompt_allow)) {}, dismiss = DialogAction(stringResource(R.string.screen_share_prompt_not_now)) {}) }
    }
    /** The one prompt for view and control: primary, View only, Always allow, Not now. */
    @Test fun screenControlAsk() = shoot("lg-screen-control-ask") {
        OverPage { DeskDialog({}, title = stringResource(R.string.screen_control_prompt_title, "arch-desk"), text = { Text(stringResource(R.string.screen_control_prompt_text, "arch-desk")) },
            confirm = DialogAction(stringResource(R.string.screen_control_prompt_allow)) {}, dismiss = DialogAction(stringResource(R.string.screen_share_prompt_not_now)) {},
            extra = DialogAction(stringResource(R.string.screen_control_prompt_view_only)) {}, extra2 = DialogAction(stringResource(R.string.screen_share_prompt_always)) {}) }
    }
    @Test fun audioAsk() = shoot("lg-audio-ask") {
        OverPage { DeskDialog({}, title = stringResource(R.string.audio_consent_mic, "arch-desk"), text = { Text(stringResource(R.string.audio_consent_mic_text, "arch-desk")) },
            confirm = DialogAction(stringResource(R.string.audio_allow)) {}, dismiss = DialogAction(stringResource(R.string.audio_deny)) {}) }
    }
    @Test fun toast() = shoot("lg-toast") {
        Box(Modifier.fillMaxSize().background(tokens.bg), contentAlignment = Alignment.BottomCenter) { DeskSnackbar("Saved to Notes", Modifier.padding(12.dp)) }
    }

    private val hosts = listOf(CustomHostRow("192.168.1.20", "Answered in 4 ms"), CustomHostRow("my-pc.local", "No answer. Check that DeskLink is open on it."), CustomHostRow("office-desk.example.internal", "Pinging…"))
    @Test fun addressesEmpty() = shoot("lg-addresses-empty") { CustomDevicesScreen(emptyList(), SnackbarHostState(), {}, { _, _ -> }, {}) }
    @Test fun addressesList() = shoot("lg-addresses") { CustomDevicesScreen(hosts, SnackbarHostState(), {}, { _, _ -> }, {}) }
    @Test fun addressDialog() = shoot("lg-address-dialog") { OverPage { AddressDialog(-1, hosts, {}, {}) } }
    @Test fun networksAll() = shoot("lg-networks-all") { TrustedNetworksScreen(true, emptyList(), null, {}, {}, {}, {}) }
    @Test fun networksList() = shoot("lg-networks") { TrustedNetworksScreen(false, listOf("Home Wi-Fi", "Office 5G"), "Cafe Guest", {}, {}, {}, {}) }
    @Test fun networksEmpty() = shoot("lg-networks-empty") { TrustedNetworksScreen(false, emptyList(), "Home Wi-Fi", {}, {}, {}, {}) }

    private val apps = listOf(FilterApp("a.mail", "Mail", null, true), FilterApp("a.chat", "Chat", null, false), FilterApp("a.cal", "Calendar with a very long name that has to wrap", null, true))
    @Test fun appsLoading() = shoot("lg-apps-loading") { NotificationFilterScreen(false, false, null, { AppPrivacy(false, false) }, {}, {}, {}, { _, _ -> }, { _, _, _ -> }) }
    @Test fun appsList() = shoot("lg-apps") { NotificationFilterScreen(true, false, apps, { AppPrivacy(false, true) }, {}, {}, {}, { _, _ -> }, { _, _, _ -> }) }
}

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w360dp-h860dp-xhdpi")
class Legacy360Shots : LegacyShots() { override val form = "p360" }

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w412dp-h900dp-xxhdpi")
class Legacy412Shots : LegacyShots() { override val form = "p412" }

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w360dp-h1200dp-xhdpi")
class Legacy360Font13Shots : LegacyShots() {
    override val form = "p360-f13"
    @Before fun fontScale() = RuntimeEnvironment.setFontScale(1.3f)
}

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w360dp-h1700dp-xhdpi")
class Legacy360Font20Shots : LegacyShots() {
    override val form = "p360-f20"
    @Before fun fontScale() = RuntimeEnvironment.setFontScale(2.0f)
}

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w412dp-h1200dp-xxhdpi")
class Legacy412Font13Shots : LegacyShots() {
    override val form = "p412-f13"
    @Before fun fontScale() = RuntimeEnvironment.setFontScale(1.3f)
}

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w412dp-h1700dp-xxhdpi")
class Legacy412Font20Shots : LegacyShots() {
    override val form = "p412-f20"
    @Before fun fontScale() = RuntimeEnvironment.setFontScale(2.0f)
}

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w840dp-h1100dp-xhdpi")
class LegacyTabletShots : LegacyShots() { override val form = "tablet" }

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w360dp-h860dp-xhdpi")
class LegacyRtlShots : LegacyShots() {
    override val form = "rtl"
    override val rtl = true
}
