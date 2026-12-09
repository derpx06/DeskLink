/*
 * SPDX-FileCopyrightText: 2026 DeskLink contributors
 *
 * SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only OR LicenseRef-KDE-Accepted-GPL
 */
package org.desklink.mobile.plugins.notes

import android.content.Context
import android.os.Looper
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import android.util.AtomicFile
import android.util.Log
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import org.desklink.mobile.DeskLinkApplication
import org.desklink.mobile.NetworkPacket
import org.desklink.mobile.R
import org.json.JSONObject
import java.io.File
import java.security.KeyStore
import java.util.UUID
import java.util.concurrent.Executors
import java.util.concurrent.ScheduledFuture
import java.util.concurrent.TimeUnit
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec

/**
 * This phone's snippets and notes (F6): the person's own, kept whatever happens to a pairing, and
 * sealed at rest with an Android Keystore AES-GCM key (the SessionGate pattern, its own alias, no
 * user check: they open without a fingerprint).
 *
 * Local edits are pushed to every desk whose link is ready: snippets at once, notes after
 * [NOTE_PUSH_DELAY_MS] (300 ms, the editor already waits 500 ms after the last key) without typing.
 */
object NotesStore {
    private const val TAG = "DeskLink/Notes"
    private const val KEY_ALIAS = "desklink_notes"
    private const val FILE = "notes/shelf.sealed"
    internal const val BACKUP_V1 = "shelf.v1.bak.sealed"
    private const val NOTE_PUSH_DELAY_MS = 300L
    private const val OPEN_ATTEMPTS = 3
    private const val OPEN_RETRY_MS = 300L

    /** A Keystore or I/O hiccup rather than a key that is gone or a file that is damaged. */
    internal fun isTransient(error: Throwable): Boolean = generateSequence(error) { it.cause }.any {
        it is java.security.KeyStoreException || it is java.security.ProviderException ||
            (it is java.io.IOException && it !is java.io.FileNotFoundException)
    }
    private val AAD = "desklink-snippets-and-notes".toByteArray()

    private var shelf: Shelf? = null
    private lateinit var file: AtomicFile
    private val worker = org.desklink.mobile.helpers.Guarded.Scheduled("DeskLink-notes")
    private val pendingNotes = LinkedHashSet<String>()
    private var notePush: ScheduledFuture<*>? = null

    private val _revision = MutableStateFlow(0)

    /** Bumped on every change, for screens to redraw. */
    val revision: StateFlow<Int> = _revision

    private val _unavailable = MutableStateFlow(false)

    /**
     * True while the sealed notes cannot be opened for a reason that may pass (the Keystore is not ready, the file is
     * being read badly): reads then see an empty shelf, edits are not kept, nothing on disk is touched, and the next call
     * tries again.
     */
    val unavailable: StateFlow<Boolean> = _unavailable

    /** An edit that came back unsaved ([saved] null) while the shelf could not be opened: it was dropped, so the editor keeps it unsaved and tries again. */
    fun editLost(saved: Long?): Boolean = saved == null && _unavailable.value

    /** Runs [job] on the shelf, loading it first; saves when it says it changed it. */
    fun <T> with(context: Context, job: (Shelf) -> Pair<T, Boolean>): T {
        // Loaded outside the monitor: a Keystore that is slow to answer never holds up everyone else.
        val loaded = if (synchronized(this) { shelf } == null) load(context.applicationContext) else null
        var tidied: List<String> = emptyList()
        val result = synchronized(this) {
            val current = shelf ?: loaded?.also { shelf = it }
            if (current == null) {
                _unavailable.value = true
                return@synchronized job(Shelf()).first
            }
            _unavailable.value = false
            val (result, changed) = job(current)
            if (changed) {
                // After any change, identical conflicted copies are cleared (the desk does the same) and the result is saved with it.
                if (current.notes.keys.any { Shelf.copyBase(it) != null }) tidied = current.removeDuplicates(false, System.currentTimeMillis())
                saveSoon()
                _revision.value++
                // The Notes widget lists the newest titles.
                org.desklink.mobile.ui.surfaces.DeskSurfaces.refresh(context)
            }
            result
        }
        if (tidied.isNotEmpty()) worker.execute { push(context.applicationContext, ShelfKind.NOTES, tidied) }
        return result
    }

    private var saveQueued = false

