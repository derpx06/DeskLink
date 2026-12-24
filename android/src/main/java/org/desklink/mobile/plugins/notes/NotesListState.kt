/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.plugins.notes

import android.content.Context
import androidx.compose.runtime.Composable
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.preference.PreferenceManager

/** Notes the lists outside Notes itself show (Home, the widget, the palette): not in the trash, not archived. Same order as [NotesStore.notes]. */
fun NotesStore.listed(context: Context): List<Note> = notes(context).filter { !it.isTrashed && !it.isArchived }

/**
 * What the Notes tab shares between its rail, its chips and its list: the view and the sort (saved per device), the multi-select,
 * the keyboard cursor and the derived [snapshot]. One per Notes tab; the search text stays with the caller (memory only).
 */
@Stable
class NotesListState(private val context: Context, initial: NotesViewState, railOpen: Boolean, /** Outlives the list, which a phone takes away while a note is open. */ val scroll: androidx.compose.foundation.lazy.LazyListState = androidx.compose.foundation.lazy.LazyListState()) {
    var view by mutableStateOf(initial.view)
        private set
    var sort by mutableStateOf(initial.sort)
        private set
    var railOpen by mutableStateOf(railOpen)
        private set
    /** Focus mode: the editor alone, no list and no rail. */
    var focus by mutableStateOf(false)
    var selecting by mutableStateOf(false)
        private set
    val selected = mutableStateListOf<String>()
    /** The row the arrow keys are on. */
    var cursor by mutableStateOf<String?>(null)
    /** Ids of the rows on screen, top to bottom (the arrow keys walk them). */
    var visibleIds by mutableStateOf<List<String>>(emptyList())
    var snapshot by mutableStateOf<NotesIndex.Snapshot?>(null)
    internal val index = NotesIndex()

    fun pick(v: NoteView) {
        view = v
        endSelection()
        NotesViewState(view, sort).save(context)
    }

    fun pick(s: NoteSort) {
        sort = s
        NotesViewState(view, sort).save(context)
    }

    fun toggleRail() {
        railOpen = !railOpen
        PreferenceManager.getDefaultSharedPreferences(context).edit().putBoolean(RAIL, railOpen).apply()
    }

    fun select(id: String) { selecting = true; if (id !in selected) selected += id }
    fun toggle(id: String) { if (id in selected) selected -= id else selected += id }
    fun endSelection() { selecting = false; selected.clear() }

    companion object {
        private const val RAIL = "notes_rail_open"
        fun railPref(context: Context) = PreferenceManager.getDefaultSharedPreferences(context).getBoolean(RAIL, true)
    }
}

@Composable
fun rememberNotesListState(context: Context): NotesListState {
    val scroll = androidx.compose.foundation.lazy.rememberLazyListState()
    val rail = rememberSaveable { NotesListState.railPref(context) }
    val new = { NotesListState(context, NotesViewState.load(context), rail, scroll) }
    // What is selected stays selected over a rotation.
    return rememberSaveable(
        saver = androidx.compose.runtime.saveable.listSaver(
            save = { if (it.selecting) it.selected.toList() else emptyList() },
            restore = { ids: List<String> -> new().apply { ids.forEach(::select) } },
        ),
        init = new,
    )
}
