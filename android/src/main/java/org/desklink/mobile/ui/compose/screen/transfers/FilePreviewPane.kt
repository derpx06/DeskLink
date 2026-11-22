/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.ui.compose.screen.transfers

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
import androidx.compose.foundation.layout.statusBarsPadding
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
import org.desklink.mobile.ui.compose.DeskTextButton
import org.desklink.mobile.ui.compose.PrimaryButton
import org.desklink.mobile.ui.compose.components.EmptyState
import org.desklink.mobile.ui.compose.components.shimmer
import org.desklink.mobile.ui.compose.tokens

/** The detail pane of the Files tab on a wide window: the picked file large, what it is, and what can be done with it. */
@Composable
fun FilePreviewPane(record: TransferRecord?, deskName: String, revision: Int, actions: TransferActions, modifier: Modifier = Modifier) {
    val t = tokens
    if (record == null) {
        Box(modifier.fillMaxSize().background(t.bg).statusBarsPadding(), contentAlignment = Alignment.Center) {
            EmptyState(R.drawable.sym_folder, stringResource(R.string.files_select_title), stringResource(R.string.files_select_body))
        }
        return
    }
    val kind = previewKind(record.mime, record.name)
    val preview by rememberFilePreview(record, 1200, revision)
    val size = org.desklink.mobile.helpers.Sizes.iec(record.size)
    val desk = record.deviceName.ifBlank { deskName }
    val whenText = DateUtils.formatDateTime(LocalContext.current, record.time, DateUtils.FORMAT_SHOW_DATE or DateUtils.FORMAT_SHOW_TIME or DateUtils.FORMAT_ABBREV_MONTH)
    val unavailable = preview.missing || preview.notAllowed
    Column(modifier.fillMaxSize().background(t.bg).statusBarsPadding().padding(24.dp), verticalArrangement = Arrangement.spacedBy(16.dp)) {
        Box(Modifier.weight(1f).fillMaxWidth().clip(RoundedCornerShape(20.dp)).background(t.surface2), contentAlignment = Alignment.Center) {
            val bitmap = preview.bitmap
            var pdfFailed by remember(record.id, revision) { mutableStateOf(false) }
            when {
                kind == PreviewKind.PDF && !unavailable && !pdfFailed ->
                    PdfPagesView(Uri.parse(record.uri), record.name, onFailed = { pdfFailed = true })
                preview.loading && kind.hasPicture -> Box(Modifier.fillMaxSize().shimmer())
                bitmap != null -> Image(bitmap.asImageBitmap(), contentDescription = record.name, contentScale = ContentScale.Fit, modifier = Modifier.fillMaxSize().padding(8.dp))
                else -> Icon(painterResource(if (preview.missing) R.drawable.sym_broken_image else iconFor(kind)), contentDescription = null, tint = kindGlyphTint(kind), modifier = Modifier.size(64.dp))
            }
        }
        Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
            Text(record.name, fontSize = 22.sp, lineHeight = 28.sp, fontWeight = FontWeight.SemiBold, color = t.text, maxLines = 2, overflow = TextOverflow.MiddleEllipsis)
            Text(
                when {
                    preview.missing -> stringResource(R.string.transfers_missing)
                    preview.notAllowed -> stringResource(R.string.transfers_not_allowed)
                    else -> stringResource(if (record.sent) R.string.files_to_meta else R.string.files_from_meta, desk, size) + " · " + whenText
                },
                style = DeskLinkType.tabular, fontSize = 14.sp, lineHeight = 20.sp, color = if (unavailable) t.red else t.textDim,
            )
        }
        @OptIn(ExperimentalLayoutApi::class)
        FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
            if (!unavailable) {
                PrimaryButton(stringResource(R.string.files_preview_open), { actions.onOpen(record) }, height = 48.dp)
                DeskTextButton(stringResource(R.string.transfers_share), { actions.onShare(record) })
                DeskTextButton(stringResource(R.string.transfers_open_with), { actions.onOpenWith(record) })
            }
            DeskTextButton(stringResource(R.string.transfers_remove), { actions.onRemove(record) })
        }
    }
}
