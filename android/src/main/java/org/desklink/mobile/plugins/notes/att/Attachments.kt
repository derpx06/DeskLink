/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.plugins.notes.att

import android.content.Context
import android.net.Uri
import android.provider.OpenableColumns
import android.webkit.MimeTypeMap
import org.desklink.mobile.plugins.notes.AttLimits
import org.desklink.mobile.plugins.notes.Note
import org.desklink.mobile.plugins.notes.NotesStore
import org.json.JSONObject
import java.io.File

/** The phone's attachment store and what the editor does with it: pick, store, remove, gc. */
object Attachments {
    @Volatile private var store: AttBlobStore? = null

    /** Tests swap the store (and its orphan record's folder follows it). */
    @Volatile internal var override: AttBlobStore? = null

    fun store(context: Context): AttBlobStore = override ?: store ?: synchronized(this) {
        store ?: File(context.applicationContext.filesDir, "notes/att").let { dir ->
            val dataKey by lazy { AttKey.load(File(dir, "key.sealed")) { NotesStore.blobKey() } }
            AttBlobStore(dir) { dataKey }
        }.also { it.clearTemp(); store = it }
    }

    private fun dir(context: Context) = File(context.applicationContext.filesDir, "notes/att").apply { mkdirs() }

    /** Live manifest entries of every live note, one per hash, as the sync wants them. */
    fun wants(context: Context, peer: String): List<AttWant> = NotesStore.withPeer(context, peer) { s ->
        s.notes.values.filter { !it.deleted }.flatMap { n -> AttManifest.live(n.meta).map { (h, e) -> AttWant(h, (e["s"] as? Long) ?: 0L, e["m"] as? String ?: "") } }
            .distinctBy { it.hash } to false
    }

    /** Whether a live note in [peer]'s own notebook names [hash]. */
    fun names(context: Context, peer: String, hash: String): Boolean =
        NotesStore.withPeer(context, peer) { s -> (hash in AttGc.referenced(s.notes.values)) to false }

    /** The warning threshold of the whole store: 80 % of [AttLimits.STORE_CAP_BYTES]. */
    fun storeWarning(context: Context): Boolean = AttLimits.storeVerdict(store(context).used(), 0) == "warn"

    // ---- picking -----------------------------------------------------------------------------------------------