    /** Sealed and written on the worker (never the main thread), once for a burst of changes. */
    private fun saveSoon() {
        if (saveQueued) return
        saveQueued = true
        worker.execute {
            val plain = synchronized(this) {
                saveQueued = false
                shelf?.toStored()?.toString()
            } ?: return@execute
            if (!write(plain)) retrySave()
        }
    }

    private var saveFailures = 0

    /** A failed write is tried again with a growing delay, up to 5 times (the edit is still in memory; a later edit saves too). */
    private fun retrySave() {
        val n = synchronized(this) { ++saveFailures }
        if (n > 5) return
        worker.schedule({ saveSoon() }, 2000L * n, java.util.concurrent.TimeUnit.MILLISECONDS)
    }

    /** Opens the file off the main thread, before any screen needs it. */
    fun preload(context: Context) {
        worker.execute { with(context) { Unit to false } }
    }

    /** The shelf, or null when it cannot be opened *yet*: then nothing is moved aside and the next call tries again. */
    private fun load(context: Context): Shelf? {
        file = AtomicFile(File(context.filesDir, FILE).apply { parentFile?.mkdirs() })
        val onMain = Looper.myLooper() == Looper.getMainLooper()
        var attempt = 0
        while (true) {
            try {
                val opened = if (!file.baseFile.exists()) Shelf() else {
                    val sealed = file.readFully()
                    val json = JSONObject(String(open(sealed), Charsets.UTF_8))
                    // A v1 file is about to become v2, which older APKs cannot read: keep the v1 bytes once.
                    if (json.optInt("version", 1) < 2) runCatching { backupV1(file.baseFile, sealed) }
                    Shelf.fromStored(json)
                }
                val now = System.currentTimeMillis()
                val pruned = opened.prune(now)
                val purged = opened.purgeExpired(now).isNotEmpty()
                val tidied = opened.removeDuplicates(false, now).isNotEmpty()
                if (pruned || tidied || purged) write(opened.toStored().toString())
                return opened
            } catch (e: Exception) {
                if (isTransient(e)) {
                    // Never sleep on the main thread; the start-up preload (a worker) is where this is waited out.
                    if (!onMain && ++attempt < OPEN_ATTEMPTS) {
                        Thread.sleep(OPEN_RETRY_MS)
                        continue
                    }
                    Log.w(TAG, "The snippets and notes cannot be opened just now (${e.javaClass.simpleName}); left as they are")
                    return null
                }
                // A key that is gone, a newer schema, damage: kept aside under its own name, never overwritten, and this
                // starts empty; a desk still holding the notes sends them back.
                Log.w(TAG, "Could not open the snippets and notes (${e.javaClass.simpleName}); starting empty")
                runCatching { file.baseFile.renameTo(File(file.baseFile.path + ".unreadable-" + System.currentTimeMillis())) }
                return Shelf()
            }
        }
    }

    /** Copies the sealed v1 shelf to `shelf.v1.bak.sealed` beside it; never overwrites an existing backup. */
    internal fun backupV1(base: File, sealed: ByteArray) {
        val backup = File(base.parentFile, BACKUP_V1)
        if (backup.exists()) return
        val tmp = File(backup.path + ".tmp")
        tmp.writeBytes(sealed)
        if (!tmp.renameTo(backup)) tmp.delete()
    }

    private fun write(plain: String): Boolean {
        return runCatching {
            val sealed = seal(plain.toByteArray(Charsets.UTF_8))
            val out = file.startWrite()
            try {
                out.write(sealed)
                file.finishWrite(out)
            } catch (e: Exception) {
                file.failWrite(out)
                throw e
            }
        }.onFailure { Log.e(TAG, "Could not save the snippets and notes", it) }
            .onSuccess { synchronized(this) { saveFailures = 0 } }
            .isSuccess
    }

    // ---- sync --------------------------------------------------------------------------------------------

    /** A peer's packet: the answers to send back. */
    fun onPacket(context: Context, packet: NetworkPacket, peer: String = "", meta: Boolean = false): List<NetworkPacket> {
        val kind = ShelfKind.of(packet.type) ?: return emptyList()
        return with(context) { it.handle(kind, packet, peer, meta) }
    }

    /** A desk was unpaired: what the notes remembered of it goes (the notes stay). */
    fun forgetPeer(context: Context, deviceId: String) {
        worker.execute { with(context) { s -> s.forgetPeer(deviceId).let { Unit to it } } } // saved: the dropped marks must not come back from the file
    }

