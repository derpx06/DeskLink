/*
 * SPDX-FileCopyrightText: 2026 DeskLink contributors
 *
 * SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only OR LicenseRef-KDE-Accepted-GPL
 */

package org.desklink.mobile.ui.compose.screen.transfers

import androidx.compose.ui.graphics.compositeOver
import org.desklink.mobile.ui.compose.isHighContrast
import android.content.Context
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.media.MediaMetadataRetriever
import android.net.Uri
import android.os.Build
import android.provider.DocumentsContract
import android.util.LruCache
import android.util.Size
import androidx.compose.runtime.Composable
import androidx.compose.runtime.State
import androidx.compose.runtime.produceState
import androidx.compose.ui.platform.LocalContext
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import org.desklink.mobile.plugins.share.PreviewKind
import org.desklink.mobile.plugins.share.TransferRecord
import org.desklink.mobile.plugins.share.hasPicture
import org.desklink.mobile.plugins.share.previewKind
import kotlinx.coroutines.sync.withPermit
import java.io.File

/** What a history card shows; [loading] until the first read finishes. */
data class FilePreview(
    val loading: Boolean = true,
    /** The file can no longer be opened (moved, deleted, or its permission ended). */
    val missing: Boolean = false,
    /** Still there, but the app that shared it gave only a passing permission: nothing to show or open from here. */
    val notAllowed: Boolean = false,
    val bitmap: Bitmap? = null,
    val durationMs: Long? = null,
)

/**
 * Thumbnails and video poster frames, decoded off the main thread and cached by uri, size and
 * modification time (a file replaced under the same name gets a new picture).
 */
object Thumbnails {
    private val cache = object : LruCache<String, FilePreview>((Runtime.getRuntime().maxMemory() / 1024 / 16).toInt()) {
        override fun sizeOf(key: String, value: FilePreview) = (value.bitmap?.byteCount ?: 0) / 1024 + 1
    }

    /** At most three decodes at once: a long history must not start one IO job per row. */
    private val decodes = kotlinx.coroutines.sync.Semaphore(3)

    suspend fun load(context: Context, record: TransferRecord, sizePx: Int): FilePreview {
        // A hit costs no file descriptor: the key needs only what the record already holds (a replaced file has a new size or time).
        val key = "${record.uri}|${record.size}|${record.time}|$sizePx"
        cache.get(key)?.let { return it }
        return decodes.withPermit {
            withContext(Dispatchers.IO) {
                cache.get(key)?.let { return@withContext it }
                val uri = Uri.parse(record.uri)
                when (access(context, uri)) {
                    Access.GONE -> return@withContext FilePreview(loading = false, missing = true)
                    // A file that was SENT went out fine: only its source's passing grant ended, so its row says "To <desk>", not a red error.
                    Access.NOT_ALLOWED -> return@withContext FilePreview(loading = false, notAllowed = !record.sent)
                    Access.OPEN -> {}
                }
                val kind = previewKind(record.mime, record.name)
                val preview = runCatching {
                    when (kind) {
                        PreviewKind.IMAGE -> FilePreview(loading = false, bitmap = thumbnail(context, uri, sizePx) ?: decodeSampled(context, uri, sizePx))
                        PreviewKind.VIDEO -> video(context, uri, sizePx)
                        PreviewKind.PDF -> FilePreview(loading = false, bitmap = thumbnail(context, uri, sizePx) ?: pdfPage(context, uri, sizePx))
                        else -> FilePreview(loading = false)
                    }
                }.getOrDefault(FilePreview(loading = false))
                // A failed decode (a provider not ready) is not remembered: the next bind tries again.
                if (preview.bitmap != null || !kind.hasPicture) cache.put(key, preview)
                preview
            }
        }
    }

    enum class Access { OPEN, GONE, NOT_ALLOWED }

    /** A refused read is not a missing file: a share's permission ends while the file stays where it was. */
    fun access(context: Context, uri: Uri): Access =
        if (uri.scheme == "file") {
            if (File(uri.path.orEmpty()).isFile) Access.OPEN else Access.GONE
        } else {
            access { context.contentResolver.openFileDescriptor(uri, "r")?.use { true } ?: false }
        }

    fun access(open: () -> Boolean): Access = try {
        if (open()) Access.OPEN else Access.GONE
    } catch (_: SecurityException) {
        Access.NOT_ALLOWED
    } catch (_: Exception) {
        Access.GONE
    }

    private fun modified(context: Context, uri: Uri, fallback: Long): Long =
        if (uri.scheme == "file") File(uri.path.orEmpty()).lastModified()
        else runCatching {
            context.contentResolver.query(uri, arrayOf(DocumentsContract.Document.COLUMN_LAST_MODIFIED), null, null, null)?.use { c ->
                if (c.moveToFirst() && !c.isNull(0)) c.getLong(0) else null
            }
        }.getOrNull() ?: fallback

