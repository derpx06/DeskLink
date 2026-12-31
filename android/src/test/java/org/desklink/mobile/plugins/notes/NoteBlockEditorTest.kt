/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.plugins.notes

import androidx.activity.ComponentActivity
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.test.SemanticsNodeInteraction
import androidx.compose.ui.test.assertIsSelected
import androidx.compose.ui.test.hasSetTextAction
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onAllNodesWithContentDescription
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performKeyInput
import androidx.compose.ui.test.performTextInputSelection
import androidx.compose.ui.test.performTextReplacement
import androidx.compose.ui.test.pressKey
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.text.TextRange
import androidx.compose.ui.input.key.Key
import androidx.test.ext.junit.runners.AndroidJUnit4
import org.desklink.mobile.ui.compose.DeskLinkFixedTheme
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.annotation.Config

/** The block editor screen against the real store: typing, Enter, Backspace, shortcuts, slash menu, toolbar, undo, the race rule. */
@RunWith(AndroidJUnit4::class)
@Config(sdk = [34])
class NoteBlockEditorTest {
    @get:Rule val compose = createAndroidComposeRule<ComponentActivity>()
    private val ctx get() = compose.activity

    @Before fun clear() { NotesStore.with(compose.activity) { s -> s.notes.clear(); s.snippets.clear(); Unit to true } }

    private fun open(id: String?, onDone: () -> Unit = {}) {
        compose.setContent {
            DeskLinkFixedTheme(ctx, false) { remember { NotesUi(ctx, mutableStateOf(id)) }.Editor(id ?: NotesActivity.NEW, onDone = onDone) }
        }
    }

    /** The settable fields: the title is 0, then one per block. */
    private fun field(block: Int): SemanticsNodeInteraction = compose.onAllNodes(hasSetTextAction())[block + 1]

    private fun focused(block: Int): SemanticsNodeInteraction = field(block).also { it.performClick() }

    private fun saved(id: String) = NotesStore.note(ctx, id)!!.body

    private fun waitBody(id: String, expect: String) {
        compose.waitUntil(5_000) { NotesStore.note(ctx, id)?.body == expect }
        assertEquals(expect, saved(id))
    }

    private fun note(body: String, title: String = "T") = NotesStore.newNote(ctx, title, body)!!

    @Test fun typingIsSavedAfterAPause() {
        val id = note("hello")
        open(id)
        field(0).performTextReplacement("hello there")
        waitBody(id, "hello there")
    }

    @Test fun enterSplitsTheBlock() {
        val id = note("hello world")
        open(id)
        focused(0).performTextReplacement("hello world\n") // a soft keyboard's Enter: one line break typed at the caret
        waitBody(id, "hello world\n")
        assertEquals(3, compose.onAllNodes(hasSetTextAction()).fetchSemanticsNodes().size) // title + two blocks
    }

    @Test fun backspaceAtTheStartMergesWithTheBlockAbove() {
        val id = note("a\nb")
        open(id)
        focused(1).performTextInputSelection(TextRange(1))
        field(1).performKeyInput { pressKey(Key.Backspace) }
        waitBody(id, "ab")
    }

    @Test fun aMarkdownShortcutTurnsTheBlockIntoAHeading() {
        val id = note("")
        open(id)
        focused(0).performTextReplacement("##")
        field(0).performTextReplacement("## ")
        waitBody(id, "## ")
    }

    @Test fun theSlashMenuOpensFiltersAndInserts() {
        val id = note("")
        open(id)
        focused(0).performTextReplacement("/")
        compose.onNodeWithText("Heading 1").assertExists()
        field(0).performTextReplacement("/quo")
        compose.onNodeWithText("Heading 1").assertDoesNotExist()
        compose.onNodeWithText("Quote").performClick()
        waitBody(id, "> ")
    }

    @Test fun attachmentsInTheSlashMenuAreOfferedNotComingSoon() {
        val id = note("")
        open(id)
        focused(0).performTextReplacement("/ima")
        compose.onNodeWithText("Image").assertExists()
        compose.onNodeWithText("Coming soon").assertDoesNotExist()
        compose.onNodeWithText("A photo from this device").assertExists()
    }

    @Test fun theToolbarWrapsASelectionInBoldAndShowsActiveHeadings() {
        val id = note("hi")
        open(id)
        focused(0).performTextInputSelection(TextRange(1, 3)) // field offsets: the invisible sentinel is 0
        compose.onAllNodesWithContentDescription("Bold")[0].performClick() // the toolbar and the floating selection bar both offer it
        waitBody(id, "**hi**")
        compose.onNodeWithContentDescription("Heading 2").performClick()
        waitBody(id, "## **hi**")
        compose.onNodeWithContentDescription("Heading 2").assertIsSelected()
    }

