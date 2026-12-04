/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.plugins.notes

import android.content.Context
import android.content.SharedPreferences
import androidx.annotation.StringRes
import androidx.preference.PreferenceManager
import org.desklink.mobile.R

/** The smart views, in the order the chips and the rail show them. Tag views are added after these, one per tag. */
object NotesViews {
    val smart: List<NoteView> = listOf(NoteView.All, NoteView.Pinned, NoteView.Tasks, NoteView.Recent, NoteView.HasAttachment, NoteView.Archive, NoteView.Trash)

    @StringRes
    fun label(view: NoteView): Int = when (view) {
        NoteView.All -> R.string.notes_view_all
        NoteView.Pinned -> R.string.notes_view_pinned
        NoteView.Tasks -> R.string.notes_view_tasks
        NoteView.Recent -> R.string.notes_view_recent
        NoteView.HasAttachment -> R.string.notes_view_attachments
        NoteView.Archive -> R.string.notes_view_archive
        NoteView.Trash -> R.string.notes_view_trash
        is NoteView.Tag -> R.string.notes_view_tag
    }

    /** `all`, `pinned`, ..., `tag:<name>`: the stored form. */
    fun key(view: NoteView): String = if (view is NoteView.Tag) "tag:${view.name}" else when (view) {
        NoteView.All -> "all"
        NoteView.Pinned -> "pinned"
        NoteView.Tasks -> "tasks"
        NoteView.Recent -> "recent"
        NoteView.HasAttachment -> "attachments"
        NoteView.Archive -> "archive"
        NoteView.Trash -> "trash"
        else -> "all"
    }

    /** Unknown or damaged values read as All. */
    fun parse(key: String?): NoteView = when {
        key == null -> NoteView.All
        key.startsWith("tag:") && key.length > 4 -> NoteView.Tag(key.substring(4))
        else -> smart.firstOrNull { key(it) == key } ?: NoteView.All
    }
}

/**
 * What the Notes list shows: view, sort and the search text. View and sort are per device and never synced; the search text
 * lives only in memory (a search is not written to disk).
 */
data class NotesViewState(val view: NoteView = NoteView.All, val sort: NoteSort = NoteSort(), val query: String = "") {
    fun save(context: Context) = save(PreferenceManager.getDefaultSharedPreferences(context))

    fun save(prefs: SharedPreferences) {
        prefs.edit().putString(VIEW, NotesViews.key(view)).putString(SORT, sort.key.name.lowercase()).putBoolean(ASC, sort.ascending).apply()
    }

    companion object {
        private const val VIEW = "notes_view"
        private const val SORT = "notes_sort"
        private const val ASC = "notes_sort_asc"

        fun load(context: Context) = load(PreferenceManager.getDefaultSharedPreferences(context))

        fun load(prefs: SharedPreferences) = NotesViewState(
            NotesViews.parse(prefs.getString(VIEW, null)),
            NoteSort(SortKey.entries.firstOrNull { it.name.equals(prefs.getString(SORT, null), true) } ?: SortKey.MODIFIED, prefs.getBoolean(ASC, false)),
        )
    }
}
