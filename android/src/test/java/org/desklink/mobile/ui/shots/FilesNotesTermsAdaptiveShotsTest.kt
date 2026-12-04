/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.ui.shots

import android.net.Uri
import androidx.compose.runtime.Composable
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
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
import org.desklink.mobile.ui.compose.model.device.DeviceUiModel
import org.desklink.mobile.ui.compose.screen.share.ShareScreen
import org.desklink.mobile.ui.compose.screen.tabs.FilesTab
import org.desklink.mobile.ui.compose.screen.tabs.NotesTab
import org.desklink.mobile.ui.compose.screen.tabs.TerminalsActions
import org.desklink.mobile.ui.compose.screen.tabs.TerminalsContent
import org.desklink.mobile.ui.compose.screen.tabs.TerminalsPanel
import org.desklink.mobile.ui.compose.screen.transfers.LiveState
import org.desklink.mobile.ui.compose.screen.transfers.LiveTransfer
import org.desklink.mobile.ui.compose.screen.transfers.TransferActions
import org.desklink.mobile.ui.compose.components.SessionPreview
import org.desklink.mobile.webrtc.terminal.TerminalClientState
import org.desklink.mobile.webrtc.terminal.TerminalLinkState
import org.desklink.mobile.webrtc.terminal.TerminalSessionState
import org.junit.After
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/** Files, Notes (list and list + editor), Terminals, the empty Share sheet at sw320 / sw600 / sw840 / landscape: two panes from sw600. */
abstract class FilesNotesTermsAdaptiveShots : ShotTest() {
    private val desk = "manas-82xf"
    private val ctx get() = compose.activity
    private val noop = TransferActions({}, {}, {}, {}, {}, {}, {})

    private fun real(name: String): Uri = Uri.fromFile(java.io.File(ctx.cacheDir, name).also { it.writeBytes(ByteArray(8)) })
    private fun rec(i: Int, name: String, sent: Boolean, ago: Long, size: Long) =
        TransferRecord("r$i", "d1", desk, name, size, sent, System.currentTimeMillis() - ago * 60_000, real(name).toString(), null)

    @After fun clear() = BucketEngine.setViewsForTest(emptyMap())

    private fun files(live: LiveTransfer? = null) = @Composable {
        val items = listOf(BucketItem("report-final.docx", 48_000, System.currentTimeMillis() - 1_800_000, Side.DESK, BucketItem.State.SYNCED, real("report-final.docx")))
        BucketEngine.setViewsForTest(mapOf("d1" to BucketView("d1", "content://tree", Phase.UP_TO_DATE, items, emptyList(), System.currentTimeMillis() - 60_000, 48_000, false, false, null, null)))
        FilesTab(
            BucketUi(ctx, isConnected = { true }), "d1", desk, live,
            listOf(rec(1, "Invoice-November.pdf", false, 4, 212_000), rec(2, "IMG_20261118_1832.jpg", false, 95, 4_100_000), rec(3, "build-0.3.0.zip", true, 60 * 26, 23_000_000)),
            0, noop, savedIn = "the Downloads folder",
        )
    }

    @Test fun filesTab() = shoot("ad-files", files())
    @Test fun filesFailed() = shoot("ad-files-failed", files(LiveTransfer("holiday.mov", true, null, "Didn't finish", LiveState.FAILED)))
    @Test fun filesPaused() = shoot("ad-files-paused", files(LiveTransfer("holiday.mov", true, 0.4f, "Paused. Continues when $desk is back.", LiveState.PAUSED)))

    private fun seed() {
        NotesStore.with(ctx) { s -> s.notes.clear(); s.snippets.clear(); Unit to true }
        NotesStore.newNote(ctx, "Release 0.3 checklist", "- [x] Tag the build\n- [ ] Ship to the beta")
        NotesStore.newNote(ctx, "Quiz prep", "Chapters 4 to 7, then the practice paper. Ask about the viva date and the marking scheme for the second half.")
        NotesStore.newNote(ctx, "Groceries", "Milk, eggs, rice, tomatoes, coffee")?.let { id -> NotesStore.editNote(ctx, id) { it.copy(pinned = true) } }
    }

    private fun notes(open: Boolean) = @Composable {
        val editing = remember { mutableStateOf<String?>(if (open) NotesStore.notes(ctx).first().id else null) }
        NotesTab(remember { NotesUi(ctx, editing) }, ctx, desk, clipboardOn = true, onClipboard = {}, onSendClipboard = {}, onMessage = {})
    }

    @Test fun notesList() { seed(); shoot("ad-notes", notes(false)) }
    @Test fun notesEditor() { seed(); shoot("ad-notes-editor", notes(true)) }
    @Test fun notesEmpty() { NotesStore.with(ctx) { s -> s.notes.clear(); Unit to true }; shoot("ad-notes-empty", notes(false)) }

    private fun terms() = @Composable {
        fun s(id: String, cwd: String, attached: Boolean) = TerminalSessionState(id, "", 24, 80, null, attached, attached, false, attachedElsewhere = false, cwd = cwd, shell = "zsh")
        val state = TerminalClientState(link = TerminalLinkState.CONNECTED, listLoaded = true, sessions = listOf(s("s1", "~/phone_connect", true), s("s2", "~/code/desklink", false)))
        val previews = mapOf("s1" to SessionPreview("s1", "Shell", ">_", true, listOf("Finished test profile in 41.2s", "test result: ok. 1981 passed"), "80x24"))
        TerminalsContent(desk, TerminalsPanel.LIST, state, previews, emptyMap(), TerminalsActions(), detailLines = { listOf("$ cargo test", "running 1981 tests", "test result: ok. 1981 passed; 0 failed") })
    }

    @Test fun terminals() = shoot("ad-terms", terms())

    @Test fun shareEmpty() = shoot("ad-share-empty") { ShareScreen(emptyList(), intentHasUrl = false, isRefreshing = false, onDeviceClick = {}, onRefresh = {}) }
    @Test fun shareSending() = shoot("ad-share-sending") {
        ShareScreen(listOf(DeviceUiModel("d1", R.drawable.ic_device_laptop_32dp, desk, 0, isReachable = true, isPaired = true)), intentHasUrl = false, isRefreshing = false, onDeviceClick = {}, onRefresh = {}, isSending = true)
    }
}

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w320dp-h640dp-xhdpi")
class Sw320FilesNotesTermsShots : FilesNotesTermsAdaptiveShots() { override val form = "sw320" }

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w600dp-h960dp-mdpi")
class Sw600FilesNotesTermsShots : FilesNotesTermsAdaptiveShots() { override val form = "sw600" }

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w1280dp-h800dp-mdpi")
class Sw1280FilesNotesTermsShots : FilesNotesTermsAdaptiveShots() { override val form = "sw1280" }

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w800dp-h360dp-land-xhdpi")
class LandFilesNotesTermsShots : FilesNotesTermsAdaptiveShots() { override val form = "land" }

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w360dp-h740dp-xhdpi-v34", fontScale = 2.0f)
class Font2FilesNotesTermsShots : FilesNotesTermsAdaptiveShots() { override val form = "font2" }
