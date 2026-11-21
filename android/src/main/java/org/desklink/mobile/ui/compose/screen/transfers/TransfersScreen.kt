/*
 * SPDX-FileCopyrightText: 2026 DeskLink contributors
 *
 * SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only OR LicenseRef-KDE-Accepted-GPL
 */

package org.desklink.mobile.ui.compose.screen.transfers

import org.desklink.mobile.ui.compose.DeskLinkFixed
import android.net.Uri
import android.text.format.DateFormat
import android.text.format.DateUtils
import android.widget.MediaController
import android.widget.VideoView
import androidx.annotation.DrawableRes
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.gestures.rememberTransformableState
import androidx.compose.foundation.gestures.transformable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.asPaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.navigationBars
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.GridItemSpan
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.items
import androidx.compose.foundation.pager.HorizontalPager
import androidx.compose.foundation.pager.rememberPagerState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.Icon
import androidx.compose.material3.TextButton
import androidx.compose.foundation.layout.heightIn
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.material3.IconButton
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.Immutable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.viewinterop.AndroidView
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import org.desklink.mobile.R
import org.desklink.mobile.plugins.share.PreviewKind
import org.desklink.mobile.plugins.share.TransferRecord
import org.desklink.mobile.plugins.share.hasPicture
import org.desklink.mobile.plugins.share.previewKind
import org.desklink.mobile.ui.compose.MonoFamily
import org.desklink.mobile.ui.compose.DeskTextButton
import org.desklink.mobile.ui.compose.PrimaryButton
import org.desklink.mobile.ui.compose.components.DeskCard
import org.desklink.mobile.ui.compose.components.DeskFilterChip
import org.desklink.mobile.ui.compose.components.DeskProgressBar
import org.desklink.mobile.ui.compose.components.EmptyState
import org.desklink.mobile.ui.compose.components.IconTile
import org.desklink.mobile.ui.compose.components.SectionHeader
import org.desklink.mobile.ui.compose.components.ScreenHeader
import org.desklink.mobile.ui.compose.components.shimmer
import org.desklink.mobile.ui.compose.tokens
import java.util.Calendar
import java.util.Date

/** The transfer running now, as the top card shows it. */
@Immutable
data class LiveTransfer(val name: String, val upload: Boolean, val progress: Float?, val label: String, val state: LiveState = LiveState.RUNNING)

/** Moving; held by a lost link (it continues by itself); or stopped for good (a failed send can be shared again). */
enum class LiveState { RUNNING, PAUSED, FAILED }

@androidx.compose.runtime.Stable
class TransferActions(
    val onBack: () -> Unit,
    val onSendFiles: () -> Unit,
    val onCancelLive: () -> Unit,
    val onOpen: (TransferRecord) -> Unit,
    val onShare: (TransferRecord) -> Unit,
    val onOpenWith: (TransferRecord) -> Unit,
    val onRemove: (TransferRecord) -> Unit,
)

/** "2.4 MB/s" from bytes per second. */
@Composable
fun speedLabel(bytesPerSecond: Long): String = stringResource(R.string.transfers_speed, org.desklink.mobile.helpers.Sizes.iec(bytesPerSecond))

/**
 * The file list, as items of the Files tab's column (the running transfer is the sticky [LiveCard] above it): the filter chips, then
 * everything sent and received in the last 30 days, newest first, by day as flat rows. At most [limit] are shown until [onShowAll].
 * Items carry their own 16 dp side padding, so rows and dividers can meet the screen's edges.
 */
fun androidx.compose.foundation.lazy.LazyListScope.recentTransfers(
    deskName: String,
    live: LiveTransfer?,
    records: List<TransferRecord>,
    revision: Int,
    actions: TransferActions,
    filter: FileFilter = FileFilter.ALL,
    onFilter: (FileFilter) -> Unit = {},
    /** [FilesView.of] for [records], [filter] and the limit: the caller keeps it between frames. */
    view: FilesView = FilesView.of(records, filter, RECENT_LIMIT),
    limit: Int = RECENT_LIMIT,
    onShowAll: (() -> Unit)? = null,
    /** The row shown in the detail pane of a wide window. */
    selectedId: String? = null,
) {
    if (records.isEmpty()) {
        if (live == null) item(key = "recent-empty") { Empty(actions.onSendFiles) }
        return
    }
    item(key = "recent-chips") { FilterChips(filter, onFilter) }
    if (view.matching == 0) {
        item(key = "recent-none") {
            Text(stringResource(R.string.files_filter_none), fontSize = 14.sp, color = tokens.textDim, modifier = Modifier.padding(horizontal = 16.dp, vertical = 12.dp))
        }
        return
    }
    view.groups.forEach { (day, items) ->
        item(key = "day$day") {
            val context = LocalContext.current
            SectionHeader(dayLabel(context, day), Modifier.padding(top = 12.dp))
        }
        itemsIndexed(items, key = { _, r -> r.id }) { i, record ->
            Box(Modifier.animateItem()) { FileRow(record, deskName, revision, actions, divider = i < items.lastIndex, selected = record.id == selectedId) }
        }
    }
    if (view.matching > limit && onShowAll != null) {
        item(key = "recent-more") {
            DeskTextButton(stringResource(R.string.files_show_all, view.matching), onShowAll, Modifier.padding(horizontal = 8.dp))
        }
    }
}

