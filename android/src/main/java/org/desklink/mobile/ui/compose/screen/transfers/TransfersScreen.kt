/*
 * SPDX-FileCopyrightText: 2026 DeskLink contributors
 *
 * SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only OR LicenseRef-KDE-Accepted-GPL
 */

package org.desklink.mobile.ui.compose.screen.transfers

import org.desklink.mobile.ui.compose.cardEdge
import org.desklink.mobile.ui.compose.screen.tabs.groupSurface
import org.desklink.mobile.ui.compose.DeskLinkShape
import org.desklink.mobile.ui.compose.itemMotion
import org.desklink.mobile.ui.compose.screenTopPadding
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
import androidx.compose.runtime.saveable.rememberSaveable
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
import org.desklink.mobile.ui.compose.components.rowTilesFit
import androidx.compose.animation.animateContentSize
import org.desklink.mobile.ui.compose.components.glass
import org.desklink.mobile.ui.compose.DeskLinkType
import org.desklink.mobile.ui.compose.tokens
import java.util.Calendar
import java.util.Date

/** The transfer running now, as the top card shows it. */
@Immutable
data class LiveTransfer(val name: String, val upload: Boolean, val progress: Float?, val label: String, val state: LiveState = LiveState.RUNNING) {
    companion object {
        /** Only a failed one is kept over a rotation: a running one is read again. */
        val FailedSaver = androidx.compose.runtime.saveable.listSaver<LiveTransfer?, Any>(
            save = { if (it == null) emptyList() else listOf(it.name, it.upload, it.label) },
            restore = { if (it.isEmpty()) null else LiveTransfer(it[0] as String, it[1] as Boolean, null, it[2] as String, LiveState.FAILED) },
        )
    }
}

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
    /** The chips are the caller's (the Files tab puts them above the Bucket row). */
    chips: Boolean = false,
    /** Rows of the first six items enter with a stagger (once per visit: the caller says it is the first composition). */
    animateIn: Boolean = false,
    /** The page's gap between blocks (24 on a phone). */
    gap: androidx.compose.ui.unit.Dp = org.desklink.mobile.ui.compose.components.pageGap(false),
    /** Cards in a grid instead of rows (the wide window with its preview pane closed). */
    grid: Boolean = false,
    /** What the search box holds: an empty list then says so in its words, not the chip's. */
    query: String = "",
) {
    if (records.isEmpty()) {
        if (live == null) item(key = "recent-empty") { Box(Modifier.padding(top = maxOf(gap, 24.dp))) { Empty(actions.onSendFiles) } }
        return
    }
    if (chips) item(key = "recent-chips") { FileChipsRow(filter, onFilter, Modifier.padding(horizontal = 16.dp, vertical = 4.dp)) }
    if (view.matching == 0) {
        item(key = "recent-none") {
            Text(
                if (query.isBlank()) stringResource(R.string.files_filter_none) else stringResource(R.string.files_search_none, query.trim()),
                style = DeskLinkType.body, color = tokens.textDim, modifier = itemMotion().padding(top = gap),
            )
        }
        return
    }
    var seen = 0
    view.groups.forEach { (day, items) ->
        val base = seen
        seen += items.size
        item(key = "day$day") {
            val context = LocalContext.current
            org.desklink.mobile.ui.compose.components.GroupLabel(dayLabel(context, day), itemMotion().padding(start = 4.dp), top = if (base == 0) gap else 14.dp)
        }
        if (grid) item(key = "grid$day") {
            @OptIn(androidx.compose.foundation.layout.ExperimentalLayoutApi::class)
            androidx.compose.foundation.layout.FlowRow(
                Modifier.padding(top = 6.dp),
                horizontalArrangement = Arrangement.spacedBy(12.dp), verticalArrangement = Arrangement.spacedBy(12.dp),
            ) {
                items.forEach { record -> FileGridCard(record, deskName, revision, actions, Modifier.width(200.dp)) }
            }
        } else itemsIndexed(items, key = { _, r -> r.id }) { i, record ->
            // One grouped surface per day: the first row rounds the top, the last the bottom.
            Box(itemMotion().padding(top = if (i == 0) 6.dp else 0.dp).groupSurface(i == 0, i == items.lastIndex)) {
                // Decided once, when the row first composes: a row scrolled back into view does not enter again.
                val enters = remember { animateIn }
                FileListRow(record, deskName, revision, actions, divider = i < items.lastIndex, selected = record.id == selectedId, index = base + i, animateIn = enters)
            }
        }
    }
    if (view.matching > limit && onShowAll != null) {
        item(key = "recent-more") {
            DeskTextButton(stringResource(R.string.files_show_all, view.matching), onShowAll)
        }
    }
}

