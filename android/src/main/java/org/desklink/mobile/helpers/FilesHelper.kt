/*
 * SPDX-FileCopyrightText: 2014 Albert Vaca Cintora <albertvaka@gmail.com>
 *
 * SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only OR LicenseRef-KDE-Accepted-GPL
*/
package org.desklink.mobile.helpers

import android.annotation.SuppressLint
import android.content.Context
import android.net.Uri
import android.provider.DocumentsContract
import android.provider.MediaStore
import android.provider.OpenableColumns
import android.util.Log
import android.webkit.MimeTypeMap
import androidx.annotation.WorkerThread
import androidx.documentfile.provider.DocumentFile
import org.apache.commons.io.FilenameUtils
import org.desklink.mobile.NetworkPacket
import java.io.File
import java.nio.charset.StandardCharsets

object FilesHelper {
    private const val LOG_TAG: String = "SendFileActivity"

    @JvmStatic
    fun getMimeTypeFromFile(file: String?): String {
        val mime = MimeTypeMap.getSingleton().getMimeTypeFromExtension(FilenameUtils.getExtension(file))
        return mime ?: "*/*"
    }

    @JvmStatic
    fun findValidNonExistingFileName(folder: DocumentFile, filename: String): String {
        var filename = filename.trimEnd('.')
        if (filename.isEmpty()) {
            filename = "bad_name_file"
        }
        val existingNames = folder.listFiles().mapNotNull { it.name }.toHashSet()
        var validFilename: String
        val baseName = File(filename).nameWithoutExtension
        val ext = File(filename).extension
        var num = 0

        do {
            val suffix = if (num == 0) "" else " (${num + 1})" // the second file is "(2)", as on the computer
            validFilename = if (ext.isEmpty()) {
                buildValidFatFilename("$baseName$suffix")
            } else {
                buildValidFatFilename("$baseName$suffix.$ext")
            }
            num++
        } while (validFilename in existingNames)

        return validFilename
    }

    /*
        Source https://android.googlesource.com/platform/frameworks/base/+/refs/heads/main/core/java/android/os/FileUtils.java
     */
    private fun buildValidFatFilename(name: String?): String {
        val res = StringBuilder(name!!.length)

        for (c in name) {
            if (isValidFatFilenameChar(c)) {
                res.append(c)
            } else {
                res.append('_')
            }
        }
        // Even though vfat allows 255 UCS-2 chars, we might eventually write to
        // ext4 through a FUSE layer, so use that limit.
        trimFilename(res, 255)
        return res.toString()
    }

    private fun isValidFatFilenameChar(c: Char): Boolean {
        if (c.code in 0x00..0x1f || c.code == 0x7F) {
            return false
        }
        return when (c) {
            '"', '*', '/', ':', '<', '>', '?', '\\', '|' -> false
            else -> true
        }
    }

    private fun trimFilename(res: StringBuilder, maxBytes: Int) {
        var maxBytes = maxBytes
        var raw = res.toString().toByteArray(StandardCharsets.UTF_8)
        if (raw.size > maxBytes) {
            maxBytes -= 3
            while (raw.size > maxBytes) {
                res.deleteCharAt(res.length / 2)
                raw = res.toString().toByteArray(StandardCharsets.UTF_8)
            }
            res.insert(res.length / 2, "...")
        }
    }

    private fun getOpenFileCount(): Int? = File("/proc/self/fd").listFiles()?.size

    fun logOpenFileCount() {
        Log.e("DeskLink/FileCount", "" + getOpenFileCount())
    }