    @Test fun undoAndRedoStepThroughTheEdits() {
        val id = note("hello")
        open(id)
        field(0).performTextReplacement("hello!")
        waitBody(id, "hello!")
        compose.onAllNodesWithContentDescription("Undo")[0].performClick()
        waitBody(id, "hello")
        compose.onAllNodesWithContentDescription("Redo")[0].performClick()
        waitBody(id, "hello!")
    }

    @Test fun tappingACheckboxTogglesTheTask() {
        val id = note("- [ ] milk")
        open(id)
        compose.onNodeWithContentDescription("Mark as done").performClick()
        waitBody(id, "- [x] milk")
    }

    @Test fun moveUpAndDownAreOnEveryBlockAsAccessibilityActions() {
        val id = note("a\nb")
        open(id)
        fun act(block: Int, label: String) {
            val action = field(block).fetchSemanticsNode().config[SemanticsActions.CustomActions].first { it.label == label }
            compose.runOnUiThread { action.action() }
        }
        act(1, "Move up")
        waitBody(id, "b\na")
        act(0, "Move down")
        waitBody(id, "a\nb")
    }

    @Test fun anEditorOpenedOnADeletedNoteClosesWhenTheDeskDeletesIt() {
        val id = note("x")
        var done = false
        open(id) { done = true }
        NotesStore.deleteNote(ctx, id, null)
        compose.waitUntil(5_000) { done }
    }

    @Test fun aNewerStoredVersionReplacesTheScreenWhileNothingIsUnsaved() {
        val id = note("old text")
        open(id)
        NotesStore.editNote(ctx, id) { it.copy(body = "from the desk") }
        compose.waitUntil(5_000) { compose.onAllNodesWithText("from the desk").fetchSemanticsNodes().isNotEmpty() }
    }

    @Test fun anEditTypedOverANewerDeskVersionIsKeptAsASibling() {
        val id = note("mine")
        open(id)
        compose.mainClock.autoAdvance = false
        field(0).performTextReplacement("mine, edited")
        NotesStore.editNote(ctx, id) { it.copy(body = "desk edit") }
        compose.mainClock.advanceTimeBy(1_500)
        compose.mainClock.autoAdvance = true
        compose.waitUntil(5_000) { NotesStore.notes(ctx).size == 2 }
        assertTrue(NotesStore.notes(ctx).any { it.body == "desk edit" })
        assertTrue(NotesStore.notes(ctx).any { it.body == "mine, edited" })
    }

    @Test fun aTrashedNoteIsReadOnlyWithARestoreBar() {
        val id = note("keep me")
        NotesStore.moveToTrash(ctx, id)
        open(id)
        compose.onNodeWithText("This note is in the trash").assertExists()
        assertTrue(compose.onAllNodesWithContentDescription("Bold").fetchSemanticsNodes().isEmpty())
        compose.onNodeWithText("Restore").performClick()
        compose.waitUntil(5_000) { !NotesStore.note(ctx, id)!!.isTrashed }
        compose.onNodeWithText("This note is in the trash").assertDoesNotExist()
    }

    @Test fun movingToTrashFromTheMenuClosesTheEditor() {
        val id = note("bye")
        var done = false
        open(id) { done = true }
        compose.onNodeWithContentDescription("More options").performClick()
        compose.onNodeWithText("Move to trash").performClick()
        compose.waitUntil(5_000) { done }
        assertTrue(NotesStore.note(ctx, id)!!.isTrashed)
    }

    @Test fun theSourceViewShowsTheMarkdownInOneField() {
        val id = note("# Big\n\ntext")
        open(id)
        compose.onNodeWithContentDescription("More options").performClick()
        compose.onNodeWithText("Source view").performClick()
        compose.onNodeWithContentDescription("Markdown source").assertExists()
    }

    @Test fun growingPastTheSizeCapIsRefusedWithTheBanner() {
        val full = NotesStore.clampBody("word ".repeat(10_000))
        val id = note(full)
        open(id)
        compose.onNodeWithText("Too long to sync: a note holds 20 KB at most. Shorten it to save.").assertDoesNotExist()
        field(0).performTextReplacement(full + "x")
        compose.onNodeWithText("Too long to sync: a note holds 20 KB at most. Shorten it to save.").assertExists()
        assertEquals(full, saved(id))
    }

    @Test fun anOverCapDraftComesBackAndIsNeverSaved() {
        val id = note("short")
        val base = NotesStore.note(ctx, id)!!.modified
        NoteDrafts.put(id, NoteDrafts.Draft("T", "word ".repeat(5_000), false, base))
        open(id)
        compose.onNodeWithText("Too long to sync: a note holds 20 KB at most. Shorten it to save.").assertExists()
        assertEquals("short", saved(id))
        NoteDrafts.clear(id)
    }

