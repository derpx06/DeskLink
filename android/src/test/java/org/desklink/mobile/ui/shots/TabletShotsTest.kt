/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.ui.shots

import android.net.Uri
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import org.desklink.mobile.R
import org.desklink.mobile.plugins.folders.BucketEngine
import org.desklink.mobile.plugins.folders.BucketItem
import org.desklink.mobile.plugins.folders.BucketUi
import org.desklink.mobile.plugins.folders.BucketView
import org.desklink.mobile.plugins.folders.Phase
import org.desklink.mobile.plugins.folders.Side
import org.desklink.mobile.plugins.notes.NotesStore
import org.desklink.mobile.plugins.notes.NotesUi
import org.desklink.mobile.plugins.share.TransferRecord
import org.desklink.mobile.ui.about.AboutData
import org.desklink.mobile.ui.compose.components.LocalInlineDialogs
import org.desklink.mobile.ui.compose.components.UnpairDialog
import org.desklink.mobile.ui.compose.components.SessionPreview
import org.desklink.mobile.ui.compose.model.device.DeviceConnection
import org.desklink.mobile.ui.compose.screen.home.ComputerRow
import org.desklink.mobile.ui.compose.screen.home.ComputersContent
import org.desklink.mobile.ui.compose.screen.home.HomeActions
import org.desklink.mobile.ui.compose.screen.home.HomeMedia
import org.desklink.mobile.ui.compose.screen.home.HomeScreen
import org.desklink.mobile.ui.compose.screen.home.HomeState
import org.desklink.mobile.ui.compose.screen.home.LiveSessions
import org.desklink.mobile.ui.compose.screen.onboarding.OnboardingScreen
import org.desklink.mobile.ui.compose.screen.pairing.PairCodeScreen
import org.desklink.mobile.ui.compose.screen.pairing.PairCodeState
import org.desklink.mobile.ui.compose.screen.pairing.PairStage
import org.desklink.mobile.ui.compose.screen.pairing.WelcomeScreen
import org.desklink.mobile.ui.compose.screen.settings.DeskSettings
import org.desklink.mobile.plugins.desksettings.DeskSettingsState
import org.desklink.mobile.ui.compose.screen.settings.SettingsActions
import org.desklink.mobile.ui.compose.screen.settings.SettingsTab
import org.desklink.mobile.ui.compose.screen.tabs.FilesTab
import org.desklink.mobile.ui.compose.screen.tabs.NotesTab
import org.desklink.mobile.ui.compose.screen.tabs.TerminalsActions
import org.desklink.mobile.ui.compose.screen.tabs.TerminalsContent
import org.desklink.mobile.ui.compose.screen.tabs.TerminalsPanel
import org.desklink.mobile.ui.compose.screen.transfers.TransferActions
import org.desklink.mobile.ui.compose.shell.AppTab
import org.desklink.mobile.ui.compose.shell.TabBadges
import org.desklink.mobile.ui.compose.shell.TabNav
import org.desklink.mobile.ui.compose.shell.TabsShell
import org.desklink.mobile.ui.compose.tokens
import org.desklink.mobile.webrtc.terminal.TerminalClientState
import org.desklink.mobile.webrtc.terminal.TerminalLinkState
import org.desklink.mobile.webrtc.terminal.TerminalSessionState
import org.junit.After
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/**
 * The tablet pass: every tab inside the real shell (rail or bar), Home, onboarding and a dialog, at 1280x800 and 800x1280 dp and in
 * narrow floating windows. Images land in `~/.cache/android-ui/shots/` as `<form>-tb-<screen>-<theme>.png`.
 */
abstract class TabletShots : ShotTest() {
    private val desk = "manas-82xf"
    private val ctx get() = compose.activity
    private val noopHome = HomeActions({}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {})
    private val noopTransfers = TransferActions({}, {}, {}, {}, {}, {}, {})
    private val computers = listOf(ComputerRow("d1", desk, DeviceConnection.LOCAL), ComputerRow("d2", "work-laptop", DeviceConnection.OFFLINE))

    @After fun clear() = BucketEngine.setViewsForTest(emptyMap())

    /** One tab as MainActivity hosts it: the shell around it, the other tabs empty. */
    @Composable
    private fun InShell(selected: AppTab, behind: Set<AppTab> = emptySet(), content: @Composable () -> Unit) {
        TabsShell(TabNav(selected), TabBadges(DeviceConnection.LOCAL, settingsAttention = true), onQuickAction = {}, contentBehindBar = behind) { tab ->
            if (tab == selected) content() else Box(Modifier.fillMaxSize())
        }
    }