/** How many recent transfers the Files tab lists before "Show all". */
const val RECENT_LIMIT = 12

/** All / Images / Documents / Archives: one row that scrolls sideways at a large font, each chip 48 dp to touch. */
@Composable
private fun FilterChips(selected: FileFilter, onSelect: (FileFilter) -> Unit) {
    val label = stringResource(R.string.files_filters)
    Row(
        Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()).selectableGroup().semantics { contentDescription = label }.padding(horizontal = 16.dp, vertical = 4.dp),
        horizontalArrangement = Arrangement.spacedBy(4.dp),
    ) {
        FileFilter.entries.forEach { f -> DeskFilterChip(stringResource(f.label), f == selected, { onSelect(f) }) }
    }
}

/**
 * The transfer running now: a slim card that stays above the list (a 64 dp row with a thin progress line under the words and
 * Cancel at the end). Above [org.desklink.mobile.ui.compose.TextScale.LARGE] the name may take two lines, so the card grows
 * rather than clips.
 */
@Composable
fun LiveCard(live: LiveTransfer, onCancel: () -> Unit, modifier: Modifier = Modifier, onRetry: (() -> Unit)? = null, onDismiss: () -> Unit = {}) {
    val t = tokens
    val large = LocalDensity.current.fontScale > org.desklink.mobile.ui.compose.TextScale.LARGE
    val failed = live.state == LiveState.FAILED
    Column(
        modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 4.dp).clip(RoundedCornerShape(16.dp)).background(if (failed) t.coralContainer else t.surface2)
            .semantics(mergeDescendants = true) {},
    ) {
        Row(Modifier.heightIn(min = 64.dp).padding(start = 16.dp, end = 4.dp, top = 8.dp), verticalAlignment = Alignment.CenterVertically) {
            Column(Modifier.weight(1f)) {
                Text(live.name, fontSize = 14.sp, lineHeight = 20.sp, fontWeight = FontWeight.Medium, maxLines = if (large) nameLines(live.name) else 1, overflow = TextOverflow.MiddleEllipsis, color = if (failed) t.coralText else t.text)
                // The words are the transfer's own: percent, speed and the lane ("fast, over Wi-Fi", "over the secure link", ...), never cut.
                Text(live.label, fontSize = 12.sp, lineHeight = 16.sp, color = if (failed) t.text else t.textDim, style = org.desklink.mobile.ui.compose.DeskLinkType.tabular)
            }
            if (failed) {
                if (onRetry != null) DeskTextButton(stringResource(R.string.files_live_retry), onRetry)
                DeskTextButton(stringResource(R.string.files_live_dismiss), onDismiss)
            } else {
                DeskTextButton(stringResource(R.string.cancel), onCancel)
            }
        }
        if (!failed) Box(Modifier.fillMaxWidth().padding(start = 16.dp, end = 16.dp, bottom = 10.dp)) {
            when {
                // Held by a lost link: a still bar at where it stopped, not a moving one.
                live.state == LiveState.PAUSED -> DeskProgressBar(live.progress ?: 0f, Modifier.height(4.dp), track = t.fill)
                live.progress == null -> LinearProgressIndicator(Modifier.fillMaxWidth().height(4.dp).clip(RoundedCornerShape(2.dp)), color = t.accent, trackColor = t.fill, gapSize = 0.dp)
                else -> DeskProgressBar(live.progress, Modifier.height(4.dp), track = t.fill)
            }
        } else Spacer(Modifier.height(6.dp))
    }
}

@Composable
private fun Empty(onSendFiles: () -> Unit) {
    EmptyState(R.drawable.sym_folder, stringResource(R.string.transfers_empty_title), stringResource(R.string.transfers_empty_body)) {
        PrimaryButton(stringResource(R.string.home_send_files), onSendFiles, icon = R.drawable.sym_upload_file)
    }
}

/**
 * One file as a flat 56 dp row: a 40 dp lead (the picture once decoded, else a monochrome type glyph), its name, "From
 * manas-82xf · 212 KB" (To, when it was sent), and the overflow menu. The row speaks as one stop; the menu is its own.
 */
