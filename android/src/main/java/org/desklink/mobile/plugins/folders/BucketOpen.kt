/*
 * SPDX-License-Identifier: GPL-3.0-or-later
 */
package org.desklink.mobile.plugins.folders

import android.content.ActivityNotFoundException
import android.content.ClipData
import android.content.Context
import android.content.Intent
import android.net.Uri
import androidx.core.content.FileProvider
import org.desklink.mobile.plugins.share.PreviewKind
import org.desklink.mobile.plugins.share.previewKind
import java.io.File

/**
 * Opening a Bucket file. Why a tap used to do nothing: a file whose document is not on this device yet has no uri, and the tap
 * fell through to the item menu (Rename, Remove) with no word about it; and the chooser was given the tree's own document uri,
 * which another app may not be allowed to read. Now: no uri is said, a preview opens in the app, anything else goes out as a
 * FileProvider copy with a read grant, and every failure is a message.
 */
object BucketOpen {
    enum class Plan { NOT_SYNCED, PREVIEW_IMAGE, PREVIEW_PDF, PREVIEW_TEXT, EXTERNAL }

    /** What a tap (or "Open") does for a file of [kind]; [onDevice] is whether its document exists here. */
    fun plan(onDevice: Boolean, kind: PreviewKind): Plan = when {
        !onDevice -> Plan.NOT_SYNCED
        kind == PreviewKind.IMAGE -> Plan.PREVIEW_IMAGE
        kind == PreviewKind.PDF -> Plan.PREVIEW_PDF
        kind == PreviewKind.TEXT -> Plan.PREVIEW_TEXT
        else -> Plan.EXTERNAL
    }

    enum class Tap { TOGGLE, OPEN_FOLDER, RESOLVE, OPEN_FILE }

    /** What a tap on a tile does. A file always opens something (or says why it cannot): it never falls through to the menu. */
    fun tap(selecting: Boolean, dir: Boolean, conflict: Boolean): Tap = when {
        selecting -> Tap.TOGGLE
        dir -> Tap.OPEN_FOLDER
        conflict -> Tap.RESOLVE
        else -> Tap.OPEN_FILE
    }

    /** The platform's answer if it has one (and is not the catch-all), else this table, else the catch-all. Pure: unit tests have no MimeTypeMap. */
    fun mime(name: String, platform: String? = null): String =
        platform?.takeIf { it.isNotBlank() && it != OCTET } ?: TYPES[name.substringAfterLast('.', "").lowercase()] ?: OCTET

    const val OCTET = "application/octet-stream"

    private val TYPES = mapOf(
        "pdf" to "application/pdf", "txt" to "text/plain", "md" to "text/markdown", "csv" to "text/csv", "log" to "text/plain",
        "json" to "application/json", "xml" to "application/xml", "html" to "text/html", "htm" to "text/html",
        "jpg" to "image/jpeg", "jpeg" to "image/jpeg", "png" to "image/png", "gif" to "image/gif", "webp" to "image/webp",
        "heic" to "image/heic", "bmp" to "image/bmp", "avif" to "image/avif",
        "mp4" to "video/mp4", "mkv" to "video/x-matroska", "webm" to "video/webm", "mov" to "video/quicktime",
        "mp3" to "audio/mpeg", "ogg" to "audio/ogg", "opus" to "audio/opus", "flac" to "audio/flac", "wav" to "audio/wav", "m4a" to "audio/mp4",
        "doc" to "application/msword", "docx" to "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        "xls" to "application/vnd.ms-excel", "xlsx" to "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        "ppt" to "application/vnd.ms-powerpoint", "pptx" to "application/vnd.openxmlformats-officedocument.presentationml.presentation",
        "zip" to "application/zip", "epub" to "application/epub+zip", "apk" to "application/vnd.android.package-archive",
    )

    fun kind(name: String) = previewKind(null, name)

    /** The file name made safe as one path segment of the cache copy. */
    fun safeName(name: String): String = name.replace(Regex("[/\\\\\u0000]"), "_").trim().take(150).let { if (it.isEmpty() || it == "." || it == "..") "file" else it }

    /** A copy of [source] in the cache (shared through FileProvider with a read grant): what other apps are handed. Off the main thread. */
    fun stage(context: Context, source: Uri, name: String): Uri {
        val dir = File(context.cacheDir, "bucket-open").also { it.mkdirs() }
        sweep(dir)
        val file = File(File(dir, System.nanoTime().toString()).also { it.mkdirs() }, safeName(name))
        val input = requireNotNull(context.contentResolver.openInputStream(source)) { "The file could not be read" }
        input.use { i -> file.outputStream().use { o -> i.copyTo(o) } }
        return FileProvider.getUriForFile(context, context.packageName + ".fileprovider", file)
    }

    /** Copies older than ten minutes go (a viewer app may still hold a recent one open). */
    private fun sweep(dir: File) {
        val cutoff = System.currentTimeMillis() - 10 * 60_000
        dir.listFiles()?.filter { it.lastModified() < cutoff }?.forEach { it.deleteRecursively() }
    }

    /** The view intent for [uri]: [chooser] lists every app (Open with), else the default one. The read grant rides on the chooser too. */
    fun viewIntent(uri: Uri, mime: String, name: String, chooser: Boolean): Intent {
        val view = Intent(Intent.ACTION_VIEW).setDataAndType(uri, mime).addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
        view.clipData = ClipData.newRawUri(name, uri)
        if (!chooser) return view
        return Intent.createChooser(view, name).addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION).also { it.clipData = view.clipData }
    }

    enum class Started { OK, NO_APP }

    fun start(context: Context, intent: Intent): Started = try {
        context.startActivity(intent.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
        Started.OK
    } catch (_: ActivityNotFoundException) {
        Started.NO_APP
    }
}
