/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.plugins.notes

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import org.desklink.mobile.R
import org.desklink.mobile.ui.compose.DeskLinkType
import org.desklink.mobile.ui.compose.SecondaryButton
import org.desklink.mobile.ui.compose.components.DeskDialog
import org.desklink.mobile.ui.compose.components.DialogAction
import org.desklink.mobile.ui.compose.tokens

private const val DAY_MS = 24L * 3600 * 1000

/** "Deleted 3 days ago, removed in 27 days": the days are whole days, the second part never below today. */
@Composable
internal fun trashAge(trashedAt: Long?, now: Long): String {
    val ago = if (trashedAt == null) 0 else ((now - trashedAt) / DAY_MS).toInt().coerceAtLeast(0)
    val left = 30 - ago
    val first = if (ago == 0) stringResource(R.string.notes_trash_deleted_today) else pluralStringResource(R.plurals.notes_trash_deleted_ago, ago, ago)
    val second = if (left <= 0) stringResource(R.string.notes_trash_removed_today) else pluralStringResource(R.plurals.notes_trash_removed_in, left, left)
    return "$first, $second"
}

/** The honest line above the trash and its Empty trash button. */
@Composable
internal fun NotesUi.TrashHeader(ids: List<String>) {
    var confirm by androidx.compose.runtime.saveable.rememberSaveable { mutableStateOf(false) }
    Column(Modifier.fillMaxWidth().padding(vertical = 8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Text(stringResource(R.string.notes_trash_note), style = DeskLinkType.meta, color = tokens.textDim)
        SecondaryButton(stringResource(R.string.notes_empty_trash), { confirm = true }, tonal = true, height = 48.dp, icon = R.drawable.sym_delete)
    }
    if (confirm) {
        DeskDialog(
            onDismissRequest = { confirm = false },
            title = stringResource(R.string.notes_empty_trash_title),
            text = { Text(stringResource(R.string.notes_empty_trash_body)) },
            confirm = DialogAction(stringResource(R.string.notes_empty_trash), destructive = true) { confirm = false; foreverNotes(ids) },
            dismiss = DialogAction(stringResource(android.R.string.cancel)) { confirm = false },
        )
    }
}

@Composable
internal fun NotesUi.TrashActions(note: Note, onForever: () -> Unit) {
    Row(Modifier.fillMaxWidth().padding(bottom = 12.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        SecondaryButton(stringResource(R.string.notes_restore), { restoreNotes(listOf(note.id)) }, tonal = true, height = 48.dp, icon = R.drawable.sym_undo)
        SecondaryButton(stringResource(R.string.notes_delete_forever), onForever, tonal = true, height = 48.dp, icon = R.drawable.sym_delete)
    }
}

@Composable
internal fun NotesUi.ArchiveActions(note: Note) {
    Row(Modifier.fillMaxWidth().padding(bottom = 12.dp)) {
        SecondaryButton(stringResource(R.string.notes_menu_unarchive), { archiveNotes(listOf(note.id), false) }, tonal = true, height = 48.dp, icon = R.drawable.sym_archive)
    }
}

/** The shared confirmation for Delete forever (one note or a selection). */
@Composable
internal fun NotesUi.ConfirmForever(ids: List<String>, onDone: () -> Unit, onCancel: () -> Unit) {
    DeskDialog(
        onDismissRequest = onCancel,
        title = stringResource(if (ids.size == 1) R.string.notes_delete_forever_title else R.string.notes_delete_forever_all_title),
        text = { Text(stringResource(R.string.notes_delete_forever_body)) },
        confirm = DialogAction(stringResource(R.string.notes_delete_forever), destructive = true) { foreverNotes(ids); onDone() },
        dismiss = DialogAction(stringResource(android.R.string.cancel)) { onCancel() },
    )
}