    private fun busy() = HomeState("d1", desk, DeviceConnection.LOCAL, computers).copy(
        rttMs = 33, historyCount = 5, clipboardOn = true, canUnlock = true, live = LiveSessions(terminals = 2), terminalCount = 2, terminalNewest = "popquest",
        terminalLines = listOf("10:42 build installed", "$ npm run refill-test", "PASS out-of-lives sheet", "$"), deskNotifications = 3,
        media = HomeMedia(
            player = "Chrome", players = listOf("Chrome"), title = "Chatbot Reply (A2UI)", artist = "Better Stack", playing = true, pending = false,
            canPlayPause = true, canNext = true, canPrevious = true, canSeek = true, lengthMs = 489_000, positionMs = 17_000, positionAt = 0, reportedPlaying = false,
            volume = 60, art = null, desk = desk, subtitleFallback = "On $desk",
        ),
        recent = listOf(
            TransferRecord("r1", "d1", desk, "SciPyNumPy (2).pdf", 4_400_000, false, System.currentTimeMillis() - 240_000, "file:///x/a.pdf", null),
            TransferRecord("r2", "d1", desk, "build-0.3.0.zip", 23_000_000, true, System.currentTimeMillis() - 3_600_000, "file:///x/b.zip", null),
        ),
    )

    @Test fun home() = shoot("tb-home") { InShell(AppTab.HOME, setOf(AppTab.HOME)) { HomeScreen(busy(), noopHome, null) } }
    @Test fun homeEmpty() = shoot("tb-home-empty") { InShell(AppTab.HOME, setOf(AppTab.HOME)) { HomeScreen(HomeState("d1", desk, DeviceConnection.LOCAL, computers).copy(rttMs = 9), noopHome, null) } }

    private fun real(name: String): Uri = Uri.fromFile(java.io.File(ctx.cacheDir, name).also { it.writeBytes(ByteArray(8)) })
    private fun rec(i: Int, name: String, sent: Boolean, ago: Long, size: Long) =
        TransferRecord("r$i", "d1", desk, name, size, sent, System.currentTimeMillis() - ago * 60_000, real(name).toString(), null)

    @Test fun files() = shoot("tb-files") {
        InShell(AppTab.FILES) {
            val items = listOf(BucketItem("report-final.docx", 48_000, System.currentTimeMillis() - 1_800_000, Side.DESK, BucketItem.State.SYNCED, real("report-final.docx")))
            BucketEngine.setViewsForTest(mapOf("d1" to BucketView("d1", "content://tree", Phase.UP_TO_DATE, items, emptyList(), System.currentTimeMillis() - 60_000, 48_000, false, false, null, null)))
            FilesTab(
                BucketUi(ctx, isConnected = { true }), "d1", desk, null,
                listOf(rec(1, "Invoice-November.pdf", false, 4, 212_000), rec(2, "IMG_20261118_1832.jpg", false, 95, 4_100_000), rec(3, "build-0.3.0.zip", true, 60 * 26, 23_000_000)),
                0, noopTransfers, savedIn = "the Downloads folder",
            )
        }
    }

    private fun seed() {
        NotesStore.with(ctx) { s -> s.notes.clear(); s.snippets.clear(); Unit to true }
        NotesStore.newNote(ctx, "Release 0.3 checklist", "- [x] Tag the build\n- [ ] Ship to the beta")
        NotesStore.newNote(ctx, "Quiz prep", "Chapters 4 to 7, then the practice paper. Ask about the viva date.")
        NotesStore.newNote(ctx, "Groceries", "Milk, eggs, rice, tomatoes, coffee")?.let { id -> NotesStore.editNote(ctx, id) { it.copy(pinned = true) } }
    }

    private fun notes(open: Boolean) = @Composable {
        InShell(AppTab.NOTES) {
            val editing = remember { mutableStateOf<String?>(if (open) NotesStore.notes(ctx).first().id else null) }
            NotesTab(remember { NotesUi(ctx, editing) }, ctx, desk, clipboardOn = true, onClipboard = {}, onSendClipboard = {}, onMessage = {})
        }
    }

    @Test fun notesList() { seed(); shoot("tb-notes", notes(false)) }
    @Test fun notesEditor() { seed(); shoot("tb-notes-editor", notes(true)) }

