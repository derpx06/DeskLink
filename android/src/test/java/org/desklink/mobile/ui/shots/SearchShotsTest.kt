/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.ui.shots

import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.ui.test.hasContentDescription
import androidx.compose.ui.test.hasSetTextAction
import androidx.compose.ui.test.performTextInput
import org.desklink.mobile.plugins.notes.NotesStore
import org.desklink.mobile.plugins.notes.NotesUi
import org.desklink.mobile.ui.compose.model.device.DeviceConnection
import org.desklink.mobile.ui.compose.screen.home.AllActionsScreen
import org.desklink.mobile.ui.compose.screen.home.HomeActions
import org.desklink.mobile.ui.compose.screen.home.PaletteScreen
import org.desklink.mobile.ui.compose.screen.tabs.NotesTab
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/**
 * The search surfaces, all one field: Home's search ("All actions" opened from the magnifier), the "All actions" list, the
 * Notes search with its chips, and Settings; each empty, typing, with results and with none: `--tests "*SearchShots*"`. Images: `<form>-srch-*`.
 */
abstract class SearchShots : ShotTest() {
    private val ctx get() = compose.activity
    private val noop = HomeActions({}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {})

    private fun seed() {
        NotesStore.with(ctx) { s -> s.notes.clear(); s.snippets.clear(); Unit to true }
        NotesStore.newNote(ctx, "Release 0.3 checklist", "- [x] Tag the build\n- [ ] Ship to the beta #work")
        NotesStore.newNote(ctx, "Quiz prep", "Chapters 4 to 7, then the practice paper #study #exam")
        NotesStore.newNote(ctx, "Groceries", "Milk, eggs, rice, coffee #home")
        NotesStore.newNote(ctx, "Demo order", "Phone screen first, then Glide, then files #work")
    }

    private fun palette(query: String, focus: Boolean = false) = @androidx.compose.runtime.Composable {
        PaletteScreen(everythingState, noop, onClose = {}, onSendLink = {}, initialQuery = query, all = true, focusSearch = focus)
    }

    @Test fun searchOpen() { seed(); shoot("srch-open") { AllActionsScreen(everythingState, noop, onBack = {}, searchFirst = true) } }
    @Test fun searchTyping() { seed(); shoot("srch-typing", palette("se", focus = true)) }
    @Test fun searchResults() { seed(); shoot("srch-results", palette("clip")) }
    @Test fun searchNone() { seed(); shoot("srch-none", palette("zzzqq")) }
    @Test fun allActions() = shoot("srch-all") { AllActionsScreen(everythingState, noop, onBack = {}) }
    @Test fun allActionsOffline() = shoot("srch-all-offline") { AllActionsScreen(everythingState.copy(connection = DeviceConnection.OFFLINE), noop, onBack = {}) }

    private fun notesTab() = @androidx.compose.runtime.Composable {
        NotesTab(remember { NotesUi(ctx, mutableStateOf(null)) }, ctx, "desk", clipboardOn = true, onClipboard = {}, onSendClipboard = {}, onMessage = {})
    }
    private fun type(text: String): () -> Unit = { compose.onNode(hasSetTextAction() and hasContentDescription("Search notes", substring = true)).performTextInput(text) }

    private fun settings(query: String = "") = @androidx.compose.runtime.Composable {
        val desk = org.desklink.mobile.ui.compose.screen.settings.DeskSettings(
            id = "d1", name = "arch-desk", clipboardOn = true, notificationsOn = true, key = "3C:91:0B:7E",
            remote = org.desklink.mobile.plugins.desksettings.DeskSettingsState(keepAwake = true, clipboard = true, notifications = true, relayConfigured = true, relay = false, commandAlerts = true, unlockNearby = false, sessionPasswordSet = true),
            callsOn = true, deskSoundOn = true, deskSoundVolume = 70, glideOn = false, accessibilityOn = false, contactsOn = true,
            contactsReadable = true, ready = true, peerVersion = "0.3.0",
        )
        val actions = org.desklink.mobile.ui.compose.screen.settings.SettingsActions(onPhoneClipboard = {}, onPhoneNotifications = {}, onDeskSetting = { _, _ -> }, onPhoneMedia = {}, onUnpair = {}, onEncryptionInfo = {}, onRecreate = {}, onMessage = {})
        org.desklink.mobile.ui.compose.screen.settings.SettingsTab(
            desk, actions, null, onOpen = {}, onBack = {}, waitingPermissions = 0, about = {},
            onSwitchComputer = {}, updates = {}, initialQuery = query,
        )
    }
    private fun typeSettings(text: String): () -> Unit = { compose.onNode(hasSetTextAction() and hasContentDescription("Search settings")).performTextInput(text) }

    @Test fun settingsEmpty() = shoot("srch-settings", settings())
    @Test fun settingsTyping() = shootAfter("srch-settings-typing", typeSettings("cl"), settings())
    @Test fun settingsResults() = shoot("srch-settings-results", settings("clip"))
    @Test fun settingsNone() = shoot("srch-settings-none", settings("zzzqq"))

    @Test fun notesEmpty() { seed(); shoot("srch-notes", notesTab()) }
    @Test fun notesTyping() { seed(); shootAfter("srch-notes-typing", type("demo"), notesTab()) }
    @Test fun notesNone() { seed(); shootAfter("srch-notes-none", type("zzzqq"), notesTab()) }
}

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w412dp-h915dp-xxhdpi")
class Phone412SearchShots : SearchShots() { override val form = "p412" }

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w412dp-h915dp-xxhdpi")
class Phone412Font15SearchShots : SearchShots() {
    override val form = "p412-f15"
    @Before fun fontScale() = RuntimeEnvironment.setFontScale(1.5f)
}

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w360dp-h800dp-xhdpi")
class Phone360Font20SearchShots : SearchShots() {
    override val form = "p360-f20"
    @Before fun fontScale() = RuntimeEnvironment.setFontScale(2.0f)
}

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w420dp-h640dp-xxhdpi")
class Floating420SearchShots : SearchShots() { override val form = "f420" }

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w1100dp-h800dp-xhdpi")
class TabletSearchShots : SearchShots() { override val form = "tab" }
