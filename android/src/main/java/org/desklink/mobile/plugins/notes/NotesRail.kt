/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.plugins.notes

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import org.desklink.mobile.R
import org.desklink.mobile.ui.compose.DeskLinkType
import org.desklink.mobile.ui.compose.components.GroupLabel
import org.desklink.mobile.ui.compose.tokens

/** The wide layout's left column (about 200 dp): the smart views, then the tags, then Archive and Trash, each with how many notes it holds. */
@Composable
internal fun NotesRail(state: NotesListState, modifier: Modifier = Modifier) {
    val snap = state.snapshot
    val views = chipViews(snap, state.view)
    val tags = snap?.tags().orEmpty().toMap()
    Column(modifier.verticalScroll(rememberScrollState()).selectableGroup().padding(top = 8.dp, bottom = 24.dp), verticalArrangement = Arrangement.spacedBy(2.dp)) {
        views.forEach { v ->
            if (v is NoteView.Tag && views.indexOf(v) == views.indexOfFirst { it is NoteView.Tag }) GroupLabel(stringResource(R.string.notes_rail_tags))
            val label = if (v is NoteView.Tag) stringResource(R.string.notes_view_tag, v.name) else stringResource(NotesViews.label(v))
            val count = if (v is NoteView.Tag) tags[v.name] ?: 0 else snap?.count(v)
            RailItem(label, count, state.view == v) { state.pick(v) }
        }
    }
}

@Composable
private fun RailItem(label: String, count: Int?, selected: Boolean, onClick: () -> Unit) {
    val t = tokens
    Row(
        Modifier.fillMaxWidth().heightIn(min = 48.dp).background(if (selected) t.glass else androidx.compose.ui.graphics.Color.Transparent, RoundedCornerShape(12.dp))
            .selectable(selected = selected, role = Role.Tab, onClick = onClick).padding(horizontal = 12.dp, vertical = 8.dp),
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        Text(label, style = DeskLinkType.rowTitle, color = if (selected) t.text else t.textDim, maxLines = 2, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f))
        if (count != null) Text(count.toString(), style = DeskLinkType.metaSmall, color = t.textFaint, maxLines = 1)
    }
}