    @Test fun terminals() = shoot("tb-terms") {
        InShell(AppTab.TERMINALS) {
            fun s(id: String, cwd: String, attached: Boolean) = TerminalSessionState(id, "", 24, 80, null, attached, attached, false, attachedElsewhere = false, cwd = cwd, shell = "zsh")
            val state = TerminalClientState(link = TerminalLinkState.CONNECTED, listLoaded = true, sessions = listOf(s("s1", "~/phone_connect", true), s("s2", "~/code/desklink", false)))
            val previews = mapOf("s1" to SessionPreview("s1", "Shell", ">_", true, listOf("Finished test profile in 41.2s", "test result: ok. 1981 passed"), "80x24"))
            TerminalsContent(desk, TerminalsPanel.LIST, state, previews, emptyMap(), TerminalsActions(), detailLines = { listOf("$ cargo test", "running 1981 tests", "test result: ok. 1981 passed; 0 failed") })
        }
    }

    @Test fun termsEmpty() = shoot("tb-terms-empty") {
        InShell(AppTab.TERMINALS) {
            TerminalsContent(desk, TerminalsPanel.LIST, TerminalClientState(link = TerminalLinkState.CONNECTED, listLoaded = true, sessions = emptyList()), emptyMap(), emptyMap(), TerminalsActions())
        }
    }

    @Test fun filesEmpty() = shoot("tb-files-empty") {
        InShell(AppTab.FILES) {
            BucketEngine.setViewsForTest(emptyMap())
            FilesTab(BucketUi(ctx, isConnected = { true }), "d1", desk, null, emptyList(), 0, noopTransfers, savedIn = "the Downloads folder")
        }
    }

    @Test fun homeSetup() = shoot("tb-home-setup") {
        InShell(AppTab.HOME, setOf(AppTab.HOME)) {
            HomeScreen(busy().copy(notificationsOff = true, serviceKeepsStopping = true), noopHome, null)
        }
    }

    private fun deskSettings() = DeskSettings(
        id = "d1", name = desk, clipboardOn = true, notificationsOn = true, key = "3C:91:0B:7E",
        remote = DeskSettingsState(keepAwake = true, clipboard = true, notifications = true, relayConfigured = true, relay = false, commandAlerts = true, unlockNearby = false, sessionPasswordSet = true),
        callsOn = true, deskSoundOn = true, glideOn = true, accessibilityOn = false, contactsOn = true,
        contactsReadable = true, ready = true, peerVersion = "0.3.0",
    )
    private val noopSettings = SettingsActions(onPhoneClipboard = {}, onPhoneNotifications = {}, onDeskSetting = { _, _ -> }, onPhoneMedia = {}, onUnpair = {}, onEncryptionInfo = {}, onRecreate = {}, onMessage = {})

    private fun settings(route: String?) = @Composable {
        InShell(AppTab.SETTINGS) {
            SettingsTab(
                deskSettings(), noopSettings, route, onOpen = {}, onBack = {}, waitingPermissions = 2,
                about = { Box(Modifier.fillMaxSize()) }, onSwitchComputer = {}, updates = {}, updatesConfigured = true,
            )
        }
    }

    @Test fun settingsList() = shoot("tb-settings", settings(null))
    @Test fun settingsPage() = shoot("tb-settings-sharing", settings("sharing"))

    @Test fun firstRun() = shoot("tb-first-run") { OnboardingScreen(paired = false, onPair = {}, onSkip = {}) }
    @Test fun firstRunCan() = shoot("tb-first-run-2") { OnboardingScreen(paired = false, onPair = {}, onSkip = {}, startPage = 1) }
    @Test fun firstRunStart() = shoot("tb-first-run-3") { OnboardingScreen(paired = false, onPair = {}, onSkip = {}, startPage = 2) }
    @Test fun welcome() = shoot("tb-welcome") { WelcomeScreen(onPair = {}, onSettings = {}) }
    @Test fun codes() = shoot("tb-codes") { PairCodeScreen(PairCodeState("arch-desk", "482913", PairStage.ASKED), {}, {}, {}) }

    @Test fun dialog() = shoot("tb-dialog") {
        Box(Modifier.fillMaxSize().background(tokens.bg)) { CompositionLocalProvider(LocalInlineDialogs provides true) { UnpairDialog("arch-desk", {}, {}) } }
    }
    @Test fun computersSheet() = shoot("tb-computers") {
        Box(Modifier.fillMaxSize().background(tokens.bg)) { ComputersContent(HomeState("d1", desk, DeviceConnection.LOCAL, computers), {}, noopHome) }
    }
}

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w1280dp-h800dp-mdpi")
class TabletLandShots : TabletShots() { override val form = "t1280" }

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w800dp-h1280dp-mdpi")
class TabletPortShots : TabletShots() { override val form = "t800" }

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w480dp-h720dp-mdpi")
class TabletFloatingShots : TabletShots() { override val form = "t480" }
