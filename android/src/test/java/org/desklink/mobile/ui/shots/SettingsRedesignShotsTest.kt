/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.ui.shots

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import org.desklink.mobile.R
import org.desklink.mobile.ui.compose.components.ScreenHeader
import org.desklink.mobile.ui.about.AboutData
import org.desklink.mobile.ui.about.AboutPerson
import org.desklink.mobile.ui.compose.screen.about.AboutScreen
import org.desklink.mobile.ui.compose.tokens
import org.desklink.mobile.plugins.desksettings.DeskSettingsState
import org.desklink.mobile.ui.compose.screen.settings.DeskSettings
import org.desklink.mobile.ui.compose.screen.settings.SettingsActions
import org.desklink.mobile.ui.compose.screen.settings.SettingsPage
import org.desklink.mobile.ui.compose.screen.settings.SettingsTab
import org.desklink.mobile.ui.compose.update.CheckStatus
import org.desklink.mobile.ui.compose.update.UpdatesSettings
import org.desklink.mobile.ui.compose.update.UpdatesSettingsActions
import org.desklink.mobile.ui.compose.update.UpdatesSettingsModel
import org.desklink.mobile.update.Channel
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/**
 * The Settings slice of the redesign: the list (connected, offline, no computer, search with and without a match), each of the six
 * sections, the parts of Sharing a link lands on, and the waiting and permission rows. Review only: every shot is checked for 48 dp
 * targets and for words cut mid-way.
 */
abstract class SettingsRedesignShots : ShotTest() {
    private val desk = "manas-82xf"

    private fun deskSettings(ready: Boolean = true, accessibility: Boolean = false, glide: Boolean = true, contactsReadable: Boolean = true) = DeskSettings(
        id = "d1", name = desk, clipboardOn = true, notificationsOn = true, key = "3C:91:0B:7E",
        remote = if (ready) DeskSettingsState(keepAwake = true, clipboard = true, notifications = true, relayConfigured = true, relay = false, commandAlerts = true, unlockNearby = false, sessionPasswordSet = true) else null,
        callsOn = true, deskSoundOn = true, deskSoundVolume = 70, glideOn = glide, accessibilityOn = accessibility, contactsOn = true,
        contactsReadable = contactsReadable, ready = ready, peerVersion = "0.3.0",
    )

    private val noop = SettingsActions(onPhoneClipboard = {}, onPhoneNotifications = {}, onDeskSetting = { _, _ -> }, onPhoneMedia = {}, onUnpair = {}, onEncryptionInfo = {}, onRecreate = {}, onMessage = {})

    private val none = UpdatesSettingsActions({}, {}, {}, {}, {})
    private val updates: @Composable () -> Unit = {
        UpdatesSettings(UpdatesSettingsModel(true, true, true, Channel.BETA, false, CheckStatus.UpToDate("0.3.0", "Nov 17, 20:04"), null), none)
    }

    private val aboutData = AboutData(
        "DeskLink", R.drawable.desklink_mark, "0.3.0", build = "20300 · debug", developer = "derpx06",
        developerURL = "https://github.com/derpx06", bugURL = "https://example.org/bug", sourceCodeURL = "https://example.org/src",
        privacyURL = "https://example.org/privacy",
        upstreamAuthors = listOf(AboutPerson("Albert Vaca Cintora", R.string.maintainer_and_developer), AboutPerson("Aleix Pol", R.string.developer)),
    )

    private fun tab(route: String?, desk: DeskSettings? = deskSettings(), waiting: Int = 2, query: String? = null, configured: Boolean = true) = @Composable {
        SettingsTab(
            desk, noop, route, onOpen = {}, onBack = {}, waitingPermissions = waiting,
            about = {
                Column(Modifier.fillMaxSize().background(tokens.bg)) {
                    ScreenHeader({})
                    AboutScreen(aboutData, onOpenUrl = {}, onCopyDetails = {}, onLicensesClicked = {}, onReplayTour = {})
                }
            },
            onSwitchComputer = {}, updates = updates, initialQuery = query.orEmpty(), updatesConfigured = configured,
        )
    }

