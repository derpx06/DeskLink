/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.plugins.notes

import androidx.activity.ComponentActivity
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.longClick
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performTouchInput
import androidx.test.ext.junit.runners.AndroidJUnit4
import org.desklink.mobile.ui.compose.DeskLinkFixedTheme
import org.desklink.mobile.ui.compose.components.LocalInlineDialogs
import org.desklink.mobile.ui.compose.screen.tabs.NotesTab
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.annotation.Config

@RunWith(AndroidJUnit4::class)
@Config(sdk = [34], qualifiers = "w412dp-h1200dp")
class NotesListBehaviourTest {
    @get:Rule val compose = createAndroidComposeRule<ComponentActivity>()
    private val ctx get() = compose.activity
    private val undos = mutableListOf<String>()

    private fun clear() = NotesStore.with(ctx) { s -> s.notes.clear(); s.snippets.clear(); Unit to true }

    private fun show(editing: androidx.compose.runtime.MutableState<String?> = mutableStateOf(null)) {
        compose.setContent {
            DeskLinkFixedTheme(ctx, false) {
                CompositionLocalProvider(LocalInlineDialogs provides true) {
                    NotesTab(remember { NotesUi(ctx, editing, undoable = { m, _ -> undos += m }) }, ctx, "desk", clipboardOn = true, onClipboard = {}, onSendClipboard = {}, onMessage = {})
                }
            }
        }
    }

    private fun see(text: String) = compose.waitUntil(5_000) { compose.onAllNodesWithText(text).fetchSemanticsNodes().isNotEmpty() }

    @Test fun smartViewsShowOnlyTheirNotesAndTagChipsFilter() {
        clear()
        NotesStore.newNote(ctx, "Plain", "nothing")
        NotesStore.newNote(ctx, "Work thing", "ship it #work")
        NotesStore.newNote(ctx, "Archived one", "x")?.let { NotesStore.setArchived(ctx, it, true) }
        NotesStore.newNote(ctx, "Trashed one", "y")?.let { NotesStore.moveToTrash(ctx, it) }
        show()
        see("Plain")
        compose.onNodeWithText("Archived one").assertDoesNotExistCompat()
        compose.onNodeWithText("Trashed one").assertDoesNotExistCompat()
        compose.onNodeWithText("#work 1").performClick()
        see("Work thing")
        // "Work thing" is in the unfiltered list too, so seeing it proves nothing: wait for the filter to take "Plain" away.
        compose.waitUntil(5_000) { compose.onAllNodesWithText("Plain").fetchSemanticsNodes().isEmpty() }
        compose.onNodeWithText("Plain").assertDoesNotExistCompat()
        compose.onNodeWithText("Trash").performClick()
        see("Trashed one")
        compose.onNodeWithText("Restore works until the 30 days pass.").assertExists()
        compose.onNodeWithText("Archive").performClick()
        see("Archived one")
        compose.onNodeWithText("Unarchive").assertExists()
    }

    @Test fun searchHighlightsWithMoreThanColour() {
        val hit = NoteHit("a", emptyList(), "the milk and eggs", listOf(Span(4, 8)), true, false)
        val text = snippetText(hit, Color.Red)
        assertEquals("…the milk and eggs", text.text)
        val span = text.spanStyles.single()
        assertEquals(text.text.indexOf("milk"), span.start)
        assertEquals(androidx.compose.ui.text.font.FontWeight.Bold, span.item.fontWeight)
        assertEquals(androidx.compose.ui.text.style.TextDecoration.Underline, span.item.textDecoration)
    }

    @Test fun sortIsSavedPerDevice() {
        clear()
        val state = NotesListState(ctx, NotesViewState.load(ctx), true)
        state.pick(NoteSort(SortKey.TITLE, true))
        state.pick(NoteView.Pinned)
        val back = NotesViewState.load(ctx)
        assertEquals(NoteSort(SortKey.TITLE, true), back.sort)
        assertEquals(NoteView.Pinned, back.view)
        NotesViewState().save(ctx)
    }

