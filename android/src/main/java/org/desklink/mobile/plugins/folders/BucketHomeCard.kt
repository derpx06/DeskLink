/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.plugins.folders

import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import org.desklink.mobile.R
import org.desklink.mobile.plugins.share.TransferRecord
import org.desklink.mobile.plugins.share.previewKind
import org.desklink.mobile.ui.compose.screen.transfers.iconFor
import org.desklink.mobile.ui.compose.screen.transfers.rememberFilePreview
import org.desklink.mobile.ui.compose.IconHues
import org.desklink.mobile.ui.compose.components.ListRow
import org.desklink.mobile.ui.compose.components.glass
import org.desklink.mobile.ui.compose.pressScale
import org.desklink.mobile.ui.compose.hueTint
import org.desklink.mobile.ui.compose.tokens

/**
 * Home's Bucket row: a list row with the bucket's state (or its size) and a progress line while it syncs, the last items as previews
 * under it. Shown only once the Bucket is set up and has something to say; the Bucket shortcut starts it. Local-first: no computer needed.
 */
@Composable
fun BucketHomeCard(deviceId: String, desk: String, onOpen: () -> Unit, modifier: Modifier = Modifier) {
    val t = tokens
    val context = LocalContext.current
    val views by BucketEngine.views.collectAsState()
    val view = views[deviceId]
    val on = view?.treeUri != null && view.phase != Phase.ASKING
    val items = androidx.compose.runtime.remember(view?.items) { org.desklink.mobile.ui.compose.screen.transfers.recentBucketFiles(view?.items.orEmpty(), 3) }
    val summary = view?.summary
    if (!on || (items.isEmpty() && summary == null)) return
    val tint = t.hueTint(IconHues.bucket)
    val title = stringResource(R.string.bucket_title)
    val meta = if (summary != null) BucketActivity.summaryText(context, summary, view.userPaused, desk) else org.desklink.mobile.helpers.Sizes.iec(view!!.bytes)
    // The same row as Files' Bucket: glass, 24 dp radius, 58 dp art tile, "Bucket" 15/700 and one dim line, a chevron.
    Column(modifier.fillMaxWidth().pressScale().glass(RoundedCornerShape(24.dp)).clip(RoundedCornerShape(24.dp)).clickable(role = Role.Button, onClick = onOpen).padding(14.dp)) {
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(14.dp)) {
            org.desklink.mobile.ui.compose.components.IconTile(R.drawable.sym_inventory, size = 58.dp, radius = 16.dp, container = tint.tile, content = tint.glyph)
            Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                Text(title, style = org.desklink.mobile.ui.compose.DeskLinkType.rowTitle.copy(fontSize = 15.sp, fontWeight = androidx.compose.ui.text.font.FontWeight.Bold))
                Text(meta, style = org.desklink.mobile.ui.compose.DeskLinkType.tabSub, color = t.textDim)
            }
            Icon(painterResource(R.drawable.sym_chevron_right), contentDescription = null, tint = t.textFaint, modifier = Modifier.size(16.dp))
        }
        summary?.let {
            androidx.compose.material3.LinearProgressIndicator(
                { it.fraction }, Modifier.fillMaxWidth().padding(top = 12.dp).height(3.dp),
                color = t.accent, trackColor = t.fill, drawStopIndicator = {}, gapSize = 0.dp,
            )
        }
    }
}

/**
 * A strip of small previews (a picture once decoded, else a type glyph) with the name under each: [count] slots, so the tiles keep
 * one size however few items there are. Not touchable on its own: the row it sits in opens the Bucket.
 */
@Composable
fun BucketPreviewStrip(deviceId: String, desk: String, items: List<BucketItem>, count: Int, modifier: Modifier = Modifier) {
    if (items.isEmpty()) return
    val t = tokens
    val sizePx = with(LocalDensity.current) { 96.dp.roundToPx() }
    Row(modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        items.take(count).forEach { item ->
            Column(Modifier.weight(1f).widthIn(max = 96.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                Box(Modifier.fillMaxWidth().height(72.dp).clip(RoundedCornerShape(12.dp)).background(t.surface2), contentAlignment = Alignment.Center) {
                    val uri = item.uri
                    val bitmap = uri?.let {
                        val preview by rememberFilePreview(TransferRecord(it.toString() + item.mtime, deviceId, desk, item.name, item.size, false, item.mtime, it.toString(), null), sizePx)
                        preview.bitmap
                    }
                    if (bitmap != null) {
                        Image(bitmap.asImageBitmap(), contentDescription = null, contentScale = ContentScale.Crop, modifier = Modifier.fillMaxSize())
                    } else {
                        Icon(painterResource(iconFor(previewKind(null, item.name))), contentDescription = null, tint = t.textDim, modifier = Modifier.size(26.dp))
                    }
                }
                Text(item.name, style = org.desklink.mobile.ui.compose.DeskLinkType.metaSmall, maxLines = 1, overflow = TextOverflow.MiddleEllipsis, color = t.textDim)
            }
        }
        // Empty slots keep the tiles one size: a lone item is not squeezed to the width of its name.
        repeat(count - items.take(count).size) { androidx.compose.foundation.layout.Spacer(Modifier.weight(1f).widthIn(max = 96.dp)) }
    }
}
