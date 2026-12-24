/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.plugins.notes

import androidx.compose.ui.test.hasText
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

/** Notes 2K on the real editor screen: hardware-keyboard shortcuts, the grouped slash menu, find and the link prompt. */
@RunWith(AndroidJUnit4::class)
@Config(sdk = [34])
class NoteRichEditorTest {
    @get:Rule val compose = createAndroidComposeRule<ComponentActivity>()
    private val ctx get() = compose.activity

    @Before fun clear() { NotesStore.with(compose.activity) { s -> s.notes.clear(); s.snippets.clear(); Unit to true } }

    private fun open(id: String?) {
        compose.setContent {
            DeskLinkFixedTheme(ctx, false) { remember { NotesUi(ctx, mutableStateOf(id)) }.Editor(id ?: NotesActivity.NEW, onDone = {}) }
        }
    }

    private fun field(block: Int): SemanticsNodeInteraction = compose.onAllNodes(hasSetTextAction())[block + 1]
    private fun focused(block: Int): SemanticsNodeInteraction = field(block).also { it.performClick() }
    private fun note(body: String) = NotesStore.newNote(ctx, "T", body)!!
    private fun waitBody(id: String, expect: String) {
        compose.waitUntil(5_000) { NotesStore.note(ctx, id)?.body == expect }
        assertEquals(expect, NotesStore.note(ctx, id)!!.body)
    }

    @Test fun ctrlAltTwoMakesAHeadingAndCtrlShiftEightABullet() {
        val id = note("hi")
        open(id)
        focused(0).performKeyInput { keyDown(Key.CtrlLeft); keyDown(Key.AltLeft); pressKey(Key.Two); keyUp(Key.AltLeft); keyUp(Key.CtrlLeft) }
        waitBody(id, "## hi")
        field(0).performKeyInput { keyDown(Key.CtrlLeft); keyDown(Key.ShiftLeft); pressKey(Key.Eight); keyUp(Key.ShiftLeft); keyUp(Key.CtrlLeft) }
        waitBody(id, "- hi")
    }

    @Test fun tabAndShiftTabIndentAndOutdentAListItem() {
        val id = note("- a\n- b")
        open(id)
        focused(1).performKeyInput { pressKey(Key.Tab) }
        waitBody(id, "- a\n  - b")
        field(1).performKeyInput { keyDown(Key.ShiftLeft); pressKey(Key.Tab); keyUp(Key.ShiftLeft) }
        waitBody(id, "- a\n- b")
    }

    @Test fun theSlashMenuIsInSectionsAndInsertsADangerCallout() {
        val id = note("")
        open(id)
        focused(0).performTextReplacement("/")
        compose.onNodeWithText("Basic blocks").assertExists()
        field(0).performTextReplacement("/danger")
        compose.onNodeWithText("Advanced").assertExists()
        compose.onNodeWithText("Basic blocks").assertDoesNotExist()
        compose.onNodeWithText("Danger callout").performClick()
        waitBody(id, "> [!danger]")
    }

    @Test fun ctrlFOpensFindAndCtrlKTheLinkPrompt() {
        val id = note("alpha beta alpha")
        open(id)
        focused(0).performKeyInput { keyDown(Key.CtrlLeft); pressKey(Key.F); keyUp(Key.CtrlLeft) }
        compose.waitUntil(3_000) { compose.onAllNodesWithContentDescription("Find in note").fetchSemanticsNodes().isNotEmpty() }
        compose.onAllNodes(hasSetTextAction())[0].performTextReplacement("alpha")
        compose.waitUntil(3_000) { compose.onAllNodesWithText("1 of 2").fetchSemanticsNodes().isNotEmpty() }
    }

    @Test fun ctrlKAsksForAnAddressAndMakesALinkOfTheSelection() {
        val id = note("see docs")
        open(id)
        focused(0).performTextInputSelection(TextRange(5, 9))
        field(0).performKeyInput { keyDown(Key.CtrlLeft); pressKey(Key.K); keyUp(Key.CtrlLeft) }
        compose.waitUntil(3_000) { compose.onAllNodesWithText("Add link").fetchSemanticsNodes().isNotEmpty() }
        compose.onNode(hasSetTextAction() and hasText("")).performTextReplacement("https://a.io")
        compose.onNodeWithText("Apply").performClick()
        waitBody(id, "see [docs](https://a.io)")
    }

    @Test fun turningThePhoneKeepsTheLinkPromptAndWhatWasTyped() {
        val id = note("see docs")
        val restore = androidx.compose.ui.test.junit4.StateRestorationTester(compose)
        restore.setContent {
            DeskLinkFixedTheme(ctx, false) { remember { NotesUi(ctx, mutableStateOf<String?>(id)) }.Editor(id, onDone = {}) }
        }
        focused(0).performTextInputSelection(TextRange(5, 9))
        field(0).performKeyInput { keyDown(Key.CtrlLeft); pressKey(Key.K); keyUp(Key.CtrlLeft) }
        compose.waitUntil(3_000) { compose.onAllNodesWithText("Add link").fetchSemanticsNodes().isNotEmpty() }
        compose.onNode(hasSetTextAction() and hasText("")).performTextReplacement("https://a.io")
        restore.emulateSavedInstanceStateRestore()
        compose.onNodeWithText("https://a.io").assertExists()
        compose.onNodeWithText("Apply").performClick()
        waitBody(id, "see [docs](https://a.io)")
    }

    /** The computer put a line above while the prompt was open: it comes back on its own line, or not at all. */
    @Test fun theLinkPromptFollowsItsLineNotItsPlace() {
        val c = org.desklink.mobile.plugins.notes.editor.EditorController(org.desklink.mobile.plugins.notes.editor.EditorState.fromBody("new line\n\nsee docs"))
        c.reopenLink(0, 4, 8, null, "see docs")
        assertEquals("see docs", c.state.blocks.single { it.key == c.linkPrompt?.key }.value.text)
        c.linkPrompt = null
        c.reopenLink(0, 4, 8, null, "gone")
        assertEquals(null, c.linkPrompt)
    }

    @Test fun aNewNotePinnedBeforeItsFirstWordStaysPinned() {
        open(null)
        compose.onNodeWithContentDescription("Pin note").performClick()
        focused(0).performTextReplacement("milk")
        compose.waitUntil(5_000) { NotesStore.notes(ctx).any { it.body == "milk" } }
        assertTrue(NotesStore.notes(ctx).single { it.body == "milk" }.pinned)
    }

    @Test fun leavingTheAppWritesTheNewNoteOnceBeforeTheScreenIsRemade() {
        open(null)
        focused(0).performTextReplacement("one")
        compose.activityRule.scenario.moveToState(androidx.lifecycle.Lifecycle.State.STARTED)
        assertEquals(listOf("one"), NotesStore.notes(ctx).map { it.body })
    }

    @Test fun whatWasTypedWhileTheComputerTrashedTheNoteIsSavedOnRestore() {
        val id = note("old")
        open(id)
        focused(0).performTextReplacement("new words")
        NotesStore.moveToTrash(ctx, id)
        compose.waitUntil(5_000) { NoteDrafts.get(id)?.body == "new words" }
        compose.onNodeWithText("Restore").performClick()
        waitBody(id, "new words")
    }
}