/** How many recent transfers the Files tab lists before "Show all". */
const val RECENT_LIMIT = 12

/**
 * What is moving now, as one calm card above the list: a row per file ([TransferLine]). A failed one says so in words, with "Share
 * again" under them when this phone sent it.
 */
@Composable
fun LiveCard(live: LiveTransfer, onCancel: () -> Unit, modifier: Modifier = Modifier, onRetry: (() -> Unit)? = null, onDismiss: () -> Unit = {}, others: List<Pair<LiveTransfer, () -> Unit>> = emptyList()) {
    val t = tokens
    val still = org.desklink.mobile.ui.compose.LocalReducedMotion.current
    Column(
        modifier.fillMaxWidth().clip(DeskLinkShape.banner).background(t.surface).cardEdge(DeskLinkShape.banner)
            .then(if (still) Modifier else Modifier.animateContentSize()),
    ) {
        TransferLine(live, if (live.state == LiveState.FAILED) onDismiss else onCancel)
        if (live.state == LiveState.FAILED && onRetry != null) DeskTextButton(stringResource(R.string.files_live_retry), onRetry, Modifier.padding(start = if (rowTilesFit()) 50.dp else 0.dp, bottom = 4.dp))
        others.forEach { (l, cancel) ->
            org.desklink.mobile.ui.compose.components.Hairline(Modifier.padding(start = if (rowTilesFit()) 66.dp else 14.dp))
            TransferLine(l, cancel)
        }
    }
}

/**
 * One moving file, the same on Files and Home: an arrow for its direction, the name and the percent, a thin bar, one line of words and a
 * small cross ([onCancel]; null shows none). Held by a lost link it is grey; failed, the tile and the words are coral and there is no bar.
 * [merged] is false where the row itself is a button, which then takes the words as its own name.
 */
@Composable
fun TransferLine(live: LiveTransfer, onCancel: (() -> Unit)?, modifier: Modifier = Modifier, merged: Boolean = true) {
    val t = tokens
    val failed = live.state == LiveState.FAILED
    val paused = live.state == LiveState.PAUSED
    val percent = live.progress?.takeIf { !failed }?.let { "${(it * 100).toInt()}%" }
    // At a large font the name needs the whole line: the percent joins the words under the bar.
    val large = !rowTilesFit()
    Row(modifier.fillMaxWidth().heightIn(min = 64.dp).padding(start = 14.dp, end = if (onCancel == null) 16.dp else 4.dp, top = 10.dp, bottom = 10.dp), verticalAlignment = Alignment.CenterVertically) {
        Row(Modifier.weight(1f).then(if (merged) Modifier.semantics(mergeDescendants = true) {} else Modifier), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
            if (!large) IconTile(
                if (live.upload) R.drawable.sym_arrow_upward else R.drawable.sym_arrow_downward, size = 40.dp,
                container = if (failed) t.coralContainer else if (paused) t.fill else t.accentContainer,
                content = if (failed) t.coralText else if (paused) t.textDim else t.onAccentContainer,
            )
            Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(5.dp)) {
                Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    Text(live.name, Modifier.weight(1f), style = DeskLinkType.body.copy(fontWeight = FontWeight.Medium), color = t.text, maxLines = if (large) nameLines(live.name) else 1, overflow = TextOverflow.MiddleEllipsis)
                    if (percent != null && !large) Text(percent, style = DeskLinkType.metaSmall.merge(DeskLinkType.tabular), color = t.textDim, maxLines = 1)
                }
                if (!failed) {
                    if (live.progress == null) LinearProgressIndicator(Modifier.fillMaxWidth().height(4.dp).clip(RoundedCornerShape(2.dp)), color = if (paused) t.textFaint else t.accent, trackColor = t.fill, gapSize = 0.dp)
                    else DeskProgressBar(live.progress, Modifier.height(4.dp), color = if (paused) t.textFaint else t.accent, track = t.fill)
                }
                // The words are the transfer's own (speed and the way it travels, or why it waits), never cut.
                Text(listOfNotNull(percent.takeIf { large }, live.label.ifBlank { null }?.let { org.desklink.mobile.ui.compose.isolatedRun(it) }).joinToString(" · "), style = DeskLinkType.metaSmall.merge(DeskLinkType.tabular), color = if (failed) t.coralText else t.textDim)
            }
        }
        if (onCancel != null) IconButton(onClick = onCancel, modifier = Modifier.size(48.dp)) {
            Icon(painterResource(R.drawable.sym_close), contentDescription = stringResource(if (failed) R.string.files_live_dismiss_named else R.string.files_live_cancel_named, live.name), tint = t.textDim, modifier = Modifier.size(18.dp))
        }
    }
}

