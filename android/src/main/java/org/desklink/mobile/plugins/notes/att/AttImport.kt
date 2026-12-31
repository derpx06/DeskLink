/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.plugins.notes.att

import org.desklink.mobile.plugins.notes.AttLimits
import org.desklink.mobile.plugins.notes.NoteMeta
import org.desklink.mobile.plugins.notes.takeCodePoints
import java.io.ByteArrayInputStream
import java.io.InputStream

/** What the person picked: a name, a MIME type, the size when the provider knows it, and a way to read it (again). */
class Picked(val name: String, val mime: String, val size: Long?, val durationMs: Long? = null, val open: () -> InputStream)

/** A photo re-encoded for the note: scaled to [AttLimits.PHOTO_MAX_EDGE_PX], EXIF and location gone. */
class ProcessedImage(val bytes: ByteArray, val mime: String)

fun interface ImageProcessor {
    /** The re-encoded photo, or null when [mime] is not one this processes or the picture cannot be decoded (it is then kept as it is). */
    fun process(mime: String, open: () -> InputStream): ProcessedImage?

    /** True for a type that may carry metadata: when [process] cannot re-encode it the picture is refused, not kept as it came. */
    fun mustReencode(mime: String): Boolean = false
}

/**
 * Turns a pick into a stored blob and a manifest entry, enforcing every limit of notes-att-v1 section 6 with an explicit
 * refusal (never a silent truncate). Pure over a store, the note's current meta and an [ImageProcessor].
 */
object AttImport {
    sealed interface Result {
        /** [warn]: the store is at 80 % or more; [fresh]: the blob was new (it is unreferenced until the caller saves [meta]). */
        data class Added(val hash: String, val entry: Map<String, Any?>, val meta: NoteMeta, val warn: Boolean, val fresh: Boolean) : Result

        /** [code]: `toolarge`, `full` or `unreadable`; [scope] says which limit (`pick`, `duration`, `note`, `store`, `meta`). */
        data class Refused(val code: String, val kind: AttLimits.Kind? = null, val scope: String = "") : Result
    }

    fun ingest(store: AttBlobStore, meta: NoteMeta, picked: Picked, now: Long, images: ImageProcessor): Result {
        var mime = picked.mime.lowercase().ifBlank { "application/octet-stream" }
        var kind = AttLimits.kind(mime)
        var size = picked.size
        var open = picked.open
        if (kind == AttLimits.Kind.IMAGE) {
            if (size != null && size > AttLimits.PHOTO_PICK_MAX_BYTES) return Result.Refused("toolarge", kind, "pick")
            val done = runCatching { images.process(mime, picked.open) }.getOrNull()
            if (done == null && images.mustReencode(mime)) return Result.Refused("unreadable", kind)
            if (done != null) {
                if (done.bytes.size > AttLimits.IMAGE_MAX_BYTES) return Result.Refused("toolarge", kind)
                mime = done.mime
                size = done.bytes.size.toLong()
                open = { ByteArrayInputStream(done.bytes) }
            }
        }
        kind = AttLimits.kind(mime)
        val limit = AttLimits.maxBytes(kind)
        if (size != null && size > limit) return Result.Refused("toolarge", kind)
        if (picked.durationMs != null && picked.durationMs > AttLimits.maxMs(kind)) return Result.Refused("toolarge", kind, "duration")
        val sizes = AttManifest.liveSizes(meta)
        if (size != null && !AttLimits.noteFits(sizes + size)) return Result.Refused("full", kind, "note")
        val used = store.used()
        if (size != null && AttLimits.storeVerdict(used, size) == "refuse") return Result.Refused("full", kind, "store")
        val hash: String
        val before: Set<String> = store.list().toSet()
        try {
            hash = open().use { store.put(it, limit, cap = AttLimits.STORE_CAP_BYTES) }
        } catch (e: AttException) {
            return when (e.code) {
                "toolarge" -> Result.Refused("toolarge", kind)
                "full" -> Result.Refused("full", kind, "store")
                else -> Result.Refused("unreadable", kind)
            }
        } catch (e: java.io.IOException) {
            return Result.Refused("unreadable", kind)
        }
        val s = store.size(hash) ?: return Result.Refused("unreadable", kind)
        val entry = linkedMapOf<String, Any?>("n" to cleanName(picked.name), "s" to s, "m" to mime)
        picked.durationMs?.takeIf { kind == AttLimits.Kind.AUDIO || kind == AttLimits.Kind.VIDEO }?.let { entry["d"] = it }
        val fresh = hash !in before
        val next = AttManifest.add(meta, hash, entry, now)
        if (next == null) {
            if (fresh) store.delete(hash)
            return Result.Refused("full", kind, if (AttManifest.live(meta).size >= AttLimits.NOTE_MAX_ATTACHMENTS) "note" else "meta")
        }
        return Result.Added(hash, entry, next, AttLimits.storeVerdict(used, s) == "warn", fresh)
    }

    /** A manifest name: no path, no control characters, at most 80 code points (the extension is kept when it is cut). */
    fun cleanName(raw: String): String {
        val base = org.desklink.mobile.ui.compose.withoutBidiControls(raw.substringAfterLast('/').substringAfterLast('\\')).filter { !it.isISOControl() }.trim().ifEmpty { "file" }
        if (base.codePointCount(0, base.length) <= 80) return base
        val dot = base.lastIndexOf('.')
        val ext = if (dot > 0 && base.length - dot <= 10) base.substring(dot) else ""
        return base.substring(0, base.length - ext.length).takeCodePoints(80 - ext.codePointCount(0, ext.length)) + ext
    }
}