    /** The provider's own thumbnail (MediaStore, documents) on Android 10+. */
    private fun thumbnail(context: Context, uri: Uri, sizePx: Int): Bitmap? =
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q && uri.scheme == "content") {
            runCatching { context.contentResolver.loadThumbnail(uri, Size(sizePx, sizePx), null) }.getOrNull()
        } else {
            null
        }

    /** 64 MB in memory: a very long screenshot decoded at full size was more than a canvas may draw. */
    private const val MAX_PIXELS = 16_000_000L

    /** Decodes upright (EXIF) at the smallest power-of-two scale still at least [sizePx] on the short side, within [MAX_PIXELS]. */
    fun decodeSampled(context: Context, uri: Uri, sizePx: Int): Bitmap? {
        val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
        context.contentResolver.openInputStream(uri)?.use { BitmapFactory.decodeStream(it, null, bounds) }
        if (bounds.outWidth <= 0 || bounds.outHeight <= 0) return null
        var sample = 1
        while (minOf(bounds.outWidth, bounds.outHeight) / (sample * 2) >= sizePx ||
            bounds.outWidth.toLong() * bounds.outHeight / (sample.toLong() * sample) > MAX_PIXELS
        ) sample *= 2
        val options = BitmapFactory.Options().apply { inSampleSize = sample }
        val bitmap = context.contentResolver.openInputStream(uri)?.use { BitmapFactory.decodeStream(it, null, options) } ?: return null
        val turned = runCatching {
            context.contentResolver.openInputStream(uri)?.use {
                val orientation = android.media.ExifInterface(it).getAttributeInt(android.media.ExifInterface.TAG_ORIENTATION, 1)
                org.desklink.mobile.plugins.notes.att.AttImages.orientationDegrees(orientation)
            }
        }.getOrNull() ?: 0
        if (turned == 0) return bitmap
        return Bitmap.createBitmap(bitmap, 0, 0, bitmap.width, bitmap.height, android.graphics.Matrix().apply { postRotate(turned.toFloat()) }, true)
    }

    /** A PDF's first page on white, at most [sizePx] wide (and never more than twice as tall). */
    private fun pdfPage(context: Context, uri: Uri, sizePx: Int): Bitmap? = context.contentResolver.openFileDescriptor(uri, "r")?.use { fd ->
        android.graphics.pdf.PdfRenderer(fd).use { renderer ->
            if (renderer.pageCount == 0) return null
            renderer.openPage(0).use { page ->
                val width = sizePx.coerceIn(1, 1024)
                val height = (width.toLong() * page.height / page.width.coerceAtLeast(1)).toInt().coerceIn(1, width * 2)
                Bitmap.createBitmap(width, height, Bitmap.Config.ARGB_8888).also { bitmap ->
                    bitmap.eraseColor(android.graphics.Color.WHITE)
                    page.render(bitmap, null, null, android.graphics.pdf.PdfRenderer.Page.RENDER_MODE_FOR_DISPLAY)
                }
            }
        }
    }

    private fun video(context: Context, uri: Uri, sizePx: Int): FilePreview {
        val retriever = MediaMetadataRetriever()
        return try {
            retriever.setDataSource(context, uri)
            val duration = retriever.extractMetadata(MediaMetadataRetriever.METADATA_KEY_DURATION)?.toLongOrNull()
            val frame = thumbnail(context, uri, sizePx) ?: if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O_MR1) {
                retriever.getScaledFrameAtTime(1_000_000, MediaMetadataRetriever.OPTION_CLOSEST_SYNC, sizePx * 2, sizePx * 2)
            } else {
                retriever.getFrameAtTime(1_000_000)
            }
            FilePreview(loading = false, bitmap = frame, durationMs = duration)
        } finally {
            runCatching { retriever.release() }
        }
    }
}

@Composable
fun rememberFilePreview(record: TransferRecord, sizePx: Int, revision: Int = 0): State<FilePreview> {
    val context = LocalContext.current
    return produceState(FilePreview(), record.id, sizePx, revision) { value = Thumbnails.load(context, record, sizePx) }
}

/** The type's badge text for a file with no picture: "BIN", "PDF", "ZIP"; empty when the name has no usable extension. */
fun extensionBadge(name: String): String {
    val ext = name.substringAfterLast('.', "")
    return if (ext.isEmpty() || ext.length > 4 || ext.any { !it.isLetterOrDigit() }) "" else ext.uppercase()
}

/** One neutral tile for every kind of file; the kind shows in the glyph (see [kindGlyphTint]) and the caption. */
@Composable
fun kindColors(kind: PreviewKind): Pair<androidx.compose.ui.graphics.Color, androidx.compose.ui.graphics.Color> {
    val t = org.desklink.mobile.ui.compose.tokens
    return t.fill to kindGlyphTint(kind)
}

/** The glyph's hue for a kind: the feature hues (3:1 on the card, tested), nothing louder. */
@Composable
fun kindGlyphTint(kind: PreviewKind): androidx.compose.ui.graphics.Color {
    val t = org.desklink.mobile.ui.compose.tokens
    if (t.isHighContrast) return t.text
    return when (kind) {
        PreviewKind.IMAGE -> t.hue.leaf
        PreviewKind.VIDEO -> t.hue.violet
        PreviewKind.AUDIO -> t.hue.teal
        PreviewKind.PDF -> t.hue.rose
        PreviewKind.TEXT -> t.hue.sky
        PreviewKind.ARCHIVE -> t.hue.sand
        PreviewKind.OTHER -> t.textDim
    }
}

/** The tile behind a list row's glyph: a breath of the glyph's own colour over the card. */
internal fun kindTile(ink: androidx.compose.ui.graphics.Color, card: androidx.compose.ui.graphics.Color, dark: Boolean): androidx.compose.ui.graphics.Color =
    ink.copy(alpha = if (dark) 0.16f else 0.10f).compositeOver(card)
