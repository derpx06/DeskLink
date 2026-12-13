/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.plugins.notes.att

import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import org.desklink.mobile.NetworkPacket
import org.desklink.mobile.plugins.notes.AttLimits
import org.desklink.mobile.protocol.desklinkv9.DeskLinkProtocol
import org.json.JSONArray
import java.io.File

/** One attachment this device wants from the peer (a live manifest entry whose blob is missing). */
data class AttWant(val hash: String, val size: Long, val mime: String) {
    val kind get() = AttLimits.kind(mime)
}

/** What the UI shows about a blob that is on its way (device-wide; never holds a name). */
data class AttProgress(val state: State, val done: Long = 0, val total: Long = 0) {
    enum class State { WAITING, RECEIVING, FAILED }
}

/** The progress of every blob being fetched, for the note's "Syncing 2 of 3 files" line. */
object AttStatus {
    private val _items = MutableStateFlow<Map<String, AttProgress>>(emptyMap())
    val items: StateFlow<Map<String, AttProgress>> = _items

    @Synchronized fun set(hash: String, p: AttProgress?) {
        _items.value = if (p == null) _items.value - hash else _items.value + (hash to p)
    }

    @Synchronized fun clear() { _items.value = emptyMap() }
}

/**
 * The attachment side of one connection with one peer that has `notes.att.v1` (notes-att-v1 sections 5 and 6): asks for the
 * blobs this device lacks (`attneed`, images first), serves the ones the peer asks for (two at a time), verifies what
 * arrives (SHA-256 and size) and says `attack`. Pure logic: packets go out through [out], a file send starts through
 * [startSend], the clock is [now]; a new connection is a new instance (tries are per connection).
 */
