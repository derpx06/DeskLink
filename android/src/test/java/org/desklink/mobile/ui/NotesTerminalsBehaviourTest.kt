/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.ui

import android.content.ClipboardManager
import android.content.Context
import androidx.activity.ComponentActivity
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performTouchInput
import androidx.compose.ui.test.longClick
import androidx.compose.ui.test.performScrollToNode
import androidx.compose.ui.test.assertCountEquals
import androidx.compose.ui.test.getUnclippedBoundsInRoot
import androidx.test.ext.junit.runners.AndroidJUnit4
import org.desklink.mobile.plugins.notes.Note
import org.desklink.mobile.plugins.notes.NoteDrafts
import org.desklink.mobile.plugins.notes.NotesActivity
import org.desklink.mobile.plugins.notes.NotesStore
import org.desklink.mobile.plugins.notes.NotesUi
import org.desklink.mobile.plugins.notes.Shelf
import org.desklink.mobile.ui.compose.DeskLinkFixedTheme
import org.desklink.mobile.ui.compose.screen.tabs.NotesTab
import org.desklink.mobile.ui.compose.screen.tabs.TerminalsActions
import org.desklink.mobile.ui.compose.screen.tabs.TerminalsContent
import org.desklink.mobile.ui.compose.screen.tabs.TerminalsPanel
import org.desklink.mobile.ui.compose.components.SessionPreview
import org.desklink.mobile.webrtc.terminal.TerminalClientState
import org.desklink.mobile.webrtc.terminal.TerminalLinkState
import org.desklink.mobile.webrtc.terminal.TerminalSessionState
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.annotation.Config

/** What the Notes and Terminals tabs do when a finger lands on them: whole rows, the moved New buttons, the pills' words. */
@RunWith(AndroidJUnit4::class)
@Config(sdk = [34])
class NotesTerminalsBehaviourTest {
    @get:Rule val compose = createAndroidComposeRule<ComponentActivity>()
    private val ctx get() = compose.activity

    private fun clear() = NotesStore.with(ctx) { s -> s.notes.clear(); s.snippets.clear(); Unit to true }

    private fun notes(editing: androidx.compose.runtime.MutableState<String?> = mutableStateOf(null), segment: Int? = null) {
        compose.setContent {
            DeskLinkFixedTheme(ctx, false) {
                NotesTab(remember { NotesUi(ctx, editing) }, ctx, "desk", clipboardOn = true, onClipboard = {}, onSendClipboard = {}, onMessage = {}, segmentRequest = segment)
            }
        }
        settle()
    }

    /** The list loads its snapshot and its rows off the main thread (two steps): let both land before a test looks.
     *  Long, because a CI runner can need seconds for each step (1.5 s lost the race there). */
    private fun settle(ms: Long = 5_000) {
        val end = System.currentTimeMillis() + ms
        while (System.currentTimeMillis() < end) { compose.waitForIdle(); Thread.sleep(25) }
    }

    @Test fun aTapAnywhereOnANoteRowOpensIt() {
        clear()
        val id = NotesStore.newNote(ctx, "Quiz prep", "Chapters 4 to 7, then the practice paper.")!!
        val editing = mutableStateOf<String?>(null)
        notes(editing)
        // The preview line, not the title: the whole row is the target.
        compose.onNodeWithText("Chapters 4 to 7, then the practice paper.").performClick()
        assertEquals(id, editing.value)
    }

    @Config(sdk = [34], qualifiers = "w412dp-h900dp")
    @Test fun pinnedNotesComeFirstAndAreAnnounced() {
        clear()
        val old = NotesStore.newNote(ctx, "Older but pinned", "x")!!
        Thread.sleep(5)
        NotesStore.newNote(ctx, "Newer", "y")
        NotesStore.editNote(ctx, old) { it.copy(pinned = true) }
        notes()
        val pinned = compose.onNodeWithText("Older but pinned").getUnclippedBoundsInRoot().top
        val newer = compose.onNodeWithText("Newer").getUnclippedBoundsInRoot().top
        assertTrue("pinned row at $pinned must be above the newer one at $newer", pinned < newer)
        compose.onNodeWithContentDescription("pinned", useUnmergedTree = true).assertExists()
    }

    @Test fun theNewButtonStartsANewNote() {
        clear()
        val editing = mutableStateOf<String?>(null)
        notes(editing)
        compose.onNodeWithContentDescription("New note").performClick()
        assertEquals(true, editing.value?.startsWith(NotesActivity.NEW))
    }

