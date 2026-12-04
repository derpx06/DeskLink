/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.plugins.notes.att

import android.content.ClipData
import android.content.Context
import android.content.Intent
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.media.MediaDataSource
import android.media.MediaMetadataRetriever
import android.net.Uri
import android.util.LruCache
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.core.content.FileProvider
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import org.desklink.mobile.R
import org.desklink.mobile.plugins.notes.AttLimits
import java.io.File
import java.util.UUID

/** A blob as a seekable media source (a thumbnail frame, a voice note): decrypted a chunk at a time, nothing written out. */
class BlobDataSource(store: AttBlobStore, hash: String) : MediaDataSource() {
    private val reader = store.open(hash)

    @Synchronized override fun readAt(position: Long, buffer: ByteArray, offset: Int, size: Int): Int {
        if (position >= reader.length) return -1
        reader.seek(position)
        return reader.read(buffer, offset, size)
    }

    override fun getSize(): Long = reader.length

    @Synchronized override fun close() = reader.close()
}

/** Decrypted thumbnails: only ever in this in-memory LRU, never on disk. */
object AttThumbs {
    private const val BYTES = 24 * 1024 * 1024
    private val cache = object : LruCache<String, ImageBitmap>(BYTES) {
        override fun sizeOf(key: String, value: ImageBitmap) = value.width * value.height * 4
    }

    private fun key(hash: String, px: Int) = "$hash@$px"

    fun cached(hash: String, px: Int): ImageBitmap? = cache.get(key(hash, px))

    /** The decrypted picture (or a video's poster frame) scaled to [px] on its long side; null when it cannot be decoded. */
    suspend fun load(context: Context, hash: String, mime: String, px: Int): ImageBitmap? {
        cached(hash, px)?.let { return it }
        return withContext(Dispatchers.IO) {
            val store = Attachments.store(context)
            val bmp = runCatching {
                when (AttLimits.kind(mime)) {
                    AttLimits.Kind.IMAGE -> store.readAll(hash, (AttLimits.IMAGE_MAX_BYTES + 1).toInt())?.let { decode(it, px) }
                    AttLimits.Kind.VIDEO -> frame(store, hash, px)
                    else -> null
                }
            }.getOrNull()
            bmp?.asImageBitmap()?.also { cache.put(key(hash, px), it) }
        }
    }

    private fun decode(bytes: ByteArray, px: Int): Bitmap? {
        val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
        BitmapFactory.decodeByteArray(bytes, 0, bytes.size, bounds)
        if (bounds.outWidth <= 0) return null
        val o = BitmapFactory.Options().apply { inSampleSize = AttImages.sampleFor(bounds.outWidth, bounds.outHeight, px) }
        return BitmapFactory.decodeByteArray(bytes, 0, bytes.size, o)
    }

    private fun frame(store: AttBlobStore, hash: String, px: Int): Bitmap? {
        val r = MediaMetadataRetriever()
        val src = BlobDataSource(store, hash)
        return try {
            r.setDataSource(src)
            r.getFrameAtTime(0, MediaMetadataRetriever.OPTION_CLOSEST_SYNC)?.let {
                val (w, h) = AttImages.scaledSize(it.width, it.height, px)
                if (w == it.width) it else Bitmap.createScaledBitmap(it, w, h, true)
            }
        } finally {
            runCatching { r.release() }
            runCatching { src.close() }
        }
    }

    fun clear() = cache.evictAll()
}

/** Handing a blob to another app or a file: decrypted to a short-lived cache file (or straight to the target), swept after ten minutes. */
object AttExternal {
    private const val KEEP_MS = 10 * 60 * 1000L

    private fun dir(context: Context) = File(context.cacheDir, "notes-open").apply { mkdirs() }

    /** Removes decrypted copies older than [KEEP_MS]; the app start and every open call this. */
    fun sweep(context: Context, now: Long = System.currentTimeMillis()) {
        dir(context).listFiles()?.forEach { d -> if (now - d.lastModified() > KEEP_MS) d.deleteRecursively() }
    }