    /** What the system says about [uri]: its name, MIME and size (the size may be unknown). */
    fun describe(context: Context, uri: Uri): Picked {
        val resolver = context.contentResolver
        var name: String? = null
        var size: Long? = null
        runCatching {
            resolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME, OpenableColumns.SIZE), null, null, null)?.use { c ->
                if (c.moveToFirst()) {
                    name = c.getString(0)
                    if (!c.isNull(1)) size = c.getLong(1)
                }
            }
        }
        val n = name ?: uri.lastPathSegment ?: "file"
        var mime = resolver.getType(uri)
        if (mime.isNullOrBlank() || mime == "application/octet-stream") {
            mime = MimeTypeMap.getSingleton().getMimeTypeFromExtension(n.substringAfterLast('.', "").lowercase()) ?: "application/octet-stream"
        }
        val kind = AttLimits.kind(mime)
        val d = if (kind == AttLimits.Kind.VIDEO || kind == AttLimits.Kind.AUDIO) duration(context, uri) else null
        return Picked(n, mime, size, d) { resolver.openInputStream(uri) ?: throw java.io.IOException("cannot open") }
    }

    private fun duration(context: Context, uri: Uri): Long? = runCatching {
        val r = android.media.MediaMetadataRetriever()
        try {
            r.setDataSource(context, uri)
            r.extractMetadata(android.media.MediaMetadataRetriever.METADATA_KEY_DURATION)?.toLongOrNull()
        } finally {
            r.release()
        }
    }.getOrNull()

    /**
     * Stores [picked] for note [noteId] and records it in the note's manifest (saved and pushed like a meta edit). The body line
     * is the caller's to insert. Runs I/O: never on the main thread.
     */
    fun add(context: Context, noteId: String, picked: Picked, images: ImageProcessor = AttImages, now: Long = System.currentTimeMillis()): AttImport.Result {
        val s = store(context)
        val meta = NotesStore.note(context, noteId)?.meta ?: return AttImport.Result.Refused("unreadable")
        val r = AttImport.ingest(s, meta, picked, now, images)
        if (r is AttImport.Result.Added) {
            val ok = NotesStore.editMetaWith(context, noteId) { current -> AttManifest.add(current, r.hash, r.entry, now) }
            if (!ok && AttManifest.isLive(NotesStore.note(context, noteId)?.meta ?: meta, r.hash).not()) {
                if (r.fresh) s.delete(r.hash)
                return AttImport.Result.Refused("full", null, "note")
            }
        }
        return r
    }

    /**
     * Writes [lines] (of attachments just stored) into note [id] itself, where [replacing] stood or at the end. False when the
     * note takes no edit (in the trash, full, gone): then the new ones are taken out again and the old one stays.
     */
    fun nameIn(context: Context, id: String, lines: List<String>, replacing: String? = null): Boolean {
        val written = NotesStore.editNote(context, id) { it.copy(body = AttRef.placed(it.body, lines, replacing)) } != null
        val new = lines.mapNotNull(AttRef::parse).map { it.hash }
        if (written) {
            replacing?.takeIf { it !in new }?.let { remove(context, id, it) }
            return true
        }
        val named = NotesStore.note(context, id)?.let { AttRef.all(it.body) }.orEmpty().map { it.hash }
        val missing = new.filter { it !in named }
        missing.forEach { remove(context, id, it) }
        return missing.isEmpty() // the same file picked again: the note names it already
    }

    /** Drops [hash] from the note's live manifest (the blob stays for the 7-day grace). */
    fun remove(context: Context, noteId: String, hash: String, now: Long = System.currentTimeMillis()): Boolean =
        NotesStore.editMetaWith(context, noteId) { AttManifest.remove(it, hash, now) }

    /**
     * Keeps the manifest in step with the body after any edit (Undo bringing a line back, a block deleted with its handle): references that
     * left the body are tombstoned, references that came back are revived. The 7-day grace of the blob then holds for every way of removing.
     */
    fun reconcile(context: Context, noteId: String, before: String, after: String, now: Long = System.currentTimeMillis()) {
        val was = AttRef.all(before).map { it.hash }.toSet()
        val has = AttRef.all(after).map { it.hash }.toSet()
        if (was.isEmpty() && has.isEmpty()) return
        NotesStore.editMetaWith(context, noteId) { m ->
            var r = m
            for (h in has) { val e = r.att[h]; if (e != null && !AttManifest.isLive(r, h)) AttManifest.add(r, h, e, now)?.let { r = it } }
            for (h in was - has) AttManifest.remove(r, h, now)?.let { r = it }
            if (r === m) null else r
        }
    }

    // ---- gc ----------------------------------------------------------------------------------------------------

    private fun orphans(context: Context): Map<String, Long> = runCatching {
        val f = File(dir(context), "orphans.json")
        if (!f.isFile) emptyMap() else JSONObject(f.readText()).let { o -> o.keys().asSequence().associateWith { o.getLong(it) } }
    }.getOrDefault(emptyMap())

    private fun saveOrphans(context: Context, m: Map<String, Long>) {
        runCatching {
            val tmp = File(dir(context), "orphans.json.tmp")
            tmp.writeText(JSONObject(m).toString())
            tmp.renameTo(File(dir(context), "orphans.json"))
        }
    }

    /** Frees every blob no live note references for [AttGc.GRACE_MS] ([immediate]: now, the "Free space" action); how many went. */
    fun sweep(context: Context, now: Long = System.currentTimeMillis(), immediate: Boolean = false): Int {
        val s = store(context)
        val referenced = AttGc.referenced(NotesStore.allNotes(context))
        // An unopened shelf reads empty: every blob would look unreferenced.
        if (NotesStore.unavailable.value) return 0
        val held = s.list()
        // A blob put in the last [AttGc.FRESH_MS] may be waiting for its note to be saved: never swept, "Free space" included.
        val busy = AttStatus.items.value.keys + AttHub.sending() + held.filter { s.touchedWithin(it, AttGc.FRESH_MS, now) }
        val plan = AttGc.plan(referenced, held, orphans(context), busy, now, immediate)
        plan.delete.forEach(s::delete)
        saveOrphans(context, plan.orphanedAt)
        return plan.delete.size
    }

    /** [sweep], at most once a day (the last run is in the app's preferences). */
    fun sweepIfDue(context: Context, now: Long = System.currentTimeMillis()): Int {
        val prefs = context.applicationContext.getSharedPreferences("notes_att", Context.MODE_PRIVATE)
        if (now - prefs.getLong("last_sweep", 0L) < 24L * 3600 * 1000) return 0
        prefs.edit().putLong("last_sweep", now).apply()
        return sweep(context, now)
    }

    /** Bytes [sweep] with `immediate` would free. */
    fun freeable(context: Context): Long {
        val s = store(context)
        val referenced = AttGc.referenced(NotesStore.allNotes(context))
        if (NotesStore.unavailable.value) return 0L
        return s.list().filter { it !in referenced }.sumOf { s.size(it) ?: 0L }
    }

    fun live(note: Note) = AttManifest.live(note.meta)
}