    @Test fun tappingASnippetRowCopiesIt() {
        clear()
        NotesStore.pin(ctx, "git push origin main")
        notes(segment = 1)
        compose.onNodeWithText("git push origin main").performClick()
        val clip = (ctx.getSystemService(Context.CLIPBOARD_SERVICE) as ClipboardManager).primaryClip
        assertEquals("git push origin main", clip?.getItemAt(0)?.text?.toString())
    }

    @Test fun deletingASnippetKeepsItsNameForTalkBack() {
        clear()
        NotesStore.pin(ctx, "cargo test")
        notes(segment = 1)
        compose.onNodeWithContentDescription("Delete snippet cargo test").performClick()
        assertTrue(NotesStore.snippets(ctx).isEmpty())
    }

    @Test fun atTheCapTheListSaysThereAreTooManyNotes() {
        clear()
        NotesStore.with(ctx) { s ->
            repeat(Shelf.MAX_NOTES) { i -> s.notes["n$i"] = org.desklink.mobile.plugins.notes.Note("n$i", "Note $i", "b", created = 1000L + i, modified = 1000L + i) }
            Unit to true
        }
        notes()
        // The list loads its snapshot off the main thread: 2,000 notes take a moment.
        compose.waitUntil(15_000) { compose.onAllNodesWithText("Too many notes (2,000 at most)").fetchSemanticsNodes().isNotEmpty() }
        compose.onNodeWithText("Too many notes (2,000 at most)").assertExists()
        clear()
    }

    @Test fun anEditorSaysWhereItsNoteIsSavedFromTheLiveLink() {
        clear()
        val id = NotesStore.newNote(ctx, "Saved one", "body")!!
        var ready = false
        val notWritten = kotlinx.coroutines.flow.MutableStateFlow(false)
        compose.setContent {
            DeskLinkFixedTheme(ctx, false) {
                NotesTab(remember { NotesUi(ctx, mutableStateOf(id), syncReady = { ready }, notWritten = notWritten) }, ctx, "desk", clipboardOn = true, onClipboard = {}, onSendClipboard = {}, onMessage = {})
            }
        }
        compose.onNodeWithText("Saved on this device").assertExists()
        // The link comes up with the editor still open: the status follows (no stale answer cached).
        ready = true
        compose.waitUntil(5_000) { compose.onAllNodesWithText("Saved on both").fetchSemanticsNodes().isNotEmpty() }
        // And back when it drops.
        ready = false
        compose.waitUntil(5_000) { compose.onAllNodesWithText("Saved on this device").fetchSemanticsNodes().isNotEmpty() }
        // A save that did not reach the disk is never called saved.
        notWritten.value = true
        compose.waitUntil(5_000) { compose.onAllNodesWithText("Not saved", substring = true).fetchSemanticsNodes().isNotEmpty() }
        compose.onNodeWithText("Saved on this device").assertDoesNotExist()
    }

    /** A full notebook takes no new note: what was typed stays as a draft instead of going with the editor. */
    @Test fun aNewNoteThatCannotBeMadeIsKept() {
        val key = NoteDrafts.key(null)
        NotesStore.with(ctx) { s ->
            s.notes.clear()
            repeat(Shelf.MAX_NOTES) { s.notes["n$it"] = Note("n$it", "n$it", created = 1, modified = 1) }
            Unit to true
        }
        NoteDrafts.put(key, NoteDrafts.Draft("Typed", "words", false))
        try {
            notes(mutableStateOf(NotesActivity.fresh()))
            compose.waitUntil(5_000) { org.robolectric.shadows.ShadowToast.shownToastCount() > 0 || compose.onAllNodesWithText("Typed").fetchSemanticsNodes().isNotEmpty() }
            compose.mainClock.advanceTimeBy(6_000)
            settle()
            assertEquals("Typed", NoteDrafts.get(key)?.title)
            assertEquals("words", NoteDrafts.get(key)?.body)
        } finally {
            NoteDrafts.clear(key)
            clear()
        }
    }

    @Test fun theSyncDefaultIsFalseWithNoPairedComputer() {
        assertTrue(!org.desklink.mobile.plugins.notes.computerSyncReady())
    }