@Composable
private fun Empty(onSendFiles: () -> Unit) {
    EmptyState(R.drawable.sym_folder, stringResource(R.string.transfers_empty_title), stringResource(R.string.transfers_empty_body)) {
        PrimaryButton(stringResource(R.string.home_send_files), onSendFiles, icon = R.drawable.sym_upload_file)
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
    Row(Modifier.fillMaxWidth().screenTopPadding().heightIn(min = 56.dp).padding(horizontal = 4.dp), verticalAlignment = Alignment.CenterVertically) {
        IconButton(onClick = onBack, modifier = Modifier.size(48.dp)) {
            Icon(painterResource(R.drawable.sym_arrow_back), contentDescription = stringResource(R.string.navigate_up), tint = DeskLinkFixed.viewerFg)
        }
        Text(title, style = DeskLinkType.mono, color = DeskLinkFixed.viewerFg, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f))
    }
}

/** Full-screen images: swipe between them, pinch or double-tap to zoom. */
@Composable
fun ImageViewer(images: List<TransferRecord>, startId: String, onBack: () -> Unit) {
    org.desklink.mobile.ui.compose.components.DarkSystemBars()
    val pager = rememberPagerState(initialPage = images.indexOfFirst { it.id == startId }.coerceAtLeast(0)) { images.size }
    var zoomed by remember { mutableStateOf(false) }
    Box(Modifier.fillMaxSize().background(ViewerBg)) {
        HorizontalPager(pager, userScrollEnabled = !zoomed, modifier = Modifier.fillMaxSize(), key = { images[it].id }) { page ->
            ZoomableImage(images[page], onZoom = { if (page == pager.currentPage) zoomed = it })
        }
        ViewerHeader(images.getOrNull(pager.currentPage)?.name.orEmpty(), onBack)
    }
}

@Composable
private fun ZoomableImage(record: TransferRecord, onZoom: (Boolean) -> Unit) {
    val context = LocalContext.current
    var failed by remember(record.id) { mutableStateOf(false) }
    val bitmap by produceState<android.graphics.Bitmap?>(null, record.id) {
        value = withContext(Dispatchers.IO) { runCatching { Thumbnails.decodeSampled(context, Uri.parse(record.uri), 1600) }.getOrNull() }
        failed = value == null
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
        if (failed) Text(stringResource(R.string.att_err_unreadable), style = DeskLinkType.meta, color = DeskLinkFixed.viewerFg)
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
    // Where it was: a rotation carries on from there instead of starting the video again.
    var position by rememberSaveable(record.id) { mutableStateOf(0) }
    var view by remember { mutableStateOf<VideoView?>(null) }
    androidx.lifecycle.compose.LifecycleEventEffect(androidx.lifecycle.Lifecycle.Event.ON_PAUSE) { view?.let { if (it.currentPosition > 0) position = it.currentPosition } }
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
                    setOnPreparedListener { if (position > 0) seekTo(position); start(); controller.show() }
                    view = this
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
