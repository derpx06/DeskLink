/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.ui.shots

import androidx.compose.ui.semantics.getOrNull
import androidx.compose.ui.test.onRoot
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import org.desklink.mobile.DeviceType
import org.desklink.mobile.plugins.folders.BucketEngine
import org.desklink.mobile.plugins.folders.BucketUi
import org.desklink.mobile.plugins.notes.NotesStore
import org.desklink.mobile.plugins.notes.NotesUi
import org.desklink.mobile.plugins.permissions.PeerKind
import org.desklink.mobile.ui.compose.model.device.DeviceConnection
import org.desklink.mobile.ui.compose.screen.devices.YourDevice
import org.desklink.mobile.ui.compose.screen.devices.YourDevicesScreen
import org.desklink.mobile.ui.compose.screen.home.ComputerRow
import org.desklink.mobile.ui.compose.screen.home.HomeActions
import org.desklink.mobile.ui.compose.screen.home.HomeOffers
import org.desklink.mobile.ui.compose.screen.home.HomeState
import org.desklink.mobile.ui.compose.screen.tabs.FilesTab
import org.desklink.mobile.ui.compose.screen.tabs.NotesTab
import org.desklink.mobile.ui.compose.screen.tabs.TerminalsActions
import org.desklink.mobile.ui.compose.screen.tabs.TerminalsContent
import org.desklink.mobile.ui.compose.screen.tabs.TerminalsPanel
import org.desklink.mobile.ui.compose.screen.transfers.TransferActions
import org.desklink.mobile.webrtc.terminal.TerminalClientState
import androidx.compose.ui.test.performScrollToIndex
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/** The surfaces fixed in the tablet audit: a phone peer's greyed Terminals, Home's wide balance, Files' Bucket invite, Notes' last row, Settings and Your devices. */
abstract class UiFixShots : ShotTest() {
    private val peer = "realme 14 5G"
    private val ctx get() = compose.activity
    private val noop = HomeActions({}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {})

    private fun phonePeerHome() = HomeState(
        "d1", peer, DeviceConnection.LOCAL, listOf(ComputerRow("d1", peer, DeviceConnection.LOCAL, kind = DeviceType.PHONE)),
        rttMs = 12, offers = HomeOffers(terminals = false),
    )

    @Test fun homePhonePeer() = shoot("fix-home-phone-peer") { HomePage(phonePeerHome(), noop) }

    @Test fun homeLongName() = shoot("fix-home-long-name") {
        HomePage(phonePeerHome().copy(name = "Manas Kulkarni's Xiaomi Pad 7 Pro", computers = listOf(ComputerRow("d1", "Manas Kulkarni's Xiaomi Pad 7 Pro", DeviceConnection.LOCAL, kind = DeviceType.TABLET))), noop)
    }

    @Test fun terminalsNotSupported() = shoot("fix-terms-unsupported") {
        TerminalsContent(peer, TerminalsPanel.NOT_SUPPORTED, TerminalClientState(), emptyMap(), emptyMap(), TerminalsActions())
    }

    @Test fun filesBucketOff() = shoot("fix-files-bucket-off") {
        BucketEngine.setViewsForTest(emptyMap())
        FilesTab(BucketUi(ctx, isConnected = { true }), "d1", peer, null, emptyList(), 0, TransferActions({}, {}, {}, {}, {}, {}, {}), savedIn = "the Downloads folder")
    }

    @Test fun notesLong() {
        NotesStore.with(ctx) { s -> s.notes.clear(); s.snippets.clear(); Unit to true }
        NotesStore.newNote(ctx, "Oldest note", "Body of the oldest note, the last row of the list.")
        for (i in 1..14) NotesStore.newNote(ctx, "Note $i", "Body of note number $i, long enough to take a second line in the list row.")
        shoot("fix-notes-long") {
            val editing = remember { mutableStateOf<String?>(null) }
            NotesTab(remember { NotesUi(ctx, editing) }, ctx, peer, clipboardOn = true, onClipboard = {}, onSendClipboard = {}, onMessage = {})
        }
    }

