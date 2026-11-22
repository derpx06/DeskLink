/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.ui.compose.screen.transfers

import android.text.format.DateFormat
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import java.util.Date
import org.desklink.mobile.R
import org.desklink.mobile.plugins.share.TransferRecord
import org.desklink.mobile.plugins.share.hasPicture
import org.desklink.mobile.plugins.share.previewKind
import org.desklink.mobile.ui.compose.DeskLinkType
import org.desklink.mobile.ui.compose.DeskLinkFixed
import androidx.compose.foundation.border
import org.desklink.mobile.ui.compose.isHighContrast
import org.desklink.mobile.ui.compose.enter
import org.desklink.mobile.ui.compose.components.FilterChips
import org.desklink.mobile.ui.compose.components.ListRow
import org.desklink.mobile.ui.compose.components.Hairline
import org.desklink.mobile.ui.compose.components.glass
import org.desklink.mobile.ui.compose.components.shimmer
import org.desklink.mobile.ui.compose.tokens

/** All / Images / Documents / Archives: one row (it scrolls sideways at a large font). */
@Composable
fun FileChipsRow(selected: FileFilter, onSelect: (FileFilter) -> Unit, modifier: Modifier = Modifier) {
    val label = stringResource(R.string.files_filters)
    val options = FileFilter.entries.map { stringResource(it.label) }
    FilterChips(options, selected.ordinal, { onSelect(FileFilter.entries[it]) }, modifier.selectableGroup().semantics { contentDescription = label })
}

/**
 * The 54 x 70 lead of a file row: its picture once decoded, else the design's pastel sheet (pink, blue or rose; the same in light and
 * dark) with three faint lines (a document) or the type glyph (a picture, a clip, a sound), inside a hairline.
 */
