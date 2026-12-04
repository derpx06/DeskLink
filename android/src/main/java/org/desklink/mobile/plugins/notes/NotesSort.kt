/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.plugins.notes

import androidx.compose.foundation.layout.Box
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.compose.foundation.layout.size
import androidx.compose.ui.Modifier
import org.desklink.mobile.R
import org.desklink.mobile.ui.compose.components.CircleIconButton

/** The header's sort button: modified, created or title, and a reverse switch. Saved per device through [NotesListState.pick]. */
@Composable
internal fun NotesSortButton(state: NotesListState) {
    var open by remember { mutableStateOf(false) }
    Box {
        CircleIconButton(R.drawable.sym_swap_vert, stringResource(R.string.notes_sort), { open = true })
        DropdownMenu(expanded = open, onDismissRequest = { open = false }) {
            listOf(SortKey.MODIFIED to R.string.notes_sort_modified, SortKey.CREATED to R.string.notes_sort_created, SortKey.TITLE to R.string.notes_sort_title).forEach { (key, label) ->
                DropdownMenuItem(
                    text = { Text(stringResource(label)) },
                    leadingIcon = { if (state.sort.key == key) Icon(painterResource(R.drawable.sym_check_circle), contentDescription = null, modifier = Modifier.size(20.dp)) },
                    onClick = { state.pick(state.sort.copy(key = key)); open = false },
                )
            }
            DropdownMenuItem(
                text = { Text(stringResource(R.string.notes_sort_reverse)) },
                leadingIcon = { if (state.sort.ascending) Icon(painterResource(R.drawable.sym_check_circle), contentDescription = null, modifier = Modifier.size(20.dp)) },
                onClick = { state.pick(state.sort.copy(ascending = !state.sort.ascending)); open = false },
            )
        }
    }
}