    /** The last row scrolls fully above the floating New note button. */
    @Test fun notesLastRowClearsTheButton() {
        NotesStore.with(ctx) { s -> s.notes.clear(); s.snippets.clear(); Unit to true }
        NotesStore.newNote(ctx, "Oldest note", "Body of the oldest note, the last row of the list.")
        for (i in 1..14) NotesStore.newNote(ctx, "Note $i", "Body of note number $i, long enough to take a second line in the list row.")
        compose.setContent {
            org.desklink.mobile.ui.compose.DeskLinkFixedTheme(ctx, false) {
                val editing = remember { mutableStateOf<String?>(null) }
                NotesTab(remember { NotesUi(ctx, editing) }, ctx, peer, clipboardOn = true, onClipboard = {}, onSendClipboard = {}, onMessage = {})
            }
        }
        compose.waitForIdle()
        // The notes may not be listed yet on a slow machine: with no rows every list "is at its end" and there would be nothing to measure.
        compose.waitUntil(10_000) { compose.onAllNodes(androidx.compose.ui.test.hasText("Body of", substring = true)).fetchSemanticsNodes().isNotEmpty() }
        // Scroll every list to its real last item (its own row count: a fixed index is not the end once
        // other rows sit above the notes or the text is larger). Row heights are only known once rows are
        // measured, so one jump can land short, more so on a slow machine: repeat until the list itself
        // says it is at its end (VerticalScrollAxisRange: value has reached maxValue). The chip row
        // scrolls too, and has one row.
        fun listsAtTheirEnd(): Boolean {
            val nodes = compose.onAllNodes(androidx.compose.ui.test.hasScrollAction()).fetchSemanticsNodes()
            return nodes.all { node ->
                val rows = node.config.getOrNull(androidx.compose.ui.semantics.SemanticsProperties.CollectionInfo)?.rowCount ?: 0
                val range = node.config.getOrNull(androidx.compose.ui.semantics.SemanticsProperties.VerticalScrollAxisRange)
                rows <= 1 || range == null || range.value() >= range.maxValue()
            }
        }
        var tries = 0
        do {
            val scrollables = compose.onAllNodes(androidx.compose.ui.test.hasScrollAction())
            for (n in 0 until scrollables.fetchSemanticsNodes().size) {
                val rows = scrollables.fetchSemanticsNodes()[n].config.getOrNull(androidx.compose.ui.semantics.SemanticsProperties.CollectionInfo)?.rowCount ?: 0
                if (rows > 1) runCatching { scrollables[n].performScrollToIndex(rows - 1) }
            }
            compose.mainClock.advanceTimeBy(300)
            compose.waitForIdle()
        } while (!listsAtTheirEnd() && ++tries < 40)
        // The lowest row ON SCREEN must end above the button. Rows composed ahead of the screen edge
        // (prefetch, which varies with timing) are not on screen, and notes made in the same millisecond
        // have no fixed order, so neither "the oldest note" nor "any composed row" is the right row.
        val screenBottom = compose.onRoot().fetchSemanticsNode().boundsInRoot.bottom
        val onScreen = compose.onAllNodes(androidx.compose.ui.test.hasText("Body of", substring = true)).fetchSemanticsNodes()
            .filter { it.boundsInRoot.top < screenBottom }
        val bottom = onScreen.maxOf { it.boundsInRoot.bottom }
        val fab = compose.onNode(androidx.compose.ui.test.hasContentDescription(ctx.getString(org.desklink.mobile.R.string.notes_new))).fetchSemanticsNode().boundsInRoot
        check(bottom <= fab.top) { "the last row ends at $bottom, under the button (top ${fab.top})" }
    }

    @Test fun yourDevices() = shoot("fix-your-devices") {
        YourDevicesScreen(
            listOf(
                YourDevice("a", "arch-desk", PeerKind.DESKTOP, DeviceConnection.LOCAL, 8, 9, 14, emptyList(), introducible = true),
                YourDevice("b", peer, PeerKind.PHONE, DeviceConnection.AWAY, 41, 6, 14, listOf("keepAwake", "unlock", "terminals"), introducible = true),
            ),
            onBack = {}, onOffer = {},
        )
    }
}

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w960dp-h700dp-land-mdpi")
class TabletUiFixShots : UiFixShots() { override val form = "fix-tab" }

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w360dp-h740dp-xhdpi")
class PhoneUiFixShots : UiFixShots() { override val form = "fix-phone" }

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w360dp-h900dp-xhdpi")
class PhoneFont13UiFixShots : UiFixShots() {
    override val form = "fix-phone-f13"
    @Before fun fontScale() = RuntimeEnvironment.setFontScale(1.3f)
}