class AttSync(
    private val store: () -> AttBlobStore,
    /** The live manifest entries of every live note, one per hash. */
    private val wants: () -> List<AttWant>,
    private val out: (NetworkPacket) -> Unit,
    private val startSend: (hash: String, size: Long) -> Unit,
    private val now: () -> Long,
    private val status: (String, AttProgress?) -> Unit = AttStatus::set,
    /** Runs a block after a delay (the hub's timer): a back-off or a cut transfer must be asked for again without waiting for an unrelated event. */
    private val later: (delayMs: Long, block: () -> Unit) -> Unit = { _, _ -> },
    /** Whether this computer's own notebook names the blob: another computer's file is never sent, known hash or not. */
    private val may: (String) -> Boolean = { true },
) {
    private val asked = HashMap<String, Long>()
    private val tries = HashMap<String, Int>()
    private val notBefore = HashMap<String, Long>()
    private val gone = HashSet<String>()
    private val tooLarge = HashSet<String>()
    private val parked = LinkedHashSet<String>()
    private val queue = ArrayDeque<String>()
    private val active = HashSet<String>()
    private val again = HashSet<String>()

    /** Hashes that could not be fetched (three bad copies, or the peer said it cannot send): the UI offers Retry. */
    @Synchronized fun failed(): Set<String> = parked + tooLarge + notBefore.filterValues { it > now() }.keys

    // ---- asking ----------------------------------------------------------------------------------------------

    /** `attneed` for what is missing and not already asked, in transfer order; sent through [out]. Call after a note landed, on feature-ready, when a transfer ends and when a back-off passes. */
    @Synchronized fun scan() {
        val t = now()
        val missing = wants().filter { w ->
            w.hash !in asked && w.hash !in gone && w.hash !in tooLarge && w.hash !in parked && (notBefore[w.hash] ?: 0L) <= t && !store().has(w.hash)
        }
        val order = AttLimits.TRANSFER_ORDER
        val used = store().used()
        val ask = missing.sortedWith(compareBy<AttWant> { order.indexOf(it.kind) }.thenBy { it.size }.thenBy { it.hash })
            .filter { w ->
                if (AttLimits.storeVerdict(used, w.size) == "refuse") { status(w.hash, AttProgress(AttProgress.State.FAILED, 0, w.size)); false } else true
            }
            .take(AttNote.MAX_ITEMS - asked.size)
        ask.chunked(NotesAttOps.MAX_ITEMS).forEach { chunk ->
            chunk.forEach { w -> asked[w.hash] = w.size; status(w.hash, AttProgress(AttProgress.State.WAITING, 0, w.size)) }
            out(NotesAttOps.need(chunk.map { it.hash }))
        }
    }

    /** The peer's note changed (its `mh` moved): a blob it said it did not have may be there now. */
    @Synchronized fun peerNoteChanged() {
        gone.clear()
    }

    /** "Retry": forgets the parked and too-large marks and asks again. */
    @Synchronized fun retry() {
        parked.clear(); tooLarge.clear(); tries.clear(); notBefore.clear(); gone.clear()
        scan()
    }

    // ---- packets ------------------------------------------------------------------------------------------------

    /** An `attneed`, `attack` or `attnone` of the peer; anything else is ignored. */
    @Synchronized fun onPacket(np: NetworkPacket) {
        when (np.getStringOrNull("op")) {
            "attneed" -> NotesAttOps.hashes(np)?.forEach(::serve)
            "attack" -> Unit // the peer has it; nothing more to do on our side
            "attnone" -> NotesAttOps.none(np)?.let { (h, reason) -> noneFrom(h, reason) }
        }
    }

    private fun serve(hash: String) {
        val size = if (may(hash)) store().size(hash) else null
        when {
            size == null -> out(NotesAttOps.none(hash, "gone"))
            size > AttLimits.FILE_MAX_BYTES -> out(NotesAttOps.none(hash, "toolarge"))
            hash in queue -> Unit
            // Asked again while it is still being sent (the first copy was refused): sent again when this one ends.
            hash in active -> again += hash
            queue.size + active.size >= NotesAttOps.MAX_ITEMS -> out(NotesAttOps.none(hash, "full"))
            else -> { queue.addLast(hash); pump() }
        }
    }

    private fun pump() {
        while (active.size < AttLimits.CONCURRENT_TRANSFERS && queue.isNotEmpty()) {
            val h = queue.removeFirst()
            val size = store().size(h) ?: run { out(NotesAttOps.none(h, "gone")); null } ?: continue
            active += h
            startSend(h, size)
        }
    }

    /** A send of ours ended (delivered, refused or cut): the next one starts. */
    @Synchronized fun sendEnded(hash: String) {
        active.remove(hash)
        if (again.remove(hash)) queue.addLast(hash)
        pump()
    }

    private fun noneFrom(hash: String, reason: String) {
        if (asked.remove(hash) == null) return
        status(hash, null)
        when (reason) {
            "gone" -> gone += hash
            "toolarge" -> { tooLarge += hash; status(hash, AttProgress(AttProgress.State.FAILED)) }
            "full" -> { notBefore[hash] = now() + FULL_BACKOFF_MS; later(FULL_BACKOFF_MS + 50) { scan() } }
        }
    }

    // ---- receiving ----------------------------------------------------------------------------------------------

    /** Whether an offer of [hash] with [size] is one we asked for and may take (nothing is stored for an unrequested file). */
    @Synchronized fun accepts(hash: String, size: Long): Boolean =
        asked[hash] == size && !store().has(hash) && AttLimits.storeVerdict(store().used(), size) != "refuse"

    /** The progress of a transfer we are receiving. */
    @Synchronized fun progress(hash: String, done: Long, total: Long) {
        if (hash in asked) status(hash, AttProgress(AttProgress.State.RECEIVING, done, total))
    }

    /**
     * The file for [hash] arrived at [partial]: verified (SHA-256 and size) and sealed into the store, then `attack`. A bad
     * copy is discarded and counted (three per connection, then parked). Returns whether the blob is now held.
     */
    @Synchronized fun received(hash: String, partial: File): Boolean {
        val size = asked[hash] ?: return false
        val ok = try {
            partial.inputStream().use { store().put(it, AttLimits.FILE_MAX_BYTES, expectedHash = hash, expectedSize = size, cap = AttLimits.STORE_CAP_BYTES) }
            true
        } catch (e: AttException) {
            if (e.code == "mismatch" || e.code == "unreadable") bad(hash) else if (e.code == "full") fail(hash, 0) else bad(hash)
            false
        } catch (e: java.io.IOException) {
            bad(hash)
            false
        } finally {
            partial.delete()
        }
        if (ok) {
            asked.remove(hash)
            tries.remove(hash)
            status(hash, null)
            out(NotesAttOps.ack(listOf(hash)))
            scan()
        }
        return ok
    }

    private fun bad(hash: String) {
        asked.remove(hash)
        val n = (tries[hash] ?: 0) + 1
        tries[hash] = n
        if (n >= MAX_TRIES) { parked += hash; status(hash, AttProgress(AttProgress.State.FAILED)) } else { status(hash, AttProgress(AttProgress.State.WAITING)); scan() }
    }

    private fun fail(hash: String, backoff: Long) {
        asked.remove(hash)
        notBefore[hash] = now() + backoff.coerceAtLeast(FULL_BACKOFF_MS)
        status(hash, AttProgress(AttProgress.State.FAILED))
        later(backoff.coerceAtLeast(FULL_BACKOFF_MS) + 50) { scan() }
    }

    /** A transfer we receive ended without a file (cut or refused): asked again by the next [scan] (not counted as a bad copy). */
    @Synchronized fun receiveEnded(hash: String) {
        if (asked.remove(hash) != null) {
            status(hash, AttProgress(AttProgress.State.WAITING))
            later(RESCAN_AFTER_CUT_MS) { scan() }
        }
    }

    /** The link went: everything outstanding is forgotten here (the next connection starts clean and asks again). */
    @Synchronized fun closed() {
        asked.keys.forEach { status(it, null) }
        asked.clear(); queue.clear(); active.clear(); again.clear()
    }

    companion object {
        const val MAX_TRIES = 3
        const val FULL_BACKOFF_MS = 60_000L
        const val RESCAN_AFTER_CUT_MS = 10_000L
    }
}

