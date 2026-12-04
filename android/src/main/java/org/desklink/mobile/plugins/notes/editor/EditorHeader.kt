/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.plugins.notes.editor

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.size
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import org.desklink.mobile.R
import org.desklink.mobile.ui.compose.components.ScreenHeader
import org.desklink.mobile.ui.compose.tokens

/** The wide window's expand toggle: the editor alone ([expanded]) or beside the list. Null on a phone, where the editor is already alone. */
class NoteExpand(val expanded: Boolean, val toggle: () -> Unit)

val LocalNoteExpand = androidx.compose.runtime.compositionLocalOf<NoteExpand?> { null }

/**
 * The editor's top row: back, undo and redo (dimmed when there is nothing to undo), pin and the overflow menu. [menu] fills the
 * menu (it is handed a function that closes it).
 */
@Composable
fun EditorHeader(
    onBack: () -> Unit,
    pinned: Boolean,
    onPin: () -> Unit,
    canUndo: Boolean,
    canRedo: Boolean,
    onUndo: () -> Unit,
    onRedo: () -> Unit,
    readOnly: Boolean = false,
    menu: @Composable ColumnScope.(close: () -> Unit) -> Unit,
) {
    val t = tokens
    val expand = LocalNoteExpand.current
    androidx.compose.foundation.layout.BoxWithConstraints {
    // Six 48 dp buttons and the page's 8 dp: in a narrow pane the last one (More) was squeezed to 36 dp. Undo and Redo then go
    // to the top of More, so every target keeps its 48 dp.
    val buttons = 2 + (if (expand != null) 1 else 0) + (if (readOnly) 0 else 3)
    val narrow = maxWidth < (8 + 48 * buttons).dp
    ScreenHeader(onBack) {
        if (expand != null) IconButton(onClick = expand.toggle, modifier = Modifier.size(48.dp)) {
            Icon(
                painterResource(if (expand.expanded) R.drawable.sym_close_fullscreen else R.drawable.sym_aspect_ratio),
                contentDescription = stringResource(if (expand.expanded) R.string.notes_collapse else R.string.notes_expand), tint = t.text,
            )
        }
        if (!readOnly) {
            if (!narrow) IconButton(onClick = onUndo, enabled = canUndo, modifier = Modifier.size(48.dp)) {
                Icon(painterResource(R.drawable.sym_undo), contentDescription = stringResource(R.string.ne_tool_undo), tint = if (canUndo) t.text else t.textFaint)
            }
            if (!narrow) IconButton(onClick = onRedo, enabled = canRedo, modifier = Modifier.size(48.dp)) {
                Icon(painterResource(R.drawable.sym_redo), contentDescription = stringResource(R.string.ne_tool_redo), tint = if (canRedo) t.text else t.textFaint)
            }
            IconButton(onClick = onPin, modifier = Modifier.size(48.dp)) {
                Icon(
                    painterResource(if (pinned) R.drawable.sym_keep_filled else R.drawable.sym_keep),
                    contentDescription = stringResource(if (pinned) R.string.notes_unpin else R.string.notes_pin),
                    tint = if (pinned) t.accentText else t.text,
                )
            }
        }
        var open by remember { mutableStateOf(false) }
        Box {
            IconButton(onClick = { open = true }, modifier = Modifier.size(48.dp)) {
                Icon(painterResource(R.drawable.sym_more_vert), contentDescription = stringResource(R.string.ne_more), tint = t.text)
            }
            DropdownMenu(expanded = open, onDismissRequest = { open = false }) {
                if (narrow && !readOnly) {
                    androidx.compose.material3.DropdownMenuItem(text = { androidx.compose.material3.Text(stringResource(R.string.ne_tool_undo)) }, enabled = canUndo, onClick = { open = false; onUndo() })
                    androidx.compose.material3.DropdownMenuItem(text = { androidx.compose.material3.Text(stringResource(R.string.ne_tool_redo)) }, enabled = canRedo, onClick = { open = false; onRedo() })
                }
                menu { open = false }
            }
        }
    }
    }
}
