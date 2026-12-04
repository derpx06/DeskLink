/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.plugins.notes.editor

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.DatePicker
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Text
import androidx.compose.material3.rememberDatePickerState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.unit.dp
import org.desklink.mobile.R
import org.desklink.mobile.ui.compose.DeskLinkType
import org.desklink.mobile.ui.compose.components.DeskDialog
import org.desklink.mobile.ui.compose.components.DeskSearchField
import org.desklink.mobile.ui.compose.components.DialogAction
import org.desklink.mobile.ui.compose.tokens
import java.time.Instant
import java.time.ZoneOffset

/** The modal the controller's [Picker] asks for: a note to link to (`[[title]]`) or a day to mention. */
@Composable
fun PickerHost(c: EditorController) {
    when (val p = c.picker) {
        is Picker.NoteLink -> NoteLinkDialog(c.noteTitles(), onPick = { c.finish(p, "[[$it]]") }, onDismiss = { c.finish(p, null) })
        is Picker.Day -> DayDialog(onPick = { c.finish(p, it) }, onDismiss = { c.finish(p, null) })
        null -> Unit
    }
}

/** A note title that is safe inside `[[ ]]` (no brackets or line breaks). */
internal fun linkTitle(title: String) = title.replace(Regex("[\\[\\]\\n\\r]"), " ").trim()

@Composable
internal fun NoteLinkDialog(titles: List<String>, onPick: (String) -> Unit, onDismiss: () -> Unit) {
    var q by remember { mutableStateOf("") }
    val shown = remember(titles, q) {
        titles.map(::linkTitle).filter { it.isNotEmpty() && it.contains(q.trim(), ignoreCase = true) }.distinct().take(60)
    }
    DeskDialog(
        onDismissRequest = onDismiss,
        title = stringResource(R.string.nr_link_title),
        dismiss = DialogAction(stringResource(R.string.cancel), onClick = onDismiss),
        text = {
            Column {
                DeskSearchField(q, { q = it }, stringResource(R.string.nr_link_search), stringResource(R.string.nr_find_clear))
                if (shown.isEmpty()) {
                    Text(stringResource(R.string.nr_link_none), style = DeskLinkType.meta, color = tokens.textDim, modifier = Modifier.padding(top = 12.dp))
                } else {
                    LazyColumn(Modifier.heightIn(max = 280.dp).padding(top = 8.dp)) {
                        items(shown) { title ->
                            Box(Modifier.fillMaxWidth().heightIn(min = 48.dp).clickable(role = Role.Button) { onPick(title) }, contentAlignment = Alignment.CenterStart) {
                                Text(title, style = DeskLinkType.rowTitle, color = tokens.text, maxLines = 2)
                            }
                        }
                    }
                }
            }
        },
    )
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
internal fun DayDialog(onPick: (String) -> Unit, onDismiss: () -> Unit) {
    val state = rememberDatePickerState(initialSelectedDateMillis = System.currentTimeMillis())
    DeskDialog(
        onDismissRequest = onDismiss,
        title = stringResource(R.string.nr_date_title),
        confirm = DialogAction(stringResource(R.string.nr_date_insert), enabled = state.selectedDateMillis != null) {
            // The picker answers in UTC midnight: read it as a UTC date so the day is the one that was tapped.
            state.selectedDateMillis?.let { onPick(Instant.ofEpochMilli(it).atZone(ZoneOffset.UTC).toLocalDate().toString()) }
        },
        dismiss = DialogAction(stringResource(R.string.cancel), onClick = onDismiss),
        text = { DatePicker(state, showModeToggle = false, title = null, headline = null) },
    )
}