    // ---- Terminals ----
    private fun session(id: String, title: String = "", cwd: String? = null, attached: Boolean = false, elsewhere: Boolean = false, exit: Long? = null) =
        TerminalSessionState(id, title, 24, 80, exit, attached, attached, false, attachedElsewhere = elsewhere, cwd = cwd, shell = "zsh")

    private val connected = TerminalClientState(link = TerminalLinkState.CONNECTED, listLoaded = true, folders = listOf("~"))

    private fun terms(state: TerminalClientState, previews: Map<String, SessionPreview> = emptyMap(), actions: TerminalsActions = TerminalsActions(), panel: TerminalsPanel = TerminalsPanel.LIST, labels: Map<String, String> = emptyMap()) {
        compose.setContent { DeskLinkFixedTheme(ctx, false) { TerminalsContent("manas-82xf", panel, state, previews, labels, actions) } }
    }

    @Test fun aTerminalRowSaysWhereItRunsAndWhatItWaitsFor() {
        val sessions = listOf(session("a", cwd = "~/code", attached = true), session("b", cwd = "~"), session("c", title = "claude", attached = true))
        val previews = mapOf("c" to SessionPreview("c", "Claude Code", "CC", true, listOf("Do you want to proceed?"), "80×24", waiting = true))
        terms(connected.copy(sessions = sessions), previews)
        compose.onAllNodesWithText("Open on this device").assertCountEquals(1)
        compose.onNodeWithText("Only on the computer").assertExists()
        // The list is lazy and the test window small: scroll to the last row first.
        compose.onNode(androidx.compose.ui.test.hasScrollAction()).performScrollToNode(androidx.compose.ui.test.hasText("Waiting for input"))
        compose.onNodeWithText("Waiting for input").assertExists()
    }

    @Test fun newTerminalIsTheFirstRowAndStartsAShell() {
        var started: Pair<String?, String?>? = null
        val sessions = listOf(session("a", cwd = "~/code"))
        terms(connected.copy(sessions = sessions), actions = TerminalsActions(onNew = { l, c -> started = l to c }))
        val newTop = compose.onNodeWithContentDescription("New terminal").getUnclippedBoundsInRoot().top
        val rowTop = compose.onNodeWithText("~/code", substring = true).getUnclippedBoundsInRoot().top
        assertTrue("New terminal ($newTop) above the first session ($rowTop)", newTop < rowTop)
        compose.onNodeWithContentDescription("New terminal").performClick()
        assertEquals("a shell, in the computer's default folder", null to null, started)
    }

    @Test fun theFolderButtonOpensTheSheetInsteadOfStartingAShell() {
        var started: Pair<String?, String?>? = null
        terms(connected.copy(folders = listOf("~", "~/code")), actions = TerminalsActions(onNew = { l, c -> started = l to c }))
        // The round "+" starts a shell on a tap and opens the sheet on a long press.
        compose.onNodeWithContentDescription("New terminal").performTouchInput { longClick() }
        assertEquals("nothing starts before Start terminal", null, started)
        compose.onNodeWithText("~/code").performClick()
        compose.onNodeWithText("Start terminal").performClick()
        assertEquals("a shell in the folder that was picked", null to "~/code", started)
    }

    @Test fun newTerminalWithTheComputerAwayOnlyExplainsAndNeverStarts() {
        var started = false
        var told = false
        terms(connected.copy(link = TerminalLinkState.DISCONNECTED), actions = TerminalsActions(onNew = { _, _ -> started = true }, onUnavailable = { told = true }))
        compose.onNodeWithContentDescription("New terminal").performClick()
        assertTrue(told)
        assertTrue(!started)
    }

    @Test fun tappingARowAnywhereOpensItAndTheMenuOffersRenameAndEnd() {
        var opened: String? = null
        val previews = mapOf("a" to SessionPreview("a", "Shell", ">_", true, listOf("test result: ok"), "80×24"))
        terms(connected.copy(sessions = listOf(session("a", cwd = "~/code"))), previews, TerminalsActions(onOpen = { opened = it }), labels = mapOf("a" to "Shell"))
        compose.onNodeWithText("test result: ok", substring = true).performClick()
        assertEquals("a", opened)
        compose.onNodeWithContentDescription("Options for Shell").performClick()
        compose.onNodeWithText("Rename session").assertIsDisplayed()
        compose.onNodeWithText("End session").assertIsDisplayed()
    }
}