@OptIn(ExperimentalFoundationApi::class)
@Composable
private fun FileRow(record: TransferRecord, deskName: String, revision: Int, actions: TransferActions, divider: Boolean, selected: Boolean = false) {
    val t = tokens
    val context = LocalContext.current
    val sizePx = with(LocalDensity.current) { 80.dp.roundToPx() }
    val preview by rememberFilePreview(record, sizePx, revision)
    var menu by remember { mutableStateOf(false) }
    val size = org.desklink.mobile.helpers.Sizes.iec(record.size)
    val time = DateFormat.getTimeFormat(context).format(Date(record.time))
    val desk = record.deviceName.ifBlank { deskName }
    val description = stringResource(if (record.sent) R.string.transfers_item_sent else R.string.transfers_item_received, record.name, size, desk, time) +
        when {
            preview.missing -> ". " + stringResource(R.string.transfers_missing)
            preview.notAllowed -> ". " + stringResource(R.string.transfers_not_allowed)
            else -> ""
        }
    val moreLabel = stringResource(R.string.transfers_more, record.name)
    val kind = previewKind(record.mime, record.name)
    // At a large font the words need the width: the lead and the gaps shrink so a long name wraps less.
    val large = LocalDensity.current.fontScale > org.desklink.mobile.ui.compose.TextScale.LARGE
    val lead = 40.dp
    Column(Modifier.fillMaxWidth()) {
        Row(
            Modifier
                .fillMaxWidth()
                .background(if (selected) t.surface2 else Color.Transparent)
                .combinedClickable(role = Role.Button, onLongClick = { menu = true }, onLongClickLabel = moreLabel) { if (preview.missing || preview.notAllowed) menu = true else actions.onOpen(record) }
                .semantics(mergeDescendants = true) { contentDescription = description }
                .heightIn(min = 56.dp)
                .padding(start = 16.dp, top = 8.dp, bottom = 8.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(if (large) 12.dp else 16.dp),
        ) {
            Box(Modifier.size(lead), contentAlignment = Alignment.Center) {
                val bitmap = preview.bitmap
                when {
                    preview.loading && kind.hasPicture -> Box(Modifier.fillMaxSize().clip(RoundedCornerShape(8.dp)).shimmer())
                    preview.missing -> Icon(painterResource(R.drawable.sym_broken_image), contentDescription = null, tint = t.textDim, modifier = Modifier.size(24.dp))
                    bitmap != null -> Image(bitmap.asImageBitmap(), contentDescription = null, contentScale = ContentScale.Crop, modifier = Modifier.fillMaxSize().clip(RoundedCornerShape(8.dp)))
                    else -> Icon(painterResource(iconFor(kind)), contentDescription = null, tint = t.textDim, modifier = Modifier.size(24.dp))
                }
            }
            Column(Modifier.weight(1f)) {
                // The middle goes: a name's start and its extension are what tell files apart.
                Text(record.name, fontSize = 16.sp, lineHeight = 22.sp, fontWeight = FontWeight.Medium, maxLines = nameLines(record.name), overflow = TextOverflow.MiddleEllipsis)
                Text(
                    if (preview.missing) stringResource(R.string.transfers_missing)
                    else if (preview.notAllowed) stringResource(R.string.transfers_not_allowed)
                    else stringResource(if (record.sent) R.string.files_to_meta else R.string.files_from_meta, desk, size),
                    fontSize = 14.sp, lineHeight = 20.sp, style = org.desklink.mobile.ui.compose.DeskLinkType.tabular,
                    color = if (preview.missing) t.red else t.textDim,
                )
            }
            Box {
                IconButton(onClick = { menu = true }, modifier = Modifier.size(48.dp)) {
                    Icon(painterResource(R.drawable.sym_more_vert), contentDescription = moreLabel, tint = t.textDim)
                }
                DropdownMenu(expanded = menu, onDismissRequest = { menu = false }) {
                    if (!preview.missing && !preview.notAllowed) {
                        DropdownMenuItem(text = { Text(stringResource(R.string.transfers_share)) }, onClick = { menu = false; actions.onShare(record) })
                        DropdownMenuItem(text = { Text(stringResource(R.string.transfers_open_with)) }, onClick = { menu = false; actions.onOpenWith(record) })
                    }
                    DropdownMenuItem(text = { Text(stringResource(R.string.transfers_remove)) }, onClick = { menu = false; actions.onRemove(record) })
                }
            }
        }
        if (divider) androidx.compose.material3.HorizontalDivider(Modifier.padding(start = 16.dp + lead + (if (large) 12.dp else 16.dp), end = 16.dp), thickness = 1.dp, color = t.hairline)
    }
}

@DrawableRes
fun iconFor(kind: PreviewKind): Int = when (kind) {
    PreviewKind.IMAGE -> R.drawable.sym_image
    PreviewKind.VIDEO -> R.drawable.sym_movie
    PreviewKind.AUDIO -> R.drawable.sym_music_note
    PreviewKind.PDF -> R.drawable.sym_picture_as_pdf
    PreviewKind.TEXT -> R.drawable.sym_description
    PreviewKind.ARCHIVE -> R.drawable.sym_folder_zip
    PreviewKind.OTHER -> R.drawable.sym_draft
}

private fun dayLabel(context: android.content.Context, day: Long): String {
    val today = dayStart(System.currentTimeMillis())
    return when (day) {
        today -> context.getString(R.string.transfers_today)
        today - DateUtils.DAY_IN_MILLIS -> context.getString(R.string.transfers_yesterday)
        else -> DateUtils.formatDateTime(context, day, DateUtils.FORMAT_SHOW_WEEKDAY or DateUtils.FORMAT_SHOW_DATE or DateUtils.FORMAT_ABBREV_ALL)
    }
}

// ---- viewers ----------------------------------------------------------------------------------------------

private val ViewerBg = DeskLinkFixed.viewerBg

@Composable
private fun ViewerHeader(title: String, onBack: () -> Unit) {
    Row(Modifier.fillMaxWidth().statusBarsPadding().heightIn(min = 56.dp).padding(horizontal = 4.dp), verticalAlignment = Alignment.CenterVertically) {
        IconButton(onClick = onBack, modifier = Modifier.size(48.dp)) {
            Icon(painterResource(R.drawable.sym_arrow_back), contentDescription = stringResource(R.string.navigate_up), tint = Color.White)
        }
        Text(title, fontFamily = MonoFamily, fontSize = 14.sp, color = Color.White, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f))
    }
}

