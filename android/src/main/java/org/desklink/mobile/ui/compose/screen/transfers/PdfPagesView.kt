/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.ui.compose.screen.transfers

import android.content.Context
import android.graphics.Bitmap
import android.graphics.Color as AndroidColor
import android.graphics.pdf.PdfRenderer
import android.net.Uri
import android.os.ParcelFileDescriptor
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.wrapContentHeight
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.clickable
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.error
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardType
import kotlinx.coroutines.launch
import kotlin.math.roundToInt
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext
import org.desklink.mobile.R
import org.desklink.mobile.ui.compose.DeskLinkType
import org.desklink.mobile.ui.compose.DeskLinkFixed
import androidx.compose.ui.graphics.graphicsLayer
import org.desklink.mobile.ui.compose.components.shimmer
import org.desklink.mobile.ui.compose.tokens

/**
 * One open PDF. [PdfRenderer] allows a single page open at a time and is not thread-safe, so every
 * read goes through [lock]; pages are drawn on white at the width asked for and cached by number.
 */
internal interface PdfSource {
    val pageCount: Int
    val firstRatio: Float
    suspend fun page(index: Int, widthPx: Int): Bitmap?
    fun close()
}

/** Tests replace the opener: Robolectric has no PDF engine. */
internal var pdfOpenerForTest: ((Uri) -> PdfSource?)? = null

private class PdfDoc(private val fd: ParcelFileDescriptor, private val renderer: PdfRenderer) : PdfSource {
    private val lock = Mutex()
    override val pageCount: Int = renderer.pageCount
    override val firstRatio: Float = runCatching { renderer.openPage(0).use { it.width.toFloat() / it.height.coerceAtLeast(1) } }.getOrDefault(0.7071f)
    private val cache = object : android.util.LruCache<String, Bitmap>(((Runtime.getRuntime().maxMemory() / 1024) / 8).toInt()) {
        override fun sizeOf(key: String, value: Bitmap) = value.byteCount / 1024
    }

    /** Width over height of page [index], from the page's own size. */
    suspend fun ratio(index: Int): Float = lock.withLock {
        withContext(Dispatchers.IO) { renderer.openPage(index).use { it.width.toFloat() / it.height.coerceAtLeast(1) } }
    }

    override suspend fun page(index: Int, widthPx: Int): Bitmap? {
        val key = "$index|$widthPx"
        cache.get(key)?.let { return it }
        return lock.withLock {
            withContext(Dispatchers.IO) {
                cache.get(key)?.let { return@withContext it }
                runCatching {
                    renderer.openPage(index).use { page ->
                        val w = widthPx.coerceIn(1, 1100)
                        val h = (w.toLong() * page.height / page.width.coerceAtLeast(1)).toInt().coerceIn(1, 6000)
                        Bitmap.createBitmap(w, h, Bitmap.Config.ARGB_8888).also {
                            it.eraseColor(AndroidColor.WHITE)
                            page.render(it, null, null, PdfRenderer.Page.RENDER_MODE_FOR_DISPLAY)
                            cache.put(key, it)
                        }
                    }
                }.getOrNull()
            }
        }
    }

    override fun close() {
        runCatching { renderer.close() }
        runCatching { fd.close() }
    }

    companion object {
        /** Null when the file is not a readable PDF (damaged, or locked with a password). */
        fun open(context: Context, uri: Uri): PdfDoc? = runCatching {
            val fd = context.contentResolver.openFileDescriptor(uri, "r") ?: return null
            try {
                PdfDoc(fd, PdfRenderer(fd)).takeIf { it.pageCount > 0 }.also { if (it == null) fd.close() }
            } catch (e: Exception) {
                runCatching { fd.close() }
                null
            }
        }.getOrNull()
    }
}

/**
 * A scrolling, page-by-page PDF: every page at the pane's width on a paper sheet, rendered as it
 * comes into view, with the current page and the count in a small pill. [onFailed] is called when
 * the file cannot be read as a PDF, so the caller can fall back to the first-page picture.
 */
