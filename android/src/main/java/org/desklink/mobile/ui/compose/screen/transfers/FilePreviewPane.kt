/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.ui.compose.screen.transfers

import org.desklink.mobile.ui.compose.screenTopPadding
import android.text.format.DateUtils
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import android.net.Uri
import org.desklink.mobile.plugins.share.PreviewKind
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import org.desklink.mobile.R
import org.desklink.mobile.plugins.share.TransferRecord
import org.desklink.mobile.plugins.share.hasPicture
import org.desklink.mobile.plugins.share.previewKind
import org.desklink.mobile.ui.compose.DeskLinkType
import org.desklink.mobile.ui.compose.components.DetailPane
import org.desklink.mobile.ui.compose.components.PaneButton
import org.desklink.mobile.ui.compose.components.PaneButtonKind
import org.desklink.mobile.ui.compose.components.bg2
import org.desklink.mobile.ui.compose.DeskLinkFixed
import org.desklink.mobile.ui.compose.components.EmptyState
import org.desklink.mobile.ui.compose.components.shimmer
import org.desklink.mobile.ui.compose.tokens

/**
 * The detail pane of the Files tab on a wide window: a translucent rounded pane with the picked file's name and where it came from,
 * the file itself (a PDF scrolls page by page), and Open / Share / Open with / Remove from list. A different file cross-fades.
 */
@Composable
fun FilePreviewPane(record: TransferRecord?, deskName: String, revision: Int, actions: TransferActions, modifier: Modifier = Modifier, onClose: (() -> Unit)? = null) {
    Box(modifier.fillMaxSize().screenTopPadding().padding(end = 22.dp, bottom = 18.dp)) {
        androidx.compose.animation.Crossfade(record, animationSpec = androidx.compose.animation.core.tween(if (org.desklink.mobile.ui.compose.components.rememberReducedMotion()) 90 else 220), label = "file-pane") { r ->
            if (r == null) {
                DetailPane(Modifier.fillMaxSize()) {
                    Box(Modifier.weight(1f).fillMaxWidth(), contentAlignment = Alignment.Center) {
                        EmptyState(R.drawable.sym_folder, stringResource(R.string.files_select_title), stringResource(R.string.files_select_body))
                    }
                }
            } else {
                PaneBody(r, deskName, revision, actions, onClose)
            }
        }
    }
}

@Composable
private fun PaneBody(record: TransferRecord, deskName: String, revision: Int, actions: TransferActions, onClose: (() -> Unit)?) {
    val t = tokens
    val kind = previewKind(record.mime, record.name)
    val preview by rememberFilePreview(record, 1200, revision)
    val size = org.desklink.mobile.helpers.Sizes.iec(record.size)
    val desk = record.deviceName.ifBlank { deskName }
    val whenText = DateUtils.formatDateTime(LocalContext.current, record.time, DateUtils.FORMAT_SHOW_DATE or DateUtils.FORMAT_SHOW_TIME or DateUtils.FORMAT_ABBREV_MONTH)
    val unavailable = preview.missing || preview.notAllowed
    DetailPane(Modifier.fillMaxSize()) {
        androidx.compose.foundation.layout.Row(verticalAlignment = Alignment.Top) {
        Column(Modifier.weight(1f)) {
            Text(record.name, style = DeskLinkType.paneTitle, color = t.text, maxLines = 2, overflow = TextOverflow.MiddleEllipsis)
            Text(
                when {
                    preview.missing -> stringResource(R.string.transfers_missing)
                    preview.notAllowed -> stringResource(R.string.transfers_not_allowed)
                    else -> stringResource(if (record.sent) R.string.files_to_meta else R.string.files_from_meta, desk, size) + " \u00b7 " + whenText
                },
                style = DeskLinkType.paneMeta.copy(fontFeatureSettings = "tnum"), color = if (unavailable) t.red else t.textDim,
            )
        }
        // The pane can be put away: the list then has no file open, and a tap on a row opens one again.
        onClose?.let { close ->
            org.desklink.mobile.ui.compose.components.CircleIconButton(R.drawable.sym_close, stringResource(R.string.files_preview_close), close)
        }
        }
        // `.pages`: the --bg2 well, 16 dp radius, the pages 14 in from its edge.
        Box(Modifier.weight(1f).fillMaxWidth().clip(RoundedCornerShape(16.dp)).background(t.bg2), contentAlignment = Alignment.Center) {
            val bitmap = preview.bitmap
            var maximized by remember(record.id) { mutableStateOf(false) }
            var pdfFailed by remember(record.id, revision) { mutableStateOf(false) }
            when {
                kind == PreviewKind.PDF && !unavailable && !pdfFailed ->
                    {
                        PdfPagesView(Uri.parse(record.uri), record.name, onFailed = { pdfFailed = true }, onMaximizeOrClose = { maximized = true })
                        if (maximized) PdfFullscreenViewer(Uri.parse(record.uri), record.name, onClose = { maximized = false })
                    }
                preview.loading && kind.hasPicture -> Box(Modifier.fillMaxSize().shimmer())
                bitmap != null -> Image(bitmap.asImageBitmap(), contentDescription = record.name, contentScale = ContentScale.Fit, modifier = Modifier.fillMaxSize().padding(8.dp))
                else -> Icon(painterResource(if (preview.missing) R.drawable.sym_broken_image else iconFor(kind)), contentDescription = null, tint = kindGlyphTint(kind), modifier = Modifier.size(64.dp))
            }
        }
        @OptIn(ExperimentalLayoutApi::class)
        FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), itemVerticalAlignment = Alignment.CenterVertically) {
            if (!unavailable) {
                PaneButton(stringResource(R.string.files_preview_open), { actions.onOpen(record) }, kind = PaneButtonKind.INVERSE)
                PaneButton(stringResource(R.string.transfers_share), { actions.onShare(record) })
                PaneButton(stringResource(R.string.transfers_open_with), { actions.onOpenWith(record) }, kind = PaneButtonKind.TEXT)
            }
            PaneButton(stringResource(R.string.transfers_remove), { actions.onRemove(record) }, kind = PaneButtonKind.TEXT)
        }
    }
}