    /** "Remove duplicate copies": (copies that would go, copies that stay because their text exists nowhere else). */
    fun duplicateCopiesPreview(context: Context): Pair<Int, Int> = with(context) { s ->
        val doomed = s.duplicateCopies(true).size
        val copies = s.notes.values.count { !it.deleted && Shelf.isCopy(it) }
        (doomed to copies - doomed) to false
    }

    /** Deletes the duplicate copies (a delete like any other: it syncs); how many went. */
    fun removeDuplicateCopies(context: Context): Int {
        val removed = with(context) { s -> s.removeDuplicates(true, System.currentTimeMillis()).let { it to it.isNotEmpty() } }
        if (removed.isNotEmpty()) worker.execute { push(context.applicationContext, ShelfKind.NOTES, removed) }
        return removed.size
    }

    /** Both indexes, for a desk whose link just became ready. */
    fun indexes(context: Context, meta: Boolean = false): List<NetworkPacket> =
        with(context) { it.indexPackets(ShelfKind.SNIPPETS) + it.indexPackets(ShelfKind.NOTES, meta) to false }

    private fun push(context: Context, kind: ShelfKind, ids: Collection<String>) {
        val devices = DeskLinkApplication.getInstance().devices.values
            .filter { it.isPaired && it.hasActiveWebRtcFeatureTransport && it.getPlugin(NotesPlugin::class.java) != null && NotesPlugin.syncsWith(it) }
        // Per peer: one with the meta capability gets meta and unknown keys, any other exactly the old format.
        val (plain, rich) = with(context) { s ->
            // Each of them will hold what is being sent (or the version it held).
            devices.forEach { s.sentTo(kind, ids, it.deviceId) }
            (Shelf.itemsPackets(kind, s.itemValues(kind, ids)) to Shelf.itemsPackets(kind, s.itemValues(kind, ids, meta = true))) to false
        }
        devices.forEach { device -> (if (NotesPlugin.peerHasMeta(device.deviceId)) rich else plain).forEach(device::sendPacket) }
    }

    private fun pushNoteSoon(context: Context, id: String) = synchronized(pendingNotes) {
        pendingNotes += id
        notePush?.cancel(false)
        notePush = worker.schedule({
            val ids = synchronized(pendingNotes) { pendingNotes.toList().also { pendingNotes.clear() } }
            push(context.applicationContext, ShelfKind.NOTES, ids)
        }, NOTE_PUSH_DELAY_MS, TimeUnit.MILLISECONDS)
    }

    /** The app is leaving the screen: an edit still waiting for its delay is sent now, not lost with the process. */
    fun flush(context: Context) {
        val ids = synchronized(pendingNotes) {
            notePush?.cancel(false)
            pendingNotes.toList().also { pendingNotes.clear() }
        }
        if (ids.isNotEmpty()) worker.execute { push(context.applicationContext, ShelfKind.NOTES, ids) }
    }

    // ---- local edits -----------------------------------------------------------------------------------------

    /** Live snippets, newest first, at most [Shelf.MAX_SNIPPETS]. */
    fun snippets(context: Context): List<Snippet> = with(context) { s ->
        s.snippets.values.filter { !it.deleted }.sortedByDescending { it.modified }.take(Shelf.MAX_SNIPPETS) to false
    }

    sealed interface PinResult {
        data object Pinned : PinResult
        data object Empty : PinResult
        data object TooLong : PinResult
        /** [Shelf.MAX_SNIPPETS] are pinned: unpin one first. */
        data object Unavailable : PinResult
        data object Full : PinResult
    }

    /** Pins [text] as a snippet; an identical one moves to the top. */
    fun pin(context: Context, text: String): PinResult {
        val clean = text.trimEnd('\n')
        if (clean.isBlank()) return PinResult.Empty
        if (clean.toByteArray().size > Shelf.MAX_SNIPPET_BYTES) return PinResult.TooLong
        var full = false
        val id = with(context) { s ->
            val existing = s.snippets.values.firstOrNull { !it.deleted && it.text == clean }?.id
            if (existing == null && s.snippets.values.count { !it.deleted } >= Shelf.MAX_SNIPPETS) {
                full = true
                return@with "" to false
            }
            val id = existing ?: UUID.randomUUID().toString()
            s.snippets[id] = Snippet(id, clean, modified = later(s.snippets[id]?.modified))
            id to true
        }
        if (full) return PinResult.Full
        if (_unavailable.value) return PinResult.Unavailable
        worker.execute { push(context.applicationContext, ShelfKind.SNIPPETS, listOf(id)) }
        return PinResult.Pinned
    }