@Composable
fun PdfPagesView(
    uri: Uri, contentDescription: String, onFailed: () -> Unit, modifier: Modifier = Modifier,
    /** Pane: shows a Maximize button. Full screen: shows Close ([fullscreen] = true) instead. */
    onMaximizeOrClose: (() -> Unit)? = null, fullscreen: Boolean = false,
) {
    val context = LocalContext.current
    val t = tokens
    val doc by produceState<PdfSource?>(null, uri) {
        val opened = withContext(Dispatchers.IO) { pdfOpenerForTest?.invoke(uri) ?: PdfDoc.open(context, uri) }
        value = opened
        if (opened == null) onFailed()
    }
    // The document this effect was made for is the one it closes: reading `doc` in onDispose would close the *next* one.
    val d = doc
    DisposableEffect(d) { onDispose { d?.close() } }
    if (d == null) {
        Box(modifier.fillMaxSize().shimmer())
        return
    }
    // A new document starts at its top: a list state kept from the last file would open the first page scrolled.
    val state = remember(d) { androidx.compose.foundation.lazy.LazyListState() }
    var current by remember(d) { mutableStateOf(1) }
    LaunchedEffect(state, d) {
        androidx.compose.runtime.snapshotFlow { state.firstVisibleItemIndex }.collect { current = it + 1 }
    }
    val scope = androidx.compose.runtime.rememberCoroutineScope()
    var jumpOpen by remember(d) { mutableStateOf(false) }
    val reducedMotion = org.desklink.mobile.ui.compose.components.rememberReducedMotion()
    val goTo: (Int) -> Unit = { index ->
        scope.launch { if (reducedMotion) state.scrollToItem(index) else state.animateScrollToItem(index) }
    }
    val pageJumpLabel = stringResource(R.string.pdf_page_jump)
    val pageJumpInvalid = stringResource(R.string.pdf_page_invalid, d.pageCount)
    BoxWithConstraints(modifier.fillMaxSize()) {
        val density = LocalDensity.current
        val sheetWidth = (maxWidth - 28.dp).coerceAtLeast(1.dp)
        val widthPx = with(density) { sheetWidth.roundToPx() }
        LazyColumn(
            state = state,
            modifier = Modifier.fillMaxSize(),
            verticalArrangement = Arrangement.spacedBy(12.dp),
            contentPadding = androidx.compose.foundation.layout.PaddingValues(start = 14.dp, end = 14.dp, top = 12.dp, bottom = 12.dp),
        ) {
            items((0 until d.pageCount).toList(), key = { it }) { index ->
                val bitmap by produceState<Bitmap?>(null, d, index, widthPx) { value = d.page(index, widthPx) }
                // The sheet takes its shape from the rendered page; until then the first page's ratio keeps the scroll stable.
                val ratio = bitmap?.let { it.width.toFloat() / it.height } ?: d.firstRatio
                Box(
                    Modifier.fillMaxWidth().aspectRatio(ratio.coerceIn(0.2f, 5f))
                        .shadow(2.dp, RoundedCornerShape(4.dp))
                        .clip(RoundedCornerShape(4.dp))
                        .background(DeskLinkFixed.paper),
                ) {
                    // A page fades in when it has rendered (a cached one is already there: no fade).
                    val reduced = org.desklink.mobile.ui.compose.components.rememberReducedMotion()
                    val fade by androidx.compose.animation.core.animateFloatAsState(if (bitmap != null) 1f else 0f, androidx.compose.animation.core.tween(if (reduced) 0 else 220), label = "page-fade")
                    bitmap?.let {
                        Image(it.asImageBitmap(), contentDescription = if (index == 0) contentDescription else null, contentScale = ContentScale.FillBounds, modifier = Modifier.fillMaxSize().graphicsLayer { alpha = fade })
                    }
                }
            }
        }
        if (d.pageCount > 1) {
            Column(Modifier.align(Alignment.BottomCenter).padding(bottom = 6.dp), horizontalAlignment = Alignment.CenterHorizontally) {
                if (jumpOpen) PageJumpPanel(current.coerceAtMost(d.pageCount), d.pageCount, goTo)
                Text(
                    stringResource(R.string.pdf_page_of, current.coerceAtMost(d.pageCount), d.pageCount),
                    style = DeskLinkType.pagePill, color = androidx.compose.ui.graphics.Color.White,
                    modifier = Modifier.heightIn(min = 48.dp).wrapContentHeight(Alignment.CenterVertically)
                        .semantics { this.contentDescription = pageJumpLabel; role = Role.Button }
                        .clip(RoundedCornerShape(50)).clickable { jumpOpen = !jumpOpen }
                        .background(DeskLinkFixed.pill).border(1.dp, DeskLinkFixed.pillEdge, RoundedCornerShape(50)).padding(horizontal = 14.dp, vertical = 6.dp),
                )
            }
        }
        if (onMaximizeOrClose != null) {
            val label = stringResource(if (fullscreen) R.string.pdf_close_viewer else R.string.pdf_maximize)
            Box(
                Modifier.align(Alignment.TopEnd).padding(10.dp).size(48.dp).clip(CircleShape).background(DeskLinkFixed.pill).border(1.dp, DeskLinkFixed.pillEdge, CircleShape)
                    .clickable(role = Role.Button, onClick = onMaximizeOrClose).semantics { this.contentDescription = label },
                contentAlignment = Alignment.Center,
            ) {
                androidx.compose.material3.Icon(
                    painterResource(if (fullscreen) R.drawable.sym_close else R.drawable.ic_stroke_fullscreen), null, tint = androidx.compose.ui.graphics.Color.White, modifier = Modifier.size(22.dp),
                )
            }
        }
    }
}

/** What the page-jump control accepts: whole pages 1..N, nothing else. Pure, so it is tested without a screen. */
internal object PageJump {
    /** The 0-based page for typed [text] (digits only, 1..[count]), or null when it is not one. */
    fun parse(text: String, count: Int): Int? {
        val n = text.trim().toIntOrNull() ?: return null
        return if (n in 1..count) n - 1 else null
    }

