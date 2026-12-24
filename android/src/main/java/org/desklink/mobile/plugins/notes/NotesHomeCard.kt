/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.plugins.notes

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.unit.dp
import org.desklink.mobile.R
import org.desklink.mobile.ui.compose.DeskLinkType
import org.desklink.mobile.ui.compose.IconHues
import org.desklink.mobile.ui.compose.components.IconTile
import org.desklink.mobile.ui.compose.components.ListRow
import org.desklink.mobile.ui.compose.components.glass
import org.desklink.mobile.ui.compose.screen.home.HomeSection
import org.desklink.mobile.ui.compose.screen.settings.SettingsGroup
import org.desklink.mobile.ui.compose.hueTint
import org.desklink.mobile.ui.compose.tokens

/** Home's Notes section: pinned and latest notes (`limit` rows) as list rows, "All notes" at the end of the title. Local-first: always shown. */
@Composable
fun NotesHomeCard(onOpenList: () -> Unit, onOpenNote: (String) -> Unit, onNew: () -> Unit, limit: Int = 3, modifier: Modifier = Modifier) {
    val t = tokens
    val context = LocalContext.current
    val revision by NotesStore.revision.collectAsState()
    val notes = remember(revision) { NotesStore.listed(context).take(limit) }
    val tint = t.hueTint(IconHues.notes)
    val kind = stringResource(R.string.home_note_kind)
    Column(modifier) {
        HomeSection(stringResource(R.string.notes_title), action = stringResource(R.string.home_all_notes), onAction = onOpenList)
        if (notes.isEmpty()) {
            Text(
                stringResource(R.string.home_notes_empty_row), style = DeskLinkType.body, color = t.textDim,
                modifier = Modifier.padding(top = 16.dp).fillMaxWidth().glass(RoundedCornerShape(16.dp)).clip(RoundedCornerShape(16.dp)).clickable(role = Role.Button, onClick = onNew).padding(16.dp),
            )
        } else SettingsGroup(Modifier.padding(top = 12.dp)) { notes.forEach { note ->
            val preview = NotesModel.preview(note).ifEmpty { null }
            ListRow(
                modifier = Modifier.padding(horizontal = 14.dp),
                leadingSize = androidx.compose.ui.unit.DpSize(40.dp, 40.dp),
                title = note.label,
                meta = listOfNotNull(kind, preview).joinToString(" · "),
                onClick = { onOpenNote(note.id) },
                // At a large font the words need the width: the icon steps aside.
                leading = if (androidx.compose.ui.platform.LocalDensity.current.fontScale > org.desklink.mobile.ui.compose.TextScale.CROWDED) null else ({ IconTile(R.drawable.sym_edit_note, size = 40.dp, container = tint.tile, content = tint.glyph) }),
                trailing = if (note.pinned) ({ Icon(painterResource(R.drawable.sym_keep_filled), contentDescription = stringResource(R.string.notes_pinned), tint = t.accentText, modifier = Modifier.size(16.dp)) }) else null,
            )
        } }
    }
}