    private fun safe(name: String) = AttImport.cleanName(name).replace(Regex("[^\\p{L}\\p{N}._ -]"), "_").take(80)

    /** A `content:` uri for [hash] as [name], readable by the app that gets it (a copy made now). */
    fun uri(context: Context, hash: String, name: String): Uri {
        sweep(context)
        val folder = File(dir(context), UUID.randomUUID().toString()).apply { mkdirs() }
        val f = File(folder, safe(name))
        try {
            Attachments.store(context).open(hash).use { i -> f.outputStream().use { o -> i.copyTo(o) } }
        } catch (e: Throwable) {
            folder.deleteRecursively()
            throw e
        }
        return FileProvider.getUriForFile(context, "${context.packageName}.fileprovider", f)
    }

    /** Opens it in an app that can show it; false when none can. */
    fun open(context: Context, hash: String, name: String, mime: String): Boolean {
        val uri = runCatching { uri(context, hash, name) }.getOrNull() ?: return false
        val i = Intent(Intent.ACTION_VIEW).setDataAndType(uri, mime).addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_ACTIVITY_NEW_TASK)
        i.clipData = ClipData.newRawUri(name, uri)
        return runCatching { context.startActivity(i) }.isSuccess
    }

    fun share(context: Context, hash: String, name: String, mime: String): Boolean {
        val uri = runCatching { uri(context, hash, name) }.getOrNull() ?: return false
        val send = Intent(Intent.ACTION_SEND).setType(mime).putExtra(Intent.EXTRA_STREAM, uri).addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
        send.clipData = ClipData.newRawUri(name, uri)
        val chooser = Intent.createChooser(send, null).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
        return runCatching { context.startActivity(chooser) }.isSuccess
    }

    /** Writes the decrypted content to [target] (the system's "Save to" picker); false on any failure. */
    fun save(context: Context, hash: String, target: Uri): Boolean = runCatching {
        Attachments.store(context).open(hash).use { i -> context.contentResolver.openOutputStream(target)!!.use { o -> i.copyTo(o) } }
    }.isSuccess

    /** A fresh file the camera writes to; [done] deletes it. */
    fun cameraFile(context: Context): File = File(File(context.cacheDir, "notes-photo").apply { mkdirs() }, "Photo ${System.currentTimeMillis()}.jpg")

    fun cameraUri(context: Context, file: File): Uri = FileProvider.getUriForFile(context, "${context.packageName}.fileprovider", file)
}

/** The words for a refusal (never a silent drop): which limit was hit. */
object AttMessages {
    fun refusal(context: Context, r: AttImport.Result.Refused): String = context.getString(
        when {
            r.code == "unreadable" -> R.string.att_err_unreadable
            r.code == "toolarge" && r.scope == "pick" -> R.string.att_err_photo_pick
            r.code == "toolarge" && r.scope == "duration" -> R.string.att_err_audio
            r.code == "toolarge" -> when (r.kind) {
                AttLimits.Kind.IMAGE -> R.string.att_err_photo
                AttLimits.Kind.VIDEO -> R.string.att_err_video
                AttLimits.Kind.AUDIO -> R.string.att_err_audio
                else -> R.string.att_err_file
            }
            r.scope == "store" -> R.string.att_err_store_full
            r.scope == "meta" -> R.string.att_err_meta_full
            else -> R.string.att_err_note_full
        },
    )

    /** "12.3 MB" style size for captions. */
    fun size(context: Context, bytes: Long): String = android.text.format.Formatter.formatShortFileSize(context, bytes)

    /** "1:05" for a duration in ms. */
    fun duration(ms: Long): String {
        val s = ms / 1000
        return if (s >= 3600) "%d:%02d:%02d".format(s / 3600, s % 3600 / 60, s % 60) else "%d:%02d".format(s / 60, s % 60)
    }
}