    /** [page] (1-based) moved by [delta], kept inside 1..[count]. */
    fun step(page: Int, delta: Int, count: Int): Int = (page + delta).coerceIn(1, count) - 1
}

/** Number field with Go, previous / next, and a scrubber, over the page pill. */
@Composable
private fun PageJumpPanel(current: Int, count: Int, goTo: (Int) -> Unit) {
    val pageJumpLabel = stringResource(R.string.pdf_page_jump)
    val pageJumpInvalid = stringResource(R.string.pdf_page_invalid, count)
    var text by remember { mutableStateOf("") }
    var bad by remember { mutableStateOf(false) }
    val submit = { PageJump.parse(text, count)?.let { goTo(it); bad = false; text = "" } ?: run { bad = true } }
    Column(
        Modifier.padding(bottom = 6.dp).widthIn(max = 340.dp).clip(RoundedCornerShape(20.dp)).background(DeskLinkFixed.pill).border(1.dp, DeskLinkFixed.pillEdge, RoundedCornerShape(20.dp)).padding(12.dp),
        verticalArrangement = Arrangement.spacedBy(6.dp),
    ) {
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            JumpButton(R.drawable.sym_expand_less, stringResource(R.string.pdf_page_previous)) { goTo(PageJump.step(current, -1, count)) }
            JumpButton(R.drawable.sym_expand_more, stringResource(R.string.pdf_page_next)) { goTo(PageJump.step(current, 1, count)) }
            val white = androidx.compose.ui.graphics.Color.White
            BasicTextField(
                text, { text = it.filter(Char::isDigit).take(6); bad = false },
                modifier = Modifier.weight(1f).heightIn(min = 48.dp).wrapContentHeight(Alignment.CenterVertically)
                    .border(1.dp, if (bad) tokens.red else DeskLinkFixed.pillEdge, RoundedCornerShape(12.dp)).padding(horizontal = 12.dp)
                    .semantics { if (bad) error(pageJumpInvalid) },
                singleLine = true, textStyle = DeskLinkType.pagePill.copy(color = white), cursorBrush = SolidColor(white),
                keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Number, imeAction = ImeAction.Go),
                keyboardActions = KeyboardActions(onGo = { submit() }),
                decorationBox = { inner -> if (text.isEmpty()) Text("1\u2013$count", style = DeskLinkType.pagePill, color = white.copy(alpha = 0.6f)); inner() },
            )
            Text(
                stringResource(R.string.pdf_page_go), style = DeskLinkType.pagePill, color = white,
                modifier = Modifier.heightIn(min = 48.dp).wrapContentHeight(Alignment.CenterVertically).clip(RoundedCornerShape(50)).clickable(role = Role.Button) { submit() }.padding(horizontal = 12.dp),
            )
        }
        androidx.compose.material3.Slider(
            value = current.toFloat(), onValueChange = { goTo(it.roundToInt().coerceIn(1, count) - 1) }, valueRange = 1f..count.toFloat(), steps = 0,
            modifier = Modifier.semantics { contentDescription = pageJumpLabel },
        )
    }
}

@Composable
private fun JumpButton(icon: Int, label: String, onClick: () -> Unit) {
    Box(Modifier.size(48.dp).clip(CircleShape).clickable(role = Role.Button, onClick = onClick).semantics { this.contentDescription = label }, contentAlignment = Alignment.Center) {
        androidx.compose.material3.Icon(painterResource(icon), null, tint = androidx.compose.ui.graphics.Color.White, modifier = Modifier.size(22.dp))
    }
}

/**
 * The full-screen viewer: a dark window over the app, the same lazily rendered pages, a close button, the page-jump control.
 * It opens with a scale and fade from the pane (a fade alone with reduced motion).
 */
@Composable
fun PdfFullscreenViewer(uri: Uri, name: String, onClose: () -> Unit) {
    val reduced = org.desklink.mobile.ui.compose.components.rememberReducedMotion()
    var shown by remember { mutableStateOf(false) }
    LaunchedEffect(Unit) { shown = true }
    androidx.compose.ui.window.Dialog(onClose, androidx.compose.ui.window.DialogProperties(usePlatformDefaultWidth = false, decorFitsSystemWindows = false)) {
        androidx.compose.animation.AnimatedVisibility(
            shown,
            enter = androidx.compose.animation.fadeIn(androidx.compose.animation.core.tween(if (reduced) 90 else 220)) +
                (if (reduced) androidx.compose.animation.EnterTransition.None else androidx.compose.animation.scaleIn(androidx.compose.animation.core.tween(260), initialScale = 0.9f)),
        ) {
            Box(Modifier.fillMaxSize().background(DeskLinkFixed.termBg).safeDrawingPadding().semantics { contentDescription = name }) {
                PdfPagesView(uri, name, onFailed = onClose, onMaximizeOrClose = onClose, fullscreen = true)
            }
        }
    }
}