    @Test fun pinningSavesThePin() {
        val id = note("x")
        open(id)
        compose.onNodeWithContentDescription("Pin note").performClick()
        compose.waitUntil(5_000) { NotesStore.note(ctx, id)!!.pinned }
        assertFalse(NotesStore.note(ctx, id)!!.isTrashed)
    }

    // ---- soft keyboard and paste (Phase 1 follow-up) ----------------------------------------------------------------

    private val tooLong = "Too long to sync: a note holds 20 KB at most. Shorten it to save."

    private fun caret(block: Int) = field(block).fetchSemanticsNode().config[androidx.compose.ui.semantics.SemanticsProperties.TextSelectionRange]

    @Test fun aSoftBackspaceAtTheStartMergesWithTheBlockAboveAsOneUndoStep() {
        val id = note("a\nb")
        open(id)
        // The soft keyboard deletes the sentinel in front of "b": the field comes back as plain "b".
        field(1).performTextReplacement("b")
        waitBody(id, "ab")
        assertEquals(2, compose.onAllNodes(hasSetTextAction()).fetchSemanticsNodes().size) // title + one block
        assertEquals(TextRange(2), caret(0)) // after "a" (the sentinel is offset 0)
        compose.onAllNodesWithContentDescription("Undo")[0].performClick()
        waitBody(id, "a\nb")
    }

    @Test fun aSoftBackspaceAtTheStartOfAHeadingTurnsItIntoAParagraphFirst() {
        val id = note("# h")
        open(id)
        field(0).performTextReplacement("h")
        waitBody(id, "h")
    }

    @Test fun aSoftBackspaceInTheFirstBlockChangesNothingAndTheFieldKeepsItsSentinel() {
        val id = note("a")
        open(id)
        field(0).performTextReplacement("a")
        compose.waitForIdle()
        assertEquals("a", saved(id))
        val text = field(0).fetchSemanticsNode().config[androidx.compose.ui.semantics.SemanticsProperties.EditableText].text
        assertEquals("a", text) // what a screen reader gets: no sentinel
        assertEquals(2, compose.onAllNodes(hasSetTextAction()).fetchSemanticsNodes().size)
    }

    @Test fun aMultiLinePasteSplitsIntoBlocksKeepsTheCaretAtTheEndAndIsOneUndoStep() {
        val id = note("x")
        open(id)
        focused(0).performTextReplacement("a\nb\n- c")
        waitBody(id, "a\nb\n- c")
        assertEquals(4, compose.onAllNodes(hasSetTextAction()).fetchSemanticsNodes().size) // title + three blocks
        assertEquals(TextRange(2), caret(2)) // after "c"
        compose.onAllNodesWithContentDescription("Undo")[0].performClick()
        waitBody(id, "x")
    }

    @Test fun aMultiLinePastePastTheSizeCapIsRefusedWithTheBanner() {
        val full = NotesStore.clampBody("word ".repeat(10_000))
        val id = note(full)
        open(id)
        field(0).performTextReplacement(full + "\n- more")
        compose.onNodeWithText(tooLong).assertExists()
        assertEquals(full, saved(id))
    }

    @Test fun anEmptyParagraphBetweenBlocksIsCompactAndEveryTargetStaysFortyEightDp() {
        val id = note("a\n\nb")
        open(id)
        compose.waitForIdle()
        assertEquals(emptyList<String>(), org.desklink.mobile.ui.shots.A11y.violations(compose))
        val d = ctx.resources.displayMetrics.density
        val gap = field(2).fetchSemanticsNode().boundsInRoot.top - field(1).fetchSemanticsNode().boundsInRoot.top
        assertTrue("rows $gap px apart, tops ${(0..2).map { field(it).fetchSemanticsNode().boundsInRoot.top }}, sizes ${(0..2).map { field(it).fetchSemanticsNode().size }} d=$d", gap < 50 * d)
    }

    @Test fun backInFromTheSourceViewKeepsTheUndoHistory() {
        val id = note("hello")
        open(id)
        field(0).performTextReplacement("hello!")
        waitBody(id, "hello!")
        compose.onNodeWithContentDescription("More options").performClick()
        compose.onNodeWithText("Source view").performClick()
        compose.onNodeWithContentDescription("More options").performClick()
        compose.onNodeWithText("Formatted view").performClick()
        compose.onAllNodesWithContentDescription("Undo")[0].performClick()
        waitBody(id, "hello")
    }
}