/** Full-screen images: swipe between them, pinch or double-tap to zoom. */
@Composable
fun ImageViewer(images: List<TransferRecord>, startId: String, onBack: () -> Unit) {
    org.desklink.mobile.ui.compose.components.DarkSystemBars()
    val pager = rememberPagerState(initialPage = images.indexOfFirst { it.id == startId }.coerceAtLeast(0)) { images.size }
    var zoomed by remember { mutableStateOf(false) }
    Box(Modifier.fillMaxSize().background(ViewerBg)) {
        HorizontalPager(pager, userScrollEnabled = !zoomed, modifier = Modifier.fillMaxSize()) { page ->
            ZoomableImage(images[page], onZoom = { if (page == pager.currentPage) zoomed = it })
        }
        ViewerHeader(images.getOrNull(pager.currentPage)?.name.orEmpty(), onBack)
    }
}

@Composable
private fun ZoomableImage(record: TransferRecord, onZoom: (Boolean) -> Unit) {
    val context = LocalContext.current
    val bitmap by produceState<android.graphics.Bitmap?>(null, record.id) {
        value = withContext(Dispatchers.IO) { runCatching { Thumbnails.decodeSampled(context, Uri.parse(record.uri), 1600) }.getOrNull() }
    }
    var scale by remember { mutableFloatStateOf(1f) }
    var offset by remember { mutableStateOf(Offset.Zero) }
    val state = rememberTransformableState { zoom, pan, _ ->
        scale = (scale * zoom).coerceIn(1f, 6f)
        offset = if (scale > 1f) offset + pan * scale else Offset.Zero
        onZoom(scale > 1f)
    }
    Box(
        Modifier
            .fillMaxSize()
            .pointerInput(Unit) {
                detectTapGestures(onDoubleTap = {
                    scale = if (scale > 1f) 1f else 2.5f
                    offset = Offset.Zero
                    onZoom(scale > 1f)
                })
            }
            .transformable(state, canPan = { scale > 1f }),
        contentAlignment = Alignment.Center,
    ) {
        bitmap?.let {
            Image(
                it.asImageBitmap(),
                contentDescription = record.name,
                contentScale = ContentScale.Fit,
                modifier = Modifier.fillMaxSize().graphicsLayer {
                    scaleX = scale; scaleY = scale
                    translationX = offset.x; translationY = offset.y
                },
            )
        } ?: Box(Modifier.size(64.dp).clearAndSetSemantics { })
    }
}

/** A video in the platform's own player view, with its standard controls. */
@Composable
fun VideoViewer(record: TransferRecord, onBack: () -> Unit) {
    org.desklink.mobile.ui.compose.components.DarkSystemBars()
    Box(Modifier.fillMaxSize().background(ViewerBg)) {
        AndroidView(
            modifier = Modifier.align(Alignment.Center).fillMaxWidth(),
            factory = { context ->
                VideoView(context).apply {
                    contentDescription = record.name
                    val controller = MediaController(context)
                    controller.setAnchorView(this)
                    setMediaController(controller)
                    setVideoURI(Uri.parse(record.uri))
                    setOnPreparedListener { start(); controller.show() }
                }
            },
            onRelease = { it.stopPlayback() },
        )
        Column {
            ViewerHeader(record.name, onBack)
            Spacer(Modifier.width(0.dp))
        }
    }
}
