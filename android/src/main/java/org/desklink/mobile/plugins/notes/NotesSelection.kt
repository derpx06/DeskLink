/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.plugins.notes

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.size
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import org.desklink.mobile.R
import androidx.compose.ui.input.key.isCtrlPressed
import androidx.compose.ui.input.key.key
import org.desklink.mobile.ui.compose.DeskLinkType
import org.desklink.mobile.ui.compose.components.DeskToast
import org.desklink.mobile.ui.compose.tokens

// ---- the actions a row menu, the selection bar and the keyboard share. Each goes through the data layer, so the desk sees it. ----

private fun NotesUi.nameOf(id: String): String = NotesStore.note(host, id)?.let { NotesModel.undoName(it.title, it.body) }.orEmpty()

private fun NotesUi.closeIfOpen(ids: Collection<String>) { if (editing.value in ids) editing.value = null }

internal fun NotesUi.pinNotes(ids: List<String>, pinned: Boolean) {
    ids.forEach { id -> NotesStore.editNote(host, id) { it.copy(pinned = pinned) } }
}

internal fun NotesUi.trashNotes(ids: List<String>) {
    val names = ids.associateWith { nameOf(it) }
    val done = ids.filter { NotesStore.moveToTrash(host, it) }
    if (done.isEmpty()) return
    closeIfOpen(done)
    val message = if (done.size == 1) host.getString(R.string.notes_trashed_named, names[done[0]]) else host.resources.getQuantityString(R.plurals.notes_trashed_count, done.size, done.size)
    undoable?.invoke(message) { done.forEach { NotesStore.restore(host, it) } }
}

internal fun NotesUi.archiveNotes(ids: List<String>, archived: Boolean) {
    val names = ids.associateWith { nameOf(it) }
    val done = ids.filter { NotesStore.setArchived(host, it, archived) }
    if (done.isEmpty() || !archived) return
    closeIfOpen(done)
    val message = if (done.size == 1) host.getString(R.string.notes_archived_named, names[done[0]]) else host.resources.getQuantityString(R.plurals.notes_archived_count, done.size, done.size)
    undoable?.invoke(message) { done.forEach { NotesStore.setArchived(host, it, false) } }
}

internal fun NotesUi.restoreNotes(ids: List<String>) {
    val names = ids.associateWith { nameOf(it) }
    val done = ids.filter { NotesStore.restore(host, it) }
    if (done.size == 1) DeskToast.show(host, host.getString(R.string.notes_restored_named, names[done[0]]))
}

internal fun NotesUi.duplicateNote(id: String) {
    if (NotesStore.duplicate(host, id, host.getString(R.string.notes_copy_suffix)) == null) DeskToast.show(host, host.getString(R.string.notes_dup_failed), true)
}

internal fun NotesUi.foreverNotes(ids: List<String>) {
    closeIfOpen(ids)
    ids.forEach { NotesStore.deleteForever(host, it) }
}

/** The bar that replaces the chips while selecting: close, how many, then Pin, Archive, Trash and Select all (Restore and Delete forever in the trash). */
@Composable
internal fun NotesUi.NotesSelectionBar(state: NotesListState, snap: NotesIndex.Snapshot?, onForever: (List<String>) -> Unit) {
    val t = tokens
    val ids = state.selected.toList()
    val allPinned = ids.isNotEmpty() && ids.all { snap?.notes?.get(it)?.pinned == true }
    val inArchive = state.view == NoteView.Archive
    val inTrash = state.view == NoteView.Trash
    fun bar(run: () -> Unit) = { if (ids.isNotEmpty()) { run(); state.endSelection() } }
    Row(Modifier.fillMaxWidth().heightIn(min = 48.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(2.dp)) {
        BarButton(R.drawable.sym_close, stringResource(R.string.notes_select_done)) { state.endSelection() }
        Text(stringResource(R.string.notes_selected_count, ids.size), style = DeskLinkType.rowTitle, color = t.text, maxLines = 2, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f).semantics { heading() })
        if (inTrash) {
            BarButton(R.drawable.sym_undo, stringResource(R.string.notes_restore), bar { restoreNotes(ids) })
            BarButton(R.drawable.sym_delete, stringResource(R.string.notes_delete_forever)) { if (ids.isNotEmpty()) onForever(ids) }
        } else {
            BarButton(if (allPinned) R.drawable.sym_keep_filled else R.drawable.sym_keep, stringResource(if (allPinned) R.string.notes_unpin else R.string.notes_pin), bar { pinNotes(ids, !allPinned) })
            BarButton(R.drawable.sym_archive, stringResource(if (inArchive) R.string.notes_menu_unarchive else R.string.notes_menu_archive), bar { archiveNotes(ids, !inArchive) })
            BarButton(R.drawable.sym_delete, stringResource(R.string.notes_menu_trash), bar { trashNotes(ids) })
        }
        BarButton(R.drawable.sym_check_circle, stringResource(R.string.notes_select_all)) { state.visibleIds.forEach { if (it !in state.selected) state.selected += it } }
    }
}

@Composable
private fun BarButton(icon: Int, description: String, onClick: () -> Unit) {
    IconButton(onClick = onClick, modifier = Modifier.size(48.dp)) { Icon(painterResource(icon), contentDescription = description, tint = tokens.text, modifier = Modifier.size(24.dp)) }
}

/** Ctrl+N, Ctrl+F, Delete, the arrows and Enter on the list; true when the key was used. Typing in the search field keeps its own keys. */
internal fun NotesUi.handleListKey(state: NotesListState, e: androidx.compose.ui.input.key.KeyEvent, searchFocused: Boolean, focusSearch: () -> Unit): Boolean {
    val key = e.key
    if (e.isCtrlPressed && key == androidx.compose.ui.input.key.Key.N) { editing.value = NotesActivity.fresh(); return true }
    if (e.isCtrlPressed && key == androidx.compose.ui.input.key.Key.F) { focusSearch(); return true }
    if (searchFocused) return false
    val ids = state.visibleIds
    when (key) {
        androidx.compose.ui.input.key.Key.DirectionDown, androidx.compose.ui.input.key.Key.DirectionUp -> {
            if (ids.isEmpty()) return true
            val at = ids.indexOf(state.cursor)
            val next = if (key == androidx.compose.ui.input.key.Key.DirectionDown) (at + 1).coerceAtMost(ids.lastIndex) else if (at < 0) 0 else (at - 1).coerceAtLeast(0)
            state.cursor = ids[next]
            return true
        }
        androidx.compose.ui.input.key.Key.Enter -> { state.cursor?.let { if (state.selecting) state.toggle(it) else editing.value = it } ?: return false; return true }
        androidx.compose.ui.input.key.Key.Delete -> {
            val target = if (state.selecting) state.selected.toList() else listOfNotNull(state.cursor)
            if (target.isEmpty() || state.view == NoteView.Trash) return false
            trashNotes(target); state.endSelection(); state.cursor = null
            return true
        }
    }
    return false
}