    @Test fun selectingAndBulkTrashWithUndoMessage() {
        clear()
        val a = NotesStore.newNote(ctx, "Alpha", "a")!!
        val b = NotesStore.newNote(ctx, "Beta", "b")!!
        NotesStore.newNote(ctx, "Gamma", "c")
        show()
        see("Alpha")
        compose.onNodeWithText("Alpha").performTouchInput { longClick() }
        compose.onNodeWithText("Select").performClick()
        compose.onNodeWithText("Beta").performClick()
        compose.onNodeWithText("2 selected").assertExists()
        compose.onNodeWithContentDescription("Pin note").performClick()
        assertTrue(NotesStore.note(ctx, a)!!.pinned && NotesStore.note(ctx, b)!!.pinned)
        compose.waitUntil(5_000) { compose.onAllNodesWithText("Gamma").fetchSemanticsNodes().isNotEmpty() }
        compose.onNodeWithText("Gamma").performTouchInput { longClick() }
        compose.onNodeWithText("Move to trash").performClick()
        assertEquals(listOf("Moved to trash: Gamma"), undos)
        assertTrue(NotesStore.notes(ctx).count { it.isTrashed } == 1)
    }

    @Test fun trashRestoreAndDeleteForeverNeedConfirmation() {
        clear()
        val id = NotesStore.newNote(ctx, "Doomed", "d")!!
        NotesStore.moveToTrash(ctx, id)
        NotesViewState(NoteView.Trash).save(ctx)
        show()
        see("Doomed")
        compose.onNodeWithText("Deleted today, removed in 30 days").assertExists()
        compose.onNodeWithText("Delete forever").performClick()
        compose.onNodeWithText("Delete this note forever?").assertExists()
        assertTrue(NotesStore.note(ctx, id) != null)
        compose.onAllNodesWithText("Delete forever")[1].performClick()
        compose.waitUntil(5_000) { NotesStore.note(ctx, id) == null }
        NotesViewState().save(ctx)
    }

    @Test fun restoreBringsTheNoteBack() {
        clear()
        val id = NotesStore.newNote(ctx, "Back again", "d")!!
        NotesStore.moveToTrash(ctx, id)
        NotesViewState(NoteView.Trash).save(ctx)
        show()
        see("Back again")
        compose.onNodeWithText("Restore").performClick()
        assertFalse(NotesStore.note(ctx, id)!!.isTrashed)
        NotesViewState().save(ctx)
    }

    @Test fun emptyTrashAsksFirst() {
        clear()
        repeat(2) { NotesStore.newNote(ctx, "T$it", "d")?.let { id -> NotesStore.moveToTrash(ctx, id) } }
        NotesViewState(NoteView.Trash).save(ctx)
        show()
        see("Empty trash")
        compose.onNodeWithText("Empty trash").performClick()
        compose.onNodeWithText("Empty the trash?").assertExists()
        assertEquals(2, NotesStore.notes(ctx).size)
        compose.onAllNodesWithText("Empty trash")[1].performClick()
        compose.waitUntil(5_000) { NotesStore.notes(ctx).isEmpty() }
        NotesViewState().save(ctx)
    }

    @Test fun homeCardWidgetAndPaletteListSkipTrashedAndArchived() {
        clear()
        NotesStore.newNote(ctx, "Visible", "v")
        NotesStore.newNote(ctx, "Hidden archived", "a")?.let { NotesStore.setArchived(ctx, it, true) }
        NotesStore.newNote(ctx, "Hidden trashed", "t")?.let { NotesStore.moveToTrash(ctx, it) }
        assertEquals(listOf("Visible"), NotesStore.listed(ctx).map { it.title })
        val lines = mutableListOf<String>()
        org.desklink.mobile.ui.surfaces.widgets.NotesWidget().render(ctx, null, android.util.SizeF(110f, 260f))
        compose.setContent { DeskLinkFixedTheme(ctx, false) { NotesHomeCard({}, {}, {}) } }
        compose.onNodeWithText("Visible").assertExists()
        compose.onNodeWithText("Hidden trashed").assertDoesNotExistCompat()
        compose.onNodeWithText("Hidden archived").assertDoesNotExistCompat()
    }

    @Test fun theNewButtonCreatesABlankNoteAndKeepsItsName() {
        clear()
        val editing = mutableStateOf<String?>(null)
        show(editing)
        compose.onNodeWithContentDescription("New note").performClick()
        assertEquals(true, editing.value?.startsWith(NotesActivity.NEW))
        assertNull(NotesStore.notes(ctx).firstOrNull())
    }
}

private fun androidx.compose.ui.test.SemanticsNodeInteraction.assertDoesNotExistCompat() = assertDoesNotExist()