    fun deleteSnippet(context: Context, id: String) {
        val done = with(context) { s ->
            val old = s.snippets[id]?.takeIf { !it.deleted } ?: return@with false to false
            s.snippets[id] = old.copy(text = "", title = "", deleted = true, modified = later(old.modified))
            true to true
        }
        if (done) worker.execute { push(context.applicationContext, ShelfKind.SNIPPETS, listOf(id)) }
    }

    /** Live notes: pinned first, then newest (N3). */
    fun notes(context: Context): List<Note> = with(context) { s ->
        s.notes.values.filter { !it.deleted }.sortedWith(compareByDescending<Note> { it.pinned }.thenByDescending { it.modified }) to false
    }

    fun note(context: Context, id: String): Note? = with(context) { s -> s.notes[id]?.takeIf { !it.deleted } to false }

    /** Why [newNote] returned null: the notes cannot be opened right now, or the cap. */
    fun noNoteReason(): Int = if (_unavailable.value) R.string.notes_unavailable else R.string.notes_full

    /** A new note (`parent` 0); its id, or null at [Shelf.MAX_NOTES]. */
    fun newNote(context: Context, title: String = "", body: String = ""): String? {
        val id = with(context) { s ->
            if (s.notes.values.count { !it.deleted } >= Shelf.MAX_NOTES) return@with null to false
            val now = System.currentTimeMillis()
            val id = UUID.randomUUID().toString()
            s.notes[id] = Note(id, title.trim().takeCodePoints(Shelf.MAX_NOTE_TITLE_CHARS), clampBody(body), created = now, modified = now)
            id to true
        } ?: return null
        // Made in a throwaway shelf when the real one cannot be opened: no id, so nothing believes it exists.
        if (_unavailable.value) return null
        pushNoteSoon(context, id)
        return id
    }

    /**
     * Saves an edit (title, body, pinned or deleted): `parent` = the last agreed version, `modified` = now. [loaded] is the
     * version the editor was showing: when another version landed meanwhile (the desk's edit, taken while the person was
     * typing), the edit is merged as a sibling of it, so the desk's version is kept as a "conflicted copy" instead of being
     * overwritten without a word.
     */
    fun editNote(context: Context, id: String, loaded: Long? = null, change: (Note) -> Note): Long? {
        val (ids, modified) = with(context) { s ->
            val edit = s.applyEdit(id, loaded, System.currentTimeMillis(), change)
            edit to (edit.second != null)
        }
        ids.forEach { pushNoteSoon(context, it) }
        return modified
    }

    /**
     * The editor's Delete. [loaded]: the version it was showing; a newer one that landed meanwhile (the desk's edit) is not
     * deleted without a word, it stays. True when the note is gone, false when the newer version was kept.
     */
    fun deleteNote(context: Context, id: String, loaded: Long?): Boolean {
        editNote(context, id, loaded) { it.copy(deleted = true) }
        return note(context, id) == null
    }

    /**
     * The one entry point for a meta edit (archive, trash, icon, remind...): [field] = [value], stamped later than its
     * last write, saved and pushed like a body edit; `modified` and the version chain do not move. False when nothing changed.
     */
    fun editMeta(context: Context, id: String, field: String, value: Any): Boolean {
        val done = with(context) { s -> s.applyMeta(id, field, value, System.currentTimeMillis()).let { it to it } }
        if (done) pushNoteSoon(context, id)
        return done
    }

    /** A meta edit made by [change] (attachments): saved and pushed like [editMeta]. False when nothing changed. */
    fun editMetaWith(context: Context, id: String, change: (NoteMeta) -> NoteMeta?): Boolean {
        val done = with(context) { s -> s.applyMetaChange(id, change).let { it to it } }
        if (done) pushNoteSoon(context, id)
        return done
    }

    /** The shelf's Keystore key, for the attachment blobs (made on first use). */
    internal fun blobKey(): SecretKey = synchronized(this) { cachedKey ?: key(create = true).also { cachedKey = it } }

    private var cachedKey: SecretKey? = null

    /** Pushes [id] to the desks now (an attachment changed what they need to see). */
    internal fun pushNow(context: Context, id: String) = worker.execute { push(context.applicationContext, ShelfKind.NOTES, listOf(id)) }

