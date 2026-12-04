/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.plugins.notes

import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.res.stringResource
import org.desklink.mobile.R

/** What a long press on a row offers; in the trash it is Restore and Delete forever. */
@Composable
internal fun NotesUi.NoteRowMenu(note: Note, s: NoteSummary, state: NotesListState, onDismiss: () -> Unit, onForever: () -> Unit) {
    fun item(label: Int, run: () -> Unit) = @Composable { DropdownMenuItem(text = { Text(stringResource(label)) }, onClick = { onDismiss(); run() }) }
    DropdownMenu(expanded = true, onDismissRequest = onDismiss) {
        if (s.trashedAt != null) {
            item(R.string.notes_restore) { restoreNotes(listOf(note.id)) }()
            item(R.string.notes_delete_forever, onForever)()
        } else {
            item(if (note.pinned) R.string.notes_unpin else R.string.notes_pin) { pinNotes(listOf(note.id), !note.pinned) }()
            item(if (s.archived) R.string.notes_menu_unarchive else R.string.notes_menu_archive) { archiveNotes(listOf(note.id), !s.archived) }()
            item(R.string.notes_menu_trash) { trashNotes(listOf(note.id)) }()
            item(R.string.notes_menu_duplicate) { duplicateNote(note.id) }()
            item(R.string.notes_menu_select) { state.select(note.id) }()
        }
    }
}
