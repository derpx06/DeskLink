/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.plugins.notes.editor

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.input.key.Key
import androidx.compose.ui.input.key.KeyEventType
import androidx.compose.ui.input.key.isShiftPressed
import androidx.compose.ui.input.key.key
import androidx.compose.ui.input.key.onPreviewKeyEvent
import androidx.compose.ui.input.key.type
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import org.desklink.mobile.R
import org.desklink.mobile.ui.compose.DeskLinkType
import org.desklink.mobile.ui.compose.components.DeskBottomSheet
import org.desklink.mobile.ui.compose.components.GlassSearchField
import org.desklink.mobile.ui.compose.tokens

/**
 * The find bar under the header: the query, "3 / 12", previous and next, close. Enter steps forward (Shift+Enter back), Esc closes.
 * [onStep] runs after the current match moved (the screen scrolls to it).
 */
@Composable
fun FindBar(c: EditorController, onStep: () -> Unit, onClose: () -> Unit, modifier: Modifier = Modifier) {
    val t = tokens
    val matches = c.findMatches()
    val focus = remember { FocusRequester() }
    LaunchedEffect(Unit) { runCatching { focus.requestFocus() } }
    // A new query starts at its first match.
    LaunchedEffect(c.findQuery) { c.findIndex = 0; onStep() }
    val count = if (c.findQuery.isBlank()) "" else if (matches.isEmpty()) stringResource(R.string.nr_find_none) else stringResource(R.string.nr_find_count, c.findIndex.coerceIn(0, matches.lastIndex) + 1, matches.size)
    Row(modifier.fillMaxWidth().padding(horizontal = 8.dp), verticalAlignment = Alignment.CenterVertically) {
        GlassSearchField(
            value = c.findQuery, onValueChange = { c.findQuery = it },
            placeholder = stringResource(R.string.nr_find_hint), clearLabel = stringResource(R.string.nr_find_clear),
            focusRequester = focus, onSearch = { c.findStep(1); onStep() }, magnifier = false,
            modifier = Modifier.weight(1f).onPreviewKeyEvent { e ->
                if (e.type != KeyEventType.KeyDown) return@onPreviewKeyEvent false
                when (e.key) {
                    Key.Enter, Key.NumPadEnter -> { c.findStep(if (e.isShiftPressed) -1 else 1); onStep(); true }
                    Key.Escape -> { onClose(); true }
                    else -> false
                }
            },
        )
        Text(count, style = DeskLinkType.metaSmall, color = t.textDim, maxLines = 1, modifier = Modifier.padding(horizontal = 6.dp).semantics { liveRegion = LiveRegionMode.Polite })
        IconButton(onClick = { c.findStep(-1); onStep() }, enabled = matches.isNotEmpty(), modifier = Modifier.size(48.dp)) {
            Icon(painterResource(R.drawable.sym_expand_less), contentDescription = stringResource(R.string.nr_find_prev), tint = if (matches.isNotEmpty()) t.text else t.textFaint)
        }
        IconButton(onClick = { c.findStep(1); onStep() }, enabled = matches.isNotEmpty(), modifier = Modifier.size(48.dp)) {
            Icon(painterResource(R.drawable.sym_expand_more), contentDescription = stringResource(R.string.nr_find_next), tint = if (matches.isNotEmpty()) t.text else t.textFaint)
        }
        IconButton(onClick = onClose, modifier = Modifier.size(48.dp)) {
            Icon(painterResource(R.drawable.sym_close), contentDescription = stringResource(R.string.nr_find_close), tint = t.text)
        }
    }
}

/** The note's headings as a table of contents (indented by level); a tap goes to the heading. */
@Composable
fun OutlineSheet(items: List<OutlineItem>, onPick: (OutlineItem) -> Unit, onDismiss: () -> Unit) {
    val t = tokens
    DeskBottomSheet(onDismiss = onDismiss) {
        Text(stringResource(R.string.nr_outline), style = DeskLinkType.rowTitle, color = t.text, modifier = Modifier.padding(horizontal = 24.dp, vertical = 8.dp))
        if (items.isEmpty()) {
            Text(stringResource(R.string.nr_outline_empty), style = DeskLinkType.meta, color = t.textDim, modifier = Modifier.padding(horizontal = 24.dp, vertical = 16.dp))
        } else {
            LazyColumn(Modifier.heightIn(max = 420.dp).padding(bottom = 16.dp)) {
                items(items, key = { it.key }) { h ->
                    Box(
                        Modifier.fillMaxWidth().heightIn(min = 48.dp).clickable(role = Role.Button) { onPick(h) }.padding(start = (24 + (h.level - 1) * 16).dp, end = 24.dp),
                        contentAlignment = Alignment.CenterStart,
                    ) {
                        Text(h.title.ifBlank { stringResource(R.string.nr_outline_untitled) }, style = if (h.level == 1) DeskLinkType.rowTitle else DeskLinkType.meta, color = t.text, maxLines = 2)
                    }
                }
            }
        }
    }
}