    // ---- archive, trash, duplicate (notes meta; see NotesMeta.kt) ---------------------------------------------------

    fun setArchived(context: Context, id: String, archived: Boolean): Boolean = editMeta(context, id, "archived", archived)

    fun moveToTrash(context: Context, id: String): Boolean = editMeta(context, id, "trashed", System.currentTimeMillis())

    /** Takes a note out of the trash; false when it was not there. */
    fun restore(context: Context, id: String): Boolean =
        note(context, id)?.isTrashed == true && editMeta(context, id, "trashed", 0L)

    /** "Delete forever": the tombstone at once, through the ordinary delete path. */
    fun deleteForever(context: Context, id: String): Boolean {
        editNote(context, id) { it.copy(deleted = true) }
        return note(context, id) == null
    }

    /** Tombstones every note trashed longer than [TRASH_KEEP_MS] ago; how many went. Also runs on load. */
    fun purgeExpired(context: Context, now: Long = System.currentTimeMillis()): Int {
        val ids = with(context) { s -> s.purgeExpired(now).let { it to it.isNotEmpty() } }
        ids.forEach { pushNoteSoon(context, it) }
        return ids.size
    }

    /** A copy of [id] titled "<title> (copy)" ([copySuffix] is the localised "(copy)"); its id, or null at the note cap. */
    fun duplicate(context: Context, id: String, copySuffix: String): String? {
        val copy = with(context) { s -> s.duplicate(id, System.currentTimeMillis(), copySuffix).let { it to (it != null) } } ?: return null
        pushNoteSoon(context, copy)
        return copy
    }

    /** Now, but strictly after [previous] even within one millisecond. */
    private fun later(previous: Long?) = maxOf(System.currentTimeMillis(), (previous ?: 0) + 1)

    /** [body] cut to what a note can be and still sync (see [fit]); never longer than the desk accepts. */
    fun clampBody(body: String): String = fit(body).first

    /**
     * The longest start of [body] that is [Shelf.syncable] (the one cap everywhere: at most [Shelf.MAX_NOTE_BYTES] and, as
     * JSON with its escapes, within a packet), cut on a character boundary, and whether anything was cut.
     */
    fun fit(body: String): Pair<String, Boolean> {
        if (Shelf.syncable(body)) return body to false
        var low = 0
        var high = body.length
        while (low < high) {
            val mid = (low + high + 1) / 2
            val cut = if (mid > 0 && Character.isHighSurrogate(body[mid - 1])) mid - 1 else mid
            if (Shelf.syncable(body.substring(0, cut))) low = mid else high = mid - 1
        }
        var end = low
        if (end > 0 && Character.isHighSurrogate(body[end - 1])) end--
        return body.substring(0, end) to true
    }

    // ---- sealing ----------------------------------------------------------------------------------------------

    private const val TRANSFORMATION = "AES/GCM/NoPadding"

    /** `iv (12) | ciphertext+tag`. */
    private fun seal(plain: ByteArray): ByteArray {
        val cipher = Cipher.getInstance(TRANSFORMATION).apply { init(Cipher.ENCRYPT_MODE, key(create = true)) }
        cipher.updateAAD(AAD)
        return cipher.iv + cipher.doFinal(plain)
    }

    private fun open(sealed: ByteArray): ByteArray {
        require(sealed.size > 12 + 16) { "too short" }
        val cipher = Cipher.getInstance(TRANSFORMATION).apply { init(Cipher.DECRYPT_MODE, key(create = false), GCMParameterSpec(128, sealed, 0, 12)) }
        cipher.updateAAD(AAD)
        return cipher.doFinal(sealed, 12, sealed.size - 12)
    }

    /** Reading never makes a key: a missing one means the notes it sealed are gone, not that a new key should be tried. */
    private class KeyMissing : java.security.GeneralSecurityException("the notes key is not in the Keystore")

    private fun key(create: Boolean): SecretKey {
        val store = KeyStore.getInstance("AndroidKeyStore").apply { load(null) }
        (store.getKey(KEY_ALIAS, null) as? SecretKey)?.let { return it }
        if (!create) throw KeyMissing()
        val spec = KeyGenParameterSpec.Builder(KEY_ALIAS, KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT)
            .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
            .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
            .setKeySize(256)
            .build()
        return KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, "AndroidKeyStore").apply { init(spec) }.generateKey()
    }
}