    /**
     * Creates a network packet from the given URI
     */
    @JvmStatic
    @WorkerThread
    fun uriToNetworkPacket(context: Context, uri: Uri, type: String?): NetworkPacket? {
        var inputStream: java.io.InputStream? = null
        try {
            val contentResolver = context.contentResolver
            // A file: path inside this app's private storage is never read for sending (the pairing key lives there).
            if (uri.scheme == "file" && org.desklink.mobile.plugins.share.ShareUris.isInsideAppData(context, File(uri.path.orEmpty()))) {
                Log.w(LOG_TAG, "Refused a file inside the app's own storage")
                return null
            }
            inputStream = contentResolver.openInputStream(uri)

            val packet = NetworkPacket(type!!)

            val sizeDefault = -1L

            // file:// is a non media uri, so we cannot query the ContentProvider
            fun fileSchemeExtract(): Triple<String?, Long, Long?> {
                val path = uri.path
                if (path != null) {
                    val mFile = File(path)

                    val filename = mFile.name
                    val size = mFile.length()
                    val lastModified = mFile.lastModified()
                    return Triple(filename, size, lastModified)
                }
                else {
                    Log.e(LOG_TAG, "Received bad file URI, path was null")
                    return Triple(null, sizeDefault, null)
                }
            }

            fun contentResolverExtract(): Triple<String?, Long, Long?> {
                // Since we used Intent.CATEGORY_OPENABLE, these two columns are the only ones we are guaranteed to have: https://developer.android.com/reference/android/provider/OpenableColumns
                val proj = arrayOf(OpenableColumns.SIZE, OpenableColumns.DISPLAY_NAME)

                // A file saved a moment ago can be missing from the provider's answer (null cursor, measured on a Xiaomi
                // MediaStore right after insert): asked again shortly after, it is there. Without a name the share failed.
                for (attempt in 0 until 3) {
                    try {
                        contentResolver.query(uri, proj, null, null, null)?.use { cursor ->
                            if (cursor.moveToFirst()) {
                                val nameColumnIndex = cursor.getColumnIndexOrThrow(OpenableColumns.DISPLAY_NAME)
                                val sizeColumnIndex = cursor.getColumnIndexOrThrow(OpenableColumns.SIZE)
                                val filename = cursor.getString(nameColumnIndex)
                                // The size can be unknown (for instance, a file that is not local to the device).
                                val size = if (!cursor.isNull(sizeColumnIndex)) cursor.getLong(sizeColumnIndex) else sizeDefault
                                if (filename != null) return Triple(filename, size, getLastModifiedTime(context, uri))
                            }
                        }
                    }
                    catch (e: Exception) {
                        Log.e(LOG_TAG, "Problem getting file information (${e.javaClass.simpleName}), attempt ${attempt + 1}")
                    }
                    Thread.sleep(150L * (attempt + 1))
                }
                // Still nothing: a name from the address and the size from the open file, so the file is sent, not refused.
                val size = runCatching { contentResolver.openAssetFileDescriptor(uri, "r")?.use { it.length } }.getOrNull() ?: sizeDefault
                val name = uri.lastPathSegment?.substringAfterLast('/')?.takeIf { it.isNotBlank() } ?: "file"
                Log.w(LOG_TAG, "No file information from the provider; sending under the name from its address")
                return Triple(name, size, getLastModifiedTime(context, uri))
            }

            val (filename, size, lastModified) = when (uri.scheme) {
                "file" -> fileSchemeExtract()
                else -> contentResolverExtract()
            }

            if (filename != null) {
                packet["filename"] = filename
            }
            else {
                // It would be very surprising if this happens
                Log.e(LOG_TAG, "Unable to read filename")
            }

            if (lastModified != null) {
                packet["lastModified"] = lastModified
            }
            else {
                // This would not be too surprising, and probably means we need to improve FilesHelper.getLastModifiedTime
                Log.w(LOG_TAG, "Unable to read file last modified time")
            }

            packet.payload = NetworkPacket.Payload(inputStream, size).also {
                // Sent in place, block by block, never copied first (and re-read after a lost link).
                // Opened now, while this screen's permission to read the file is alive: a send that takes a while must not ask again.
                it.source = org.desklink.mobile.webrtc.UriFileSource(context, uri).also { source -> source.hold() }
            }

            return packet
        }
        catch (e: Exception) {
            Log.e(LOG_TAG, "Exception creating network packet (${e.javaClass.simpleName})")
            runCatching { inputStream?.close() } // opened above, never handed to a packet
            return null
        }
    }

    /**
     * By hook or by crook, get the last modified time of the passed content:// URI
     *
     * This is a challenge because different content sources have different columns defined, and
     * I don't know how to tell what the source of the content is.
     *
     * Therefore, my brilliant solution is to just try everything until something works.
     *
     * Will return null if nothing worked.
     *
     * @return Time last modified in milliseconds or null
     */
    fun getLastModifiedTime(context: Context, uri: Uri): Long? =
        // A date is never worth a file: a provider that throws here must not stop the send.
        runCatching { readLastModifiedTime(context, uri) }.getOrNull()

    private fun readLastModifiedTime(context: Context, uri: Uri): Long? {
        context.contentResolver.query(uri, null, null, null, null).use { cursor ->
            if (cursor != null && cursor.moveToFirst()) {
                val allColumns = cursor.columnNames

                // MediaStore.MediaColumns.DATE_MODIFIED resolves to "date_modified"
                // I see this column defined in case we used the Gallery app to select the file to transfer
                // This can occur both for devices running Storage Access Framework (SAF) if we select the Gallery to provide the file to transfer, as well as for older devices by doing the same
                val mediaDataModifiedColumnIndex = cursor.getColumnIndex(MediaStore.MediaColumns.DATE_MODIFIED)

                // DocumentsContract.Document.COLUMN_LAST_MODIFIED resolves to "last_modified"
                // I see this column defined when, on a device using SAF we select a file using the file browser
                // According to https://developer.android.com/reference/kotlin/android/provider/DocumentsContract all "document providers" must provide certain columns.
                // Do we actually have a DocumentProvider here?
                // I do not think this code path will ever happen for a non-media file is selected on an API < KitKat device, since those will be delivered as a file:// URI and handled accordingly.
                // Therefore, it is safe to ignore the warning that this field requires API 19
                @SuppressLint("InlinedApi") val documentLastModifiedColumnIndex = cursor.getColumnIndex(DocumentsContract.Document.COLUMN_LAST_MODIFIED)

                // If we have an image, it may be the case that MediaStore.MediaColumns.DATE_MODIFIED catches the modification date, but if not, here is another column we can look for.
                // This should be checked *after* DATE_MODIFIED since I think that column might give better information
                val imageDateTakenColumnIndex = cursor.getColumnIndex(MediaStore.Images.ImageColumns.DATE_TAKEN)

                // Report whether the captured timestamp is in milliseconds or seconds
                // The truthy-ness of this value for each different type of column is known from either experimentation or the docs (when docs exist...)
                val (properColumnIndex: Int, milliseconds: Boolean) = when {
                    mediaDataModifiedColumnIndex >= 0 -> Pair(mediaDataModifiedColumnIndex, false)
                    documentLastModifiedColumnIndex >= 0 -> Pair(documentLastModifiedColumnIndex, true)
                    imageDateTakenColumnIndex >= 0 -> Pair(imageDateTakenColumnIndex, true)
                    else -> {
                        // Nothing worked :(
                        Log.w("SendFileActivity", "Unable to get file modification time. Available columns were: ${allColumns.contentToString()}")
                        return null
                    }
                }

                val lastModifiedTime: Long? = if (!cursor.isNull(properColumnIndex)) cursor.getLong(properColumnIndex) else null

                return if (!milliseconds) lastModifiedTime?.times(1000) else lastModifiedTime
            }
        }
        return null
    }
}
