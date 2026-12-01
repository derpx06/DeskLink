/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.plugins.notes

import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import org.desklink.mobile.R
import org.desklink.mobile.ui.compose.DeskLinkType
import org.desklink.mobile.ui.compose.components.FilterChips
import org.desklink.mobile.ui.compose.tokens

/** `#tag` pills under a row's words: three at most, then "+N". Display only: the row's tap opens the note; the chip row filters by tag. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
internal fun TagChips(tags: List<String>, modifier: Modifier = Modifier) {
    val t = tokens
    val shown = tags.take(MAX_ROW_TAGS)
    FlowRow(modifier, horizontalArrangement = Arrangement.spacedBy(4.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
        shown.forEach { tag ->
            Text(stringResource(R.string.notes_view_tag, tag), style = DeskLinkType.metaSmall, color = t.textDim, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.border(1.dp, t.hairline, CircleShape).padding(horizontal = 7.dp, vertical = 2.dp))
        }
        if (tags.size > shown.size) Text(stringResource(R.string.notes_tags_more, tags.size - shown.size), style = DeskLinkType.metaSmall, color = t.textDim, maxLines = 1, modifier = Modifier.padding(horizontal = 4.dp, vertical = 2.dp))
    }
}

internal const val MAX_ROW_TAGS = 3

/** The views the chip row and the rail offer: the smart views, one per tag, then Archive and Trash. The open tag stays listed even when no note carries it. */
internal fun chipViews(snap: NotesIndex.Snapshot?, current: NoteView): List<NoteView> {
    val tags = snap?.tags().orEmpty().map { NoteView.Tag(it.first) }.toMutableList<NoteView>()
    if (current is NoteView.Tag && tags.none { it == current }) tags += current
    return listOf(NoteView.All, NoteView.Pinned, NoteView.Tasks, NoteView.Recent) + tags + listOf(NoteView.Archive, NoteView.Trash)
}

/** One row of chips (the shared filter style) that scrolls sideways: smart views, tags with their counts, Archive, Trash. */
@Composable
internal fun NotesViewChips(state: NotesListState, snap: NotesIndex.Snapshot?, modifier: Modifier = Modifier) {
    val views = chipViews(snap, state.view)
    val counts = snap?.tags().orEmpty().toMap()
    val labels = views.map { v ->
        if (v is NoteView.Tag) stringResource(R.string.notes_tag_chip, stringResource(R.string.notes_view_tag, v.name), counts[v.name] ?: 0) else stringResource(NotesViews.label(v))
    }
    org.desklink.mobile.ui.compose.screen.tabs.TonalChips(labels, views.indexOf(state.view).coerceAtLeast(0), { state.pick(views[it]) }, modifier)
}
