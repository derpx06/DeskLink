/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.ui.shots

import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.runtime.Composable
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import androidx.preference.PreferenceManager
import org.desklink.mobile.plugins.notes.NoteView
import org.desklink.mobile.plugins.notes.NotesListState
import org.desklink.mobile.plugins.notes.NotesStore
import org.desklink.mobile.plugins.notes.NotesUi
import org.desklink.mobile.plugins.notes.NotesViewState
import org.desklink.mobile.ui.compose.screen.tabs.NotesTab
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode
import org.junit.Before

/** The Notes list: default, search, a tag, selection, trash, archive, empty; a tablet with its rail and without. Review only (48 dp and mid-word checks run on every shot). */
abstract class NotesListShots : ShotTest() {
    private val ctx get() = compose.activity

    private fun seed() {
        NotesStore.with(ctx) { s -> s.notes.clear(); s.snippets.clear(); Unit to true }
        NotesStore.newNote(ctx, "Release 0.3 checklist", "- [x] Tag the build\n- [x] Update the changelog\n- [ ] Ship to the beta\n- [ ] Tell the team #work")
        NotesStore.newNote(ctx, "Quiz prep", "Chapters 4 to 7, then the practice paper. Ask about the viva date. #study #exam #2026 #maths")
        NotesStore.newNote(ctx, "Groceries", "Milk, eggs, rice, tomatoes, coffee #home")
        NotesStore.newNote(ctx, "Wi-Fi at the flat", "Network name and the long password")
        NotesStore.newNote(ctx, "", "A note with no title starts with this line and goes on and on about nothing in particular.")
        NotesStore.newNote(ctx, "Demo order", "Phone screen first, then Glide, then files #work")?.let { id -> NotesStore.editNote(ctx, id) { it.copy(pinned = true) } }
        NotesStore.newNote(ctx, "Old trip", "Tickets and the hotel #home")?.let { NotesStore.setArchived(ctx, it, true) }
        NotesStore.newNote(ctx, "Draft email", "Hi, about the invoice")?.let { NotesStore.moveToTrash(ctx, it) }
        NotesStore.newNote(ctx, "Expired idea", "Gone soon")?.let { id ->
            NotesStore.with(ctx) { s -> s.applyMeta(id, "trashed", System.currentTimeMillis() - 26L * 24 * 3600 * 1000, System.currentTimeMillis()).let { Unit to it } }
        }
    }

    private fun view(v: NoteView) { NotesViewState(v).save(ctx) }

    private fun tab() = @Composable {
        NotesTab(remember { NotesUi(ctx, mutableStateOf(null)) }, ctx, "desk", clipboardOn = true, onClipboard = {}, onSendClipboard = {}, onMessage = {})
    }

    /** The list alone under a fixed search text and state (the tab owns its own). */
    private fun list(query: String = "", prepare: (NotesListState) -> Unit = {}) = @Composable {
        val notes = remember { NotesUi(ctx, mutableStateOf(null)) }
        val state = remember { NotesListState(ctx, NotesViewState.load(ctx), true).also(prepare) }
        Column(Modifier.fillMaxSize().padding(horizontal = 16.dp)) { notes.NotesList(query, floatingNew = false, state = state) }
    }

    @Test fun default() { seed(); shoot("list", tab()) }
    @Test fun search() { seed(); shoot("search", list("the")) }
    @Test fun tag() { seed(); view(NoteView.Tag("work")); shoot("tag", tab()) }
    @Test fun tasks() { seed(); view(NoteView.Tasks); shoot("tasks", tab()) }
    @Test fun selection() { seed(); shoot("selection", list { s -> NotesStore.notes(ctx).take(2).forEach { s.select(it.id) } }) }
    @Test fun trash() { seed(); view(NoteView.Trash); shoot("trash", tab()) }
    @Test fun archive() { seed(); view(NoteView.Archive); shoot("archive", tab()) }
    @Test fun empty() { NotesStore.with(ctx) { s -> s.notes.clear(); Unit to true }; shoot("empty", tab()) }
    @Test fun emptyTrash() { NotesStore.with(ctx) { s -> s.notes.clear(); Unit to true }; view(NoteView.Trash); shoot("empty-trash", tab()) }
    @Test fun noResults() { seed(); shoot("no-results", list("zzzzqq")) }
    @Test fun railCollapsed() {
        seed()
        PreferenceManager.getDefaultSharedPreferences(ctx).edit().putBoolean("notes_rail_open", false).apply()
        shoot("rail-collapsed", tab())
    }
}

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w412dp-h900dp-xxhdpi")
class Notes1dPhone412Shots : NotesListShots() { override val form = "n1d-p412" }

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w1100dp-h800dp-xhdpi")
class Notes1dTabletShots : NotesListShots() { override val form = "n1d-tablet" }

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w412dp-h2200dp-xxhdpi")
class Notes1dFont20Shots : NotesListShots() {
    override val form = "n1d-f20"
    @Before fun fontScale() = RuntimeEnvironment.setFontScale(2.0f)
}

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w412dp-h900dp-xxhdpi")
class Notes1dRtlShots : NotesListShots() {
    override val form = "n1d-rtl"
    override val rtl = true
}
