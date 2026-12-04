/*
 * SPDX-License-Identifier: GPL-3.0-or-later
 */
package org.desklink.mobile.plugins.folders

import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.net.Uri
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.gestures.detectTransformGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import org.desklink.mobile.R
import org.desklink.mobile.ui.compose.screen.transfers.PdfPagesView

/** What the preview loaded: pixels, text, or nothing (the clean error state). */
internal sealed interface PreviewContent {
    data class Picture(val bitmap: Bitmap) : PreviewContent
    data class Words(val text: String, val cut: Boolean) : PreviewContent
    data object Failed : PreviewContent
}

internal const val TEXT_PREVIEW_LIMIT = 256 * 1024

/** A text file's first [TEXT_PREVIEW_LIMIT] bytes, and whether there was more. Null when it cannot be read. */
internal fun readText(open: () -> java.io.InputStream?): PreviewContent.Words? = runCatching {
    open()?.use { input ->
        val buffer = ByteArray(TEXT_PREVIEW_LIMIT + 1)
        var n = 0
        while (n < buffer.size) { val r = input.read(buffer, n, buffer.size - n); if (r < 0) break; n += r }
        PreviewContent.Words(String(buffer, 0, minOf(n, TEXT_PREVIEW_LIMIT), Charsets.UTF_8), n > TEXT_PREVIEW_LIMIT)
    }
}.getOrNull()

/** A full-screen preview of an image, PDF or text file, with Close and Open with; a file that cannot be read shows a plain message, never a blank. */
@Composable
internal fun BucketPreview(name: String, uri: Uri, plan: BucketOpen.Plan, onClose: () -> Unit, onOpenWith: () -> Unit) {
    val context = LocalContext.current
    var pdfFailed by remember(uri) { mutableStateOf(false) }
    Dialog(onClose, DialogProperties(usePlatformDefaultWidth = false, decorFitsSystemWindows = false)) {
        Box(Modifier.fillMaxSize().background(androidx.compose.ui.graphics.Color.Black).safeDrawingPadding()) {
            val content by produceState<PreviewContent?>(null, uri, plan) {
                value = when (plan) {
                    BucketOpen.Plan.PREVIEW_IMAGE -> withContext(Dispatchers.IO) { decode(context, uri)?.let { PreviewContent.Picture(it) } } ?: PreviewContent.Failed
                    BucketOpen.Plan.PREVIEW_TEXT -> withContext(Dispatchers.IO) { readText { context.contentResolver.openInputStream(uri) } } ?: PreviewContent.Failed
                    else -> null
                }
            }
            when {
                plan == BucketOpen.Plan.PREVIEW_PDF && !pdfFailed -> PdfPagesView(uri, name, onFailed = { pdfFailed = true }, onMaximizeOrClose = onClose, fullscreen = true)
                plan == BucketOpen.Plan.PREVIEW_PDF -> PreviewError(onOpenWith, onClose)
                content == null -> Column(Modifier.align(Alignment.Center), horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(12.dp)) {
                    CircularProgressIndicator()
                    Text(stringResource(R.string.bucket_preview_loading, name), color = androidx.compose.ui.graphics.Color.White)
                }
                content is PreviewContent.Failed -> PreviewError(onOpenWith, onClose)
                content is PreviewContent.Picture -> ZoomPicture((content as PreviewContent.Picture).bitmap, name)
                content is PreviewContent.Words -> Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(top = 56.dp, start = 16.dp, end = 16.dp, bottom = 16.dp)) {
                    Text((content as PreviewContent.Words).text, color = androidx.compose.ui.graphics.Color.White, style = MaterialTheme.typography.bodyMedium)
                }
            }
            if (plan != BucketOpen.Plan.PREVIEW_PDF) {
                Row(Modifier.align(Alignment.TopEnd).padding(4.dp)) {
                    TextButton(onClick = onOpenWith, modifier = Modifier.heightIn(min = 48.dp)) { Text(stringResource(R.string.bucket_open_with)) }
                    TextButton(onClick = onClose, modifier = Modifier.heightIn(min = 48.dp)) { Text(stringResource(R.string.bucket_preview_close)) }
                }
            }
        }
    }
}

@Composable
private fun BoxScopeCenter(content: @Composable () -> Unit) = Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) { content() }

@Composable
internal fun PreviewError(onOpenWith: () -> Unit, onClose: () -> Unit) = BoxScopeCenter {
    Column(Modifier.padding(32.dp), horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(12.dp)) {
        Text(
            stringResource(R.string.bucket_preview_failed), color = androidx.compose.ui.graphics.Color.White, textAlign = TextAlign.Center,
            modifier = Modifier.semantics { liveRegion = LiveRegionMode.Polite },
        )
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            TextButton(onClick = onOpenWith, modifier = Modifier.heightIn(min = 48.dp)) { Text(stringResource(R.string.bucket_open_with)) }
            TextButton(onClick = onClose, modifier = Modifier.heightIn(min = 48.dp)) { Text(stringResource(R.string.bucket_preview_close)) }
        }
    }
}

/** A picture you can pinch to zoom (1x to 6x) and drag; pinching back to 1x recentres it. */
@Composable
private fun ZoomPicture(bitmap: Bitmap, name: String) {
    var scale by remember(bitmap) { mutableFloatStateOf(1f) }
    var dx by remember(bitmap) { mutableFloatStateOf(0f) }
    var dy by remember(bitmap) { mutableFloatStateOf(0f) }
    Image(
        bitmap.asImageBitmap(), contentDescription = name, contentScale = ContentScale.Fit,
        modifier = Modifier.fillMaxSize()
            .pointerInput(bitmap) {
                detectTransformGestures { _, pan, zoom, _ ->
                    scale = (scale * zoom).coerceIn(1f, 6f)
                    if (scale == 1f) { dx = 0f; dy = 0f } else { dx += pan.x; dy += pan.y }
                }
            }
            .graphicsLayer(scaleX = scale, scaleY = scale, translationX = dx, translationY = dy),
    )
}

/** The picture at no more than 2048 px on its long side; null when it cannot be decoded. */
private fun decode(context: android.content.Context, uri: Uri): Bitmap? = runCatching {
    val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
    context.contentResolver.openInputStream(uri)?.use { BitmapFactory.decodeStream(it, null, bounds) }
    var sample = 1
    while (maxOf(bounds.outWidth, bounds.outHeight) / sample > 2048) sample *= 2
    val options = BitmapFactory.Options().apply { inSampleSize = sample }
    context.contentResolver.openInputStream(uri)?.use { BitmapFactory.decodeStream(it, null, options) }
}.getOrNull()