    @Test fun list() = shoot("s-list", tab(null))
    @Test fun listAllowed() = shoot("s-list-nowaiting", tab(null, waiting = 0))
    @Test fun listOffline() = shoot("s-list-offline", tab(null, deskSettings(ready = false)))
    @Test fun listNoComputer() = shoot("s-list-nocomputer", tab(null, desk = null))
    @Test fun searchClip() = shoot("s-search", tab(null, query = "clip"))
    @Test fun searchBucket() = shoot("s-search-files", tab(null, query = "folder"))
    @Test fun searchNothing() = shoot("s-search-none", tab(null, query = "zzzq"))
    @Test fun device() = shoot("s-device", tab("device"))
    @Test fun sharing() = shoot("s-sharing", tab("sharing"))
    @Test fun sharingFiles() = shoot("s-sharing-files", tab(SettingsPage.SHARING.at("files")))
    @Test fun sharingOffline() = shoot("s-sharing-offline", tab("sharing", deskSettings(ready = false, contactsReadable = false)))
    @Test fun control() = shoot("s-control", tab("control"))
    @Test fun controlNeedsAccessibility() = shoot("s-control-allow", tab("control", deskSettings(accessibility = false, glide = true)))
    @Test fun privacy() = shoot("s-privacy", tab("privacy"))
    @Test fun privacyOffline() = shoot("s-privacy-offline", tab("privacy", deskSettings(ready = false)))
    @Test fun updatesPage() = shoot("s-updates", tab("updates"))
    @Test fun updatesNoComputer() = shoot("s-updates-nocomputer", tab("updates", desk = null))
    @Test fun listUpdatesNotSetUp() = shoot("s-list-updates-unset", tab(null, desk = null, configured = false))
    @Test fun permissions() = shoot("s-permissions", tab(SettingsPage.PERMISSIONS))
    @Test fun network() = shoot("s-network", tab(SettingsPage.NETWORK))
    @Test fun about() = shoot("s-about", tab(SettingsPage.ABOUT))
    @Test fun advanced() = shoot("s-advanced", tab("advanced"))
    @Test fun appearance() = shoot("s-appearance", tab(SettingsPage.APPEARANCE))
    @Test fun appearanceNoComputer() = shoot("s-appearance-nocomputer", tab(SettingsPage.APPEARANCE, desk = null))
    @Test fun permissionsNoComputer() = shoot("s-permissions-nocomputer", tab(SettingsPage.PERMISSIONS, desk = null))
    @Test fun deviceNoComputer() = shoot("s-device-nocomputer", tab("device", desk = null))
}

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w412dp-h1700dp-xxhdpi")
class Phone412SetShots : SettingsRedesignShots() {
    override val form = "p412"
}

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w360dp-h1700dp-xhdpi")
class Phone360SetShots : SettingsRedesignShots() {
    override val form = "p360"
}

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w360dp-h2300dp-xhdpi")
class Phone360Font13SetShots : SettingsRedesignShots() {
    override val form = "p360-f13"
    @Before fun fontScale() = RuntimeEnvironment.setFontScale(1.3f)
}

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w360dp-h3400dp-xhdpi")
class Phone360Font20SetShots : SettingsRedesignShots() {
    override val form = "p360-f20"
    @Before fun fontScale() = RuntimeEnvironment.setFontScale(2.0f)
}

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w412dp-h2200dp-xxhdpi")
class Phone412Font13SetShots : SettingsRedesignShots() {
    override val form = "p412-f13"
    @Before fun fontScale() = RuntimeEnvironment.setFontScale(1.3f)
}

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w412dp-h3200dp-xxhdpi")
class Phone412Font20SetShots : SettingsRedesignShots() {
    override val form = "p412-f20"
    @Before fun fontScale() = RuntimeEnvironment.setFontScale(2.0f)
}

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w840dp-h1400dp-xhdpi")
class TabletSetShots : SettingsRedesignShots() {
    override val form = "tablet"
}

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w360dp-h1700dp-xhdpi")
class RtlSetShots : SettingsRedesignShots() {
    override val form = "rtl"
    override val rtl = true
}


@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w600dp-h960dp-mdpi")
class Sw600SetShots : SettingsRedesignShots() { override val form = "sw600" }

/** The owner's Xiaomi tablet in landscape (3200x2136), full screen. */
@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w1066dp-h712dp-mdpi")
class TabletLandSetShots : SettingsRedesignShots() { override val form = "tab-land" }

/** The same tablet in a small floating window. */
@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w640dp-h420dp-mdpi")
class TabletWindowSetShots : SettingsRedesignShots() { override val form = "tab-window" }

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w780dp-h360dp-xhdpi")
class PhoneLandFont20SetShots : SettingsRedesignShots() {
    override val form = "land-f20"
    @Before fun fontScale() = RuntimeEnvironment.setFontScale(2.0f)
}