@Composable
fun FileThumb(kindOf: org.desklink.mobile.plugins.share.PreviewKind, preview: FilePreview, seed: String = "") {
    val t = tokens
    val bitmap = preview.bitmap
    val sheet = if (t.isHighContrast) listOf(t.surface2, t.surface2) else when {
        kindOf == org.desklink.mobile.plugins.share.PreviewKind.PDF -> listOf(DeskLinkFixed.sheetA, DeskLinkFixed.sheetB, DeskLinkFixed.sheetC)[Math.floorMod(seed.hashCode(), 3)]
        else -> DeskLinkFixed.sheetB
    }
    val ink = if (t.isHighContrast) t.text else DeskLinkFixed.sheetInk
    Box(Modifier.fillMaxSize().border(1.dp, t.hairline, androidx.compose.foundation.shape.RoundedCornerShape(12.dp)), contentAlignment = Alignment.Center) {
        when {
            preview.loading && kindOf.hasPicture -> Box(Modifier.fillMaxSize().shimmer())
            bitmap != null -> Image(bitmap.asImageBitmap(), contentDescription = null, contentScale = ContentScale.Crop, modifier = Modifier.fillMaxSize())
            else -> {
                Box(Modifier.fillMaxSize().background(Brush.verticalGradient(sheet)))
                if (preview.missing) {
                    Icon(painterResource(R.drawable.sym_broken_image), contentDescription = null, tint = if (t.isHighContrast) t.red else DeskLinkFixed.sheetInk, modifier = Modifier.size(24.dp))
                } else if (kindOf == org.desklink.mobile.plugins.share.PreviewKind.PDF || kindOf == org.desklink.mobile.plugins.share.PreviewKind.TEXT || kindOf == org.desklink.mobile.plugins.share.PreviewKind.OTHER) {
                    // Three lines, 9 dp in from the sides, 13 down, 7 apart.
                    Column(Modifier.fillMaxSize().padding(horizontal = 9.dp).padding(top = 13.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                        repeat(4) { i -> Box(Modifier.fillMaxWidth().height(3.dp).background(ink.copy(alpha = if (i == 0) 0.22f else 0.16f), androidx.compose.foundation.shape.RoundedCornerShape(2.dp))) }
                    }
                } else {
                    Icon(painterResource(iconFor(kindOf)), contentDescription = null, tint = ink.copy(alpha = 0.7f), modifier = Modifier.size(24.dp))
                }
            }
        }
    }
}

/** One file: thumbnail, name, "From manas-82xf · 4.3 MiB", the overflow menu (Share, Open with, Remove) at the end; long-press opens the menu too. */
@Composable
fun FileListRow(
    record: TransferRecord, deskName: String, revision: Int, actions: TransferActions,
    divider: Boolean, selected: Boolean = false, index: Int = Int.MAX_VALUE, animateIn: Boolean = false,
) {
    val t = tokens
    val context = LocalContext.current
    val sizePx = with(LocalDensity.current) { 140.dp.roundToPx() }
    val preview by rememberFilePreview(record, sizePx, revision)
    var menu by remember { mutableStateOf(false) }
    val size = org.desklink.mobile.helpers.Sizes.iec(record.size)
    val time = DateFormat.getTimeFormat(context).format(Date(record.time))
    val desk = record.deviceName.ifBlank { deskName }
    val kind = previewKind(record.mime, record.name)
    val moreLabel = stringResource(R.string.transfers_more, record.name)
    val unavailable = preview.missing || preview.notAllowed
    val meta = when {
        preview.missing -> stringResource(R.string.transfers_missing)
        preview.notAllowed -> stringResource(R.string.transfers_not_allowed)
        else -> stringResource(if (record.sent) R.string.files_to_meta else R.string.files_from_meta, desk, size)
    }
    val description = stringResource(if (record.sent) R.string.transfers_item_sent else R.string.transfers_item_received, record.name, size, desk, time) +
        if (unavailable) ". $meta" else ""
    Column(Modifier.fillMaxWidth().then(if (animateIn && index < 6) Modifier.enter(index) else Modifier)) {
        ListRow(
            record.name, meta,
            onClick = { if (unavailable) menu = true else actions.onOpen(record) },
            selected = selected, chevron = false, fileName = true,
            onLongClick = { menu = true }, onLongClickLabel = moreLabel,
            modifier = Modifier.semantics(mergeDescendants = true) { contentDescription = description },
            leading = { FileThumb(kind, preview, record.name) },
            trailing = {
                Box {
                    IconButton(onClick = { menu = true }, modifier = Modifier.size(48.dp)) {
                        Icon(painterResource(R.drawable.sym_more_vert), contentDescription = moreLabel, tint = if (unavailable) t.red else t.textFaint)
                    }
                    DropdownMenu(expanded = menu, onDismissRequest = { menu = false }) {
                        if (!unavailable) {
                            DropdownMenuItem(text = { Text(stringResource(R.string.transfers_share)) }, onClick = { menu = false; actions.onShare(record) })
                            DropdownMenuItem(text = { Text(stringResource(R.string.transfers_open_with)) }, onClick = { menu = false; actions.onOpenWith(record) })
                        }
                        DropdownMenuItem(text = { Text(stringResource(R.string.transfers_remove)) }, onClick = { menu = false; actions.onRemove(record) })
                    }
                }
            },
        )
        if (divider) Hairline()
    }
}

/** Placeholder rows while the list is not known yet: the same 54 x 70 sheets and two lines each. */
@Composable
fun FilesSkeleton(rows: Int = 4, modifier: Modifier = Modifier) {
    val loading = stringResource(R.string.files_loading)
    Column(modifier.fillMaxWidth().semantics(mergeDescendants = true) { contentDescription = loading }) {
        repeat(rows) {
            Row(Modifier.fillMaxWidth().padding(horizontal = 12.dp, vertical = 8.dp), horizontalArrangement = Arrangement.spacedBy(14.dp), verticalAlignment = Alignment.CenterVertically) {
                Box(Modifier.size(54.dp, 70.dp).background(tokens.surface2, androidx.compose.foundation.shape.RoundedCornerShape(12.dp)).shimmer())
                Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    Box(Modifier.fillMaxWidth(0.6f).height(14.dp).background(tokens.surface2, CircleShape).shimmer())
                    Box(Modifier.fillMaxWidth(0.4f).height(12.dp).background(tokens.surface2, CircleShape).shimmer())
                }
            }
        }
    }
}

/** "Removed from the list" with Undo: a glass pill that waits [DeskUndo.HOLD_MS] and then makes it final. */
@Composable
fun UndoBar(text: String, undo: String, onUndo: () -> Unit, onExpire: () -> Unit, modifier: Modifier = Modifier) {
    val t = tokens
    LaunchedEffect(text) {
        kotlinx.coroutines.delay(DeskUndo.HOLD_MS)
        onExpire()
    }
    Row(
        modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 8.dp).glass(androidx.compose.foundation.shape.RoundedCornerShape(26.dp), strong = true)
            .padding(start = 20.dp, end = 4.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Text(text, style = DeskLinkType.body, color = t.text, maxLines = 2, modifier = Modifier.weight(1f).padding(vertical = 8.dp))
        org.desklink.mobile.ui.compose.DeskTextButton(undo, onUndo)
    }
}

object DeskUndo { const val HOLD_MS = 5000L }
