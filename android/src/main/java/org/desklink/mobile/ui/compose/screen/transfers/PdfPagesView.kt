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
private class PdfDoc(private val fd: ParcelFileDescriptor, private val renderer: PdfRenderer) {
    private val lock = Mutex()
    val pageCount: Int = renderer.pageCount
    val firstRatio: Float = runCatching { renderer.openPage(0).use { it.width.toFloat() / it.height.coerceAtLeast(1) } }.getOrDefault(0.7071f)
    private val cache = object : android.util.LruCache<String, Bitmap>(((Runtime.getRuntime().maxMemory() / 1024) / 8).toInt()) {
        override fun sizeOf(key: String, value: Bitmap) = value.byteCount / 1024
    }

    /** Width over height of page [index], from the page's own size. */
    suspend fun ratio(index: Int): Float = lock.withLock {
        withContext(Dispatchers.IO) { renderer.openPage(index).use { it.width.toFloat() / it.height.coerceAtLeast(1) } }
    }

    suspend fun page(index: Int, widthPx: Int): Bitmap? {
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

    fun close() {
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
fun PdfPagesView(uri: Uri, contentDescription: String, onFailed: () -> Unit, modifier: Modifier = Modifier) {
    val context = LocalContext.current
    val t = tokens
    val doc by produceState<PdfDoc?>(null, uri) {
        val opened = withContext(Dispatchers.IO) { PdfDoc.open(context, uri) }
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
            Text(
                stringResource(R.string.pdf_page_of, current.coerceAtMost(d.pageCount), d.pageCount),
                style = DeskLinkType.pagePill, color = androidx.compose.ui.graphics.Color.White,
                modifier = Modifier.align(Alignment.BottomCenter).padding(bottom = 6.dp)
                    .clip(RoundedCornerShape(50)).background(DeskLinkFixed.pill).border(1.dp, DeskLinkFixed.pillEdge, RoundedCornerShape(50)).padding(horizontal = 14.dp, vertical = 6.dp),
            )
        }
    }
}
