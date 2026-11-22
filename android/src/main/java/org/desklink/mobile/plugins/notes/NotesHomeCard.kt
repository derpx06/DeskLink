/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.plugins.notes

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.unit.dp
import org.desklink.mobile.R
import org.desklink.mobile.ui.compose.DeskLinkType
import org.desklink.mobile.ui.compose.components.ListRow
import org.desklink.mobile.ui.compose.components.glass
import org.desklink.mobile.ui.compose.screen.home.HomeSection
import org.desklink.mobile.ui.compose.tokens

/** Home's Notes section: pinned and latest notes (`limit` rows) as list rows, "All notes" at the end of the title. Local-first: always shown. */
@Composable
fun NotesHomeCard(onOpenList: () -> Unit, onOpenNote: (String) -> Unit, onNew: () -> Unit, limit: Int = 3, modifier: Modifier = Modifier) {
    val t = tokens
    val context = LocalContext.current
    val revision by NotesStore.revision.collectAsState()
    val notes = remember(revision) { NotesStore.listed(context).take(limit) }
    val kind = stringResource(R.string.home_note_kind)
    Column(modifier) {
        HomeSection(stringResource(R.string.notes_title), action = stringResource(R.string.home_all_notes), onAction = onOpenList)
        // The rows bring their own 15 dp: the same rhythm as the Files list, not 16 more between them.
        if (notes.isEmpty()) {
            Text(
                stringResource(R.string.home_notes_empty_row), style = DeskLinkType.body, color = t.textDim,
                modifier = Modifier.padding(top = 16.dp).fillMaxWidth().glass(RoundedCornerShape(16.dp)).clip(RoundedCornerShape(16.dp)).clickable(role = Role.Button, onClick = onNew).padding(16.dp),
            )
        }
        notes.forEach { note ->
            val preview = note.body.lineSequence().map(String::trim).filter(String::isNotEmpty).drop(if (note.title.isBlank()) 1 else 0).firstOrNull()
            ListRow(
                leadingSize = androidx.compose.ui.unit.DpSize(50.dp, 64.dp),
                title = note.label,
                meta = listOfNotNull(kind, preview).joinToString(" · "),
                onClick = { onOpenNote(note.id) },
                // At a large font the words need the width: the paper thumbnail steps aside.
                leading = if (androidx.compose.ui.platform.LocalDensity.current.fontScale > org.desklink.mobile.ui.compose.TextScale.CROWDED) null else ({ NoteThumb() }),
                trailing = if (note.pinned) ({ Icon(painterResource(R.drawable.sym_keep_filled), contentDescription = stringResource(R.string.notes_pinned), tint = t.accentText, modifier = Modifier.size(16.dp)) }) else null,
            )
        }
    }
}

/** The 50 x 64 note preview of the design: a glass tile with an amber title stroke (60 %) and three faint lines, 5 dp apart. */
@Composable
private fun NoteThumb() {
    val t = tokens
    Column(
        Modifier.fillMaxSize().glass(RoundedCornerShape(12.dp)).padding(horizontal = 8.dp, vertical = 10.dp),
        verticalArrangement = Arrangement.spacedBy(5.dp),
    ) {
        Box(Modifier.fillMaxWidth(0.6f).height(3.dp).background(t.amber, CircleShape))
        repeat(3) { Box(Modifier.fillMaxWidth().height(3.dp).background(t.textFaint.copy(alpha = 0.6f), CircleShape)) }
    }
}