private object AttNote {
    /** Outstanding asks at once; the holder sends two at a time. */
    const val MAX_ITEMS = 100
}

/** The three ops of notes-att-v1 as packets (shapes pinned by the fixture). */
object NotesAttOps {
    const val MAX_ITEMS = 100

    fun need(hashes: List<String>) = NetworkPacket(DeskLinkProtocol.PACKET_TYPE_NOTES).apply { this["op"] = "attneed"; this["items"] = JSONArray(hashes) }
    fun ack(hashes: List<String>) = NetworkPacket(DeskLinkProtocol.PACKET_TYPE_NOTES).apply { this["op"] = "attack"; this["items"] = JSONArray(hashes) }
    fun none(hash: String, reason: String) = NetworkPacket(DeskLinkProtocol.PACKET_TYPE_NOTES).apply { this["op"] = "attnone"; this["h"] = hash; this["reason"] = reason }

    fun hashes(np: NetworkPacket): List<String>? = np.getJSONArray("items")?.let { org.desklink.mobile.plugins.notes.NotesAtt.hashes(org.json.JSONObject().put("items", it)) }
    fun none(np: NetworkPacket): Pair<String, String>? = org.desklink.mobile.plugins.notes.NotesAtt.none(org.json.JSONObject().put("h", np.getStringOrNull("h")).put("reason", np.getStringOrNull("reason")))

    fun isAttOp(np: NetworkPacket) = np.type == DeskLinkProtocol.PACKET_TYPE_NOTES && np.getStringOrNull("op") in setOf("attneed", "attack", "attnone")
}
