/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.ui.compose.screen.transfers

import org.desklink.mobile.ui.compose.cardEdge
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import org.desklink.mobile.R
import org.desklink.mobile.plugins.share.TransferRecord
import org.desklink.mobile.plugins.share.previewKind
import org.desklink.mobile.ui.compose.DeskLinkType
import org.desklink.mobile.ui.compose.components.glass
import org.desklink.mobile.ui.compose.tokens

/**
 * One file as a card for the Files grid (the wide window with the preview pane closed): the thumbnail above the name and the same
 * words as a list row. A tap opens it (the caller's `onOpen`: on a wide window, the preview pane); a long press opens the menu.
 */
@OptIn(ExperimentalFoundationApi::class)
@Composable
fun FileGridCard(record: TransferRecord, deskName: String, revision: Int, actions: TransferActions, modifier: Modifier = Modifier) {
    val t = tokens
    val sizePx = with(LocalDensity.current) { 220.dp.roundToPx() }
    val preview by rememberFilePreview(record, sizePx, revision)
    var menu by remember { mutableStateOf(false) }
    val size = org.desklink.mobile.helpers.Sizes.iec(record.size)
    val desk = record.deviceName.ifBlank { deskName }
    val kind = previewKind(record.mime, record.name)
    val unavailable = preview.missing || preview.notAllowed
    val meta = when {
        preview.missing -> stringResource(R.string.transfers_missing)
        preview.notAllowed -> stringResource(R.string.transfers_not_allowed)
        else -> org.desklink.mobile.ui.compose.ltrRun(stringResource(if (record.sent) R.string.files_to_meta else R.string.files_from_meta, desk, size))
    }
    val moreLabel = stringResource(R.string.transfers_more, record.name)
    val shape = RoundedCornerShape(16.dp)
    Box(modifier) {
        Column(
            Modifier.fillMaxWidth().clip(shape).background(t.surface).cardEdge(shape)
                .combinedClickable(role = Role.Button, onLongClick = { menu = true }, onLongClickLabel = moreLabel, onClick = { if (unavailable) menu = true else actions.onOpen(record) })
                .semantics(mergeDescendants = true) { contentDescription = "${record.name}, $meta" }
                .padding(10.dp),
            verticalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            Box(Modifier.fillMaxWidth().height(120.dp).clip(RoundedCornerShape(12.dp))) { FileThumb(kind, preview, record.name) }
            Text(record.name, style = DeskLinkType.body.copy(fontWeight = FontWeight.Medium), color = t.text, minLines = 2, maxLines = 2, overflow = TextOverflow.MiddleEllipsis)
            Text(meta, style = DeskLinkType.metaSmall, color = if (unavailable) t.red else t.textDim, maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
        DropdownMenu(expanded = menu, onDismissRequest = { menu = false }) {
            if (!unavailable) {
                DropdownMenuItem(text = { Text(stringResource(R.string.transfers_share)) }, onClick = { menu = false; actions.onShare(record) })
                DropdownMenuItem(text = { Text(stringResource(R.string.transfers_open_with)) }, onClick = { menu = false; actions.onOpenWith(record) })
            }
            DropdownMenuItem(text = { Text(stringResource(R.string.transfers_remove)) }, onClick = { menu = false; actions.onRemove(record) })
        }
    }
}
