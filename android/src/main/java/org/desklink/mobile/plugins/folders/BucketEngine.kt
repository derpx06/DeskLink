/*
 * SPDX-FileCopyrightText: 2026 DeskLink contributors
 *
 * SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only OR LicenseRef-KDE-Accepted-GPL
 */
package org.desklink.mobile.plugins.folders

import android.content.Context
import android.content.Intent
import android.database.ContentObserver
import android.net.Uri
import android.os.PowerManager
import android.os.StatFs
import android.os.SystemClock
import android.provider.DocumentsContract
import android.provider.OpenableColumns
import android.util.AtomicFile
import android.util.Log
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import org.desklink.mobile.DeskLinkApplication
import org.desklink.mobile.Device
import org.desklink.mobile.NetworkPacket
import org.desklink.mobile.helpers.DeviceHelper
import org.desklink.mobile.helpers.RateLimiter
import org.desklink.mobile.protocol.desklinkv9.DeskLinkProtocol
import org.json.JSONArray
import org.json.JSONObject
import java.io.File
import java.util.UUID
import java.util.concurrent.Executors
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicBoolean

/**
 * F8b, the Bucket (contract "DeskLink 1.2 — F8b the Bucket", files only for now): one shared folder
 * per desk, the F8 pair with id `bucket`. Everything put in on either side shows up on the other;
 * removing an item removes it on both. The F8 rules underneath are [FolderSync]'s. One worker thread
 * does all the work, and only while that desk's link is feature-ready.
 */
object BucketEngine {
    private const val TAG = "DeskLink/Bucket"
    private const val STATE_FILE = "bucket/state.json"
    /** 2: vectors are keyed by device id (`vv2`); 1 held `{desk, phone}` (`vv`). */
    const val STORED_VERSION = 2

    /** P1: an offer not answered in this long lapses. */
    const val OFFER_LAPSES_MS = 10 * 60_000L
    /** A change is synced once the folder has been quiet this long. */
    const val SETTLE_MS = 2_000L
    /** Packets a minute from one desk (the desk's own bound). */
    const val MAX_PACKETS_PER_MINUTE = 1200
    /** A listing that failed, or a scan that lost a fifth of the files: looked at again after this long. */
    const val LISTING_RETRY_MS = 15_000L

    private val worker = org.desklink.mobile.helpers.Guarded.Scheduled("DeskLink-bucket")
    private val limiter = RateLimiter(MAX_PACKETS_PER_MINUTE, 60_000, TAG)
    private lateinit var app: Context

    private class Live(val deviceId: String, var treeUri: String, var computer: String? = null) {
        /** Files another app may still be writing: path → (stat, first seen with it). */
        val seen = HashMap<String, Pair<Stat, Long>>()
        /** Files the desk asked for, waiting for one of the [FolderSync.MAX_IN_FLIGHT] slots. */
        val sendQueue = ArrayDeque<String>()
        val sendActive = HashSet<String>()
        var manifest = HashMap<String, Entry>()
        /** Who put each item in (local knowledge, for "From <device>"). */
        val from = HashMap<String, Side>()
        /** The desk's last manifest: what it holds (path → sha256). */
        var remote = HashMap<String, String>()
        val conflicts = LinkedHashSet<String>()
        /** Files brought back because the computer changed them after they were deleted here (shown until the next change). */
        val restored = LinkedHashSet<String>()
        var lastSync: Long? = null
        var phase = Phase.WAITING
        var dirtyAt: Long? = null
        var scannedAt: Long? = null
        /** Scans in a row that found nothing new (see [BucketRescan]). */
        var quietScans = 0
        var onDesk = true
        /** The desk's limit for this Bucket (`pairs.limitBytes`). */
        var limit = FolderSync.MAX_BUCKET_BYTES
        var confirmedEmpty = false
        /** The files a scan found missing in one go, until a second scan names the same ones. */
        var shrinkSeen: Set<String>? = null
        var notSynced = emptyList<Pair<String, Skip>>()
        var storageFull = false
        val incoming = sortedMapOf<Int, List<Pair<String, Entry>>>()
        val toRequest = ArrayDeque<String>()
        val outstanding = LinkedHashSet<String>()
        /** Paths waiting out a retry backoff: not "up to date" meanwhile, and put back to be asked for when it ends. */
        /** Each path waiting to be tried again, with the wait that is running: an older one finds another's here and does nothing. */
        val backingOff = HashMap<String, Any>()
        /** Desk files not taken because another name here differs only in capitals. */
        val remoteClashes = LinkedHashSet<String>()
        /** Of the desk's own manifest, the later of two names differing only in capitals (dropped before planning). */
        var manifestClashes = emptySet<String>()
        val sending = HashMap<String, String>()
        var observer: ContentObserver? = null
        var adding: Pair<Int, Int>? = null
        /** From the last scan: each item's document id, for opening and thumbnails. */
        var documents = emptyMap<String, String>()
        /** Files moving now (path → how far), kept across a dropped link (they resume). */
        val tracks = HashMap<String, Track>()
        /** Files moved since the Bucket was last up to date, for "3 files synced". */
        val burst = HashSet<String>()
        /** Asked for at (elapsedRealtime), and tries per path: an outstanding request that goes quiet is retried. */
        val requestedAt = HashMap<String, Long>()
        val fetches = FetchTracker()
        /** Paths given up on after three failed fetches, with the content they were given up for: durable until the file changes or the person taps Retry. */
        val gaveUp = HashMap<String, String>()
        /** The entries of those paths (memory only), so Retry can ask for just them without a scan. */
        val gaveUpEntries = HashMap<String, Entry>()
        /** Paths whose receive is live in the transfer layer right now: never judged silent. */
        val receiving = HashSet<String>()
        /** Files refused for lack of room: asked for again when the free space rises (see [RoomHold]). */
        val roomHold = RoomHold()
        var userPaused = false
        /** Folders the desk holds. */
        var remoteDirs = emptySet<String>()
    }

    private class Track(val total: Long, val sending: Boolean, startedAt: Long) {
        var done = 0L
        var paused = false
        var at = startedAt
        val meter = SpeedMeter(startedAt)

        fun progress(now: Long) = Progress(done, total, meter.etaSeconds(total - done, now), meter.bytesPerSecond(now), paused)
    }

    /** When bytes of a Bucket file last moved, per desk: the wake lock's lease (renewed by progress, not by being synced). */
    private val lastMoved = java.util.concurrent.ConcurrentHashMap<String, Long>()

    /** Bucket bytes moved in the last 30 s: sync takes the work lease while it transfers. */
    fun moving(deviceId: String): Boolean = lastMoved[deviceId]?.let { SystemClock.elapsedRealtime() - it < 30_000L } == true

    private val buckets = LinkedHashMap<String, Live>()
    /** Whether the saved state has been read into [buckets] (on the worker). */
    @Volatile private var started = false
    private val ready = HashSet<String>()
    /** The phone asked the desk to turn the Bucket on: device → (tree, at). */
    private val asked = HashMap<String, Pair<String, Long>>()
    /** The desk asked: device → at. */
    private val offers = HashMap<String, Long>()
    /** P4: files this phone asked for: (device, path) → entry. */
    private val wanted = HashMap<Pair<String, String>, Entry>()
    private val cancelAdding = AtomicBoolean(false)
    /** The screen at the last tick: coming on starts the quick rescans again. */
    private var screenWasOn = true

    private val _views = MutableStateFlow<Map<String, BucketView>>(emptyMap())
    val views: StateFlow<Map<String, BucketView>> = _views

    // ---- lifecycle -------------------------------------------------------------------------------------------

    /** `start` runs once per process; an unpair that came first sets [app] but must not stop it. */
    private val startQueued = java.util.concurrent.atomic.AtomicBoolean(false)
    private val tickScheduled = java.util.concurrent.atomic.AtomicBoolean(false)

    @Synchronized
    fun start(context: Context) {
        if (!startQueued.compareAndSet(false, true)) return
        app = context.applicationContext
        worker.execute {
            load()
            started = true
            publish()
            buckets.values.forEach { live -> runCatching { tree(live)?.cleanTemps() } }
            File(app.cacheDir, "bucket-stash").listFiles()?.forEach { it.delete() }
        }
        // A tick that throws is recorded by the executor and the next one still runs (backing off while it keeps failing).
        if (tickScheduled.compareAndSet(false, true)) {
            worker.owner = { runCatching { worker.execute { tick() } } }
            worker.scheduleWithFixedDelay({ tick() }, 5, 5, TimeUnit.SECONDS)
        }
    }

    fun link(deviceId: String, up: Boolean) = worker.execute {
        if (up) {
            ready += deviceId
            val ids = if (deviceId in buckets) listOf(FolderSync.BUCKET_ID) else emptyList()
            send(deviceId, packet("pairs").apply { this["ids"] = ids })
            // The handshake is re-sent on every feature-ready: a link that came up late (after the 30 s
            // queue expired the first offer) still starts the Bucket, and a link that dropped before the
            // desk answered asks again.
            if (askedOffer(deviceId)) send(deviceId, packet("offer").apply {
                this["id"] = FolderSync.BUCKET_ID
                this["name"] = "DeskLink Bucket"
                this["bucket"] = true
            })
            buckets[deviceId]?.let { it.dirtyAt = 0; it.scannedAt = null; it.onDesk = true }
        } else {
            down(deviceId)
        }
        publish()
    }

    /** Whether this phone asked [deviceId] for a Bucket and has not been answered: the offer goes out again. */
    private fun askedOffer(deviceId: String) = BucketHandshake.resendOffer(asked.containsKey(deviceId), deviceId in buckets)

    private fun down(deviceId: String) {
        ready -= deviceId
        buckets[deviceId]?.let {
            it.phase = Phase.WAITING
            // Shown "Paused": each resumes from its checkpoint on the next connection.
            it.tracks.values.forEach { track -> track.paused = true }
            it.incoming.clear(); it.toRequest.clear(); it.outstanding.clear(); it.sending.clear(); it.sendQueue.clear(); it.sendActive.clear(); it.roomHold.clear(); it.storageFull = false
        }
        synchronized(wanted) { wanted.keys.removeAll { it.first == deviceId } }
    }

    // ---- the person's actions -----------------------------------------------------------------------------------

    /** "Turn on": keeps the grant; answers the desk's offer, or asks the desk (P1, `bucket: true`). */
    fun turnOn(context: Context, deviceId: String, tree: Uri): Boolean {
        if (!keepGrant(context, tree)) return false
        val computer = DeskLinkApplication.getInstance().getDevice(deviceId)?.name
        worker.execute {
            if (offers.remove(deviceId) != null) {
                buckets[deviceId] = Live(deviceId, tree.toString(), folderFor(deviceId, tree.toString(), computer)).also { it.dirtyAt = 0; watch(it) }
                save()
                send(deviceId, packet("accept").apply { this["id"] = FolderSync.BUCKET_ID })
            } else {
                asked[deviceId] = tree.toString() to SystemClock.elapsedRealtime()
                // Sent now only on a live link; otherwise feature-ready sends it (see link()), instead of
                // leaving it in a queue that expires after 30 s.
                if (deviceId in ready) send(deviceId, packet("offer").apply {
                    this["id"] = FolderSync.BUCKET_ID
                    this["name"] = "DeskLink Bucket"
                    this["bucket"] = true
                })
            }
            publish()
        }
        return true
    }

    /** [name], numbered when another computer's Bucket in [tree] already has that folder: two never share one. */
    private fun folderFor(deviceId: String, tree: String, name: String?): String? {
        if (name == null) return null
        val taken = buckets.values.filter { it.deviceId != deviceId && it.treeUri == tree }.mapNotNull { it.computer?.let(SafTree::folderName) }
        return SafTree.freeName(name, taken)
    }

    /** "Turn off": the Bucket stops on both sides; its files stay where they are. */
    fun turnOff(deviceId: String) = worker.execute {
        val live = buckets.remove(deviceId)
        val tree = live?.treeUri ?: asked.remove(deviceId)?.first ?: return@execute
        send(deviceId, packet("remove").apply { this["id"] = FolderSync.BUCKET_ID })
        live?.let(::unwatch)
        release(tree)
        save()
        publish()
    }

    /**
     * The computer was unpaired: its Bucket entry, the persisted permission to its folder and its watch are dropped. The
     * files in the folder are the person's and stay.
     */
    fun forgetPeer(context: Context, deviceId: String) {
        app = context.applicationContext
        worker.execute {
            val live = buckets.remove(deviceId)
            val tree = live?.treeUri ?: asked.remove(deviceId)?.first
            offers.remove(deviceId)
            ready -= deviceId
            synchronized(wanted) { wanted.keys.removeAll { it.first == deviceId } }
            live?.let(::unwatch)
            tree?.let(::release)
            // Not loaded yet (an unpair before start): saving the empty list would wipe the other computers' records, so the file is edited.
            val dropped = if (live != null || started) { save(); null } else dropRecord(deviceId)
            dropped?.let(::release)
            publish()
        }
    }

    enum class FixResult { OK, FAILED, OTHER_FOLDER }

    /**
     * "Fix" on a held Bucket: the person picked the folder again. [fresh] is decided when the banner was tapped (a missing folder:
     * [BucketFix.startsFresh]), never from the phase at the time this runs, which a link drop turns into WAITING. A revoked grant
     * ([fresh] false) must be given for the same folder, because its records are kept and a different folder would read as
     * "everything else was deleted". The grant is taken again, the folder watched and scanned, and the sync resumes.
     */
    fun fix(context: Context, deviceId: String, tree: Uri, fresh: Boolean): FixResult {
        val old = _views.value[deviceId]?.treeUri
        // A folder that is gone (deleted or moved, not merely a grant taken back) cannot be "chosen again": a different one is the
        // only way out, and it starts fresh like an emptied one, or Fix would refuse every folder but the one that no longer exists.
        val gone = !fresh && old != null && !BucketFix.sameTree(old, tree) && folderGone(context, Uri.parse(old))
        val startFresh = fresh || gone
        if (!startFresh && !BucketFix.sameTree(old, tree)) return FixResult.OTHER_FOLDER
        if (!keepGrant(context, tree)) return FixResult.FAILED
        worker.execute {
            val oldLive = buckets[deviceId]
            if (oldLive == null) {
                // Turned off or unpaired while the picker was open: the grant just taken is not kept.
                release(tree.toString())
                return@execute
            }
            val live = if (startFresh) Live(deviceId, tree.toString(), oldLive.computer).also { it.userPaused = oldLive.userPaused; it.lastSync = oldLive.lastSync } else oldLive
            val oldTree = oldLive.treeUri
            unwatch(oldLive)
            live.treeUri = tree.toString()
            live.phase = Phase.WAITING
            live.dirtyAt = 0
            live.scannedAt = null
            buckets[deviceId] = live
            synchronized(wanted) { wanted.keys.removeAll { it.first == deviceId } }
            watch(live)
            if (oldTree != live.treeUri) release(oldTree)
            save()
            publish()
        }
        return FixResult.OK
    }

    fun decline(deviceId: String) = worker.execute {
        offers.remove(deviceId) ?: return@execute
        send(deviceId, packet("decline").apply { this["id"] = FolderSync.BUCKET_ID })
        publish()
    }

    /** P6: "It's empty on purpose": the next scan may record the files as removed. */
    fun confirmEmpty(deviceId: String) = worker.execute {
        buckets[deviceId]?.let { it.confirmedEmpty = true; it.dirtyAt = 0 }
    }

    fun syncNow(deviceId: String) = worker.execute { buckets[deviceId]?.let { it.dirtyAt = 0; it.scannedAt = null } }

    /** What an add did, for one clear message. */
    data class AddResult(val added: Int = 0, val tooLarge: Int = 0, val bucketFull: Int = 0, val overAddLimit: Int = 0, val tooDeep: Int = 0, val failed: Int = 0, val cancelled: Boolean = false) {
        val leftOut get() = tooLarge + bucketFull + overAddLimit + tooDeep + failed
    }

    private fun bucketBytes(live: Live) = live.manifest.values.filter { !it.deleted && !it.dir }.sumOf { it.size }
    private fun bucketItems(live: Live) = live.manifest.values.count { !it.deleted }

    private class Source(val uri: Uri, val path: String, val dir: Boolean, val size: Long)

    /** Copies [uris] into [into] ("" = the top), with progress; [cancelAdd] stops between files. */
    fun add(deviceId: String, uris: List<Uri>, into: String = "", onDone: (AddResult) -> Unit) {
        cancelAdding.set(false)
        worker.execute {
            val live = buckets[deviceId] ?: return@execute onDone(AddResult(failed = uris.size))
            val tree = tree(live) ?: return@execute onDone(AddResult(failed = uris.size))
            val sources = uris.map { uri ->
                // One the sharing app no longer lets us read counts as failed when it is copied; the others still go.
                val (rawName, size) = runCatching {
                    app.contentResolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME, OpenableColumns.SIZE), null, null, null)?.use { c ->
                        if (c.moveToFirst()) (c.getString(0) ?: "File") to (if (c.isNull(1)) -1L else c.getLong(1)) else null
                    }
                }.getOrNull() ?: ((uri.lastPathSegment ?: "File") to -1L)
                Source(uri, join(into, safeName(rawName)), false, size)
            }
            onDone(copied(live, sources) { copyAll(live, tree, sources, extraTooDeep = 0) })
        }
    }

    /** Copies a whole picked folder (and its subfolders, empty ones too) into [into], within the depth limit. */
    fun addTree(deviceId: String, source: Uri, into: String = "", onDone: (AddResult) -> Unit) {
        cancelAdding.set(false)
        worker.execute {
            val live = buckets[deviceId] ?: return@execute onDone(AddResult(failed = 1))
            val tree = tree(live) ?: return@execute onDone(AddResult(failed = 1))
            val from = SafTree(app.contentResolver, source)
            val rootName = safeName(runCatching { DocumentsContract.getTreeDocumentId(source).substringAfterLast(':').substringAfterLast('/') }.getOrNull().orEmpty().ifBlank { "Folder" })
            val top = runCatching { uniquePath(tree, join(into, rootName)) }.getOrNull() ?: return@execute onDone(AddResult(failed = 1))
            val walked = runCatching { from.walk() }.getOrNull() ?: return@execute onDone(AddResult(failed = 1))
            val sources = mutableListOf(Source(source, top, true, 0))
            var tooDeep = 0
            for ((rel, item) in walked.entries.sortedBy { it.key }) {
                val path = "$top/$rel"
                if (FolderSync.skipReason(path, item.dir) == Skip.TOO_DEEP) { tooDeep++; continue }
                sources += Source(from.uri(item), path, item.dir, if (item.dir) 0 else item.size)
            }
            onDone(copied(live, sources) { copyAll(live, tree, sources, tooDeep, from) })
        }
    }

    /** The person hears how an add ended, whatever went wrong in it (the folder may be on a card that was taken out). */
    private fun copied(live: Live, sources: List<Source>, copy: () -> AddResult): AddResult = runCatching(copy).getOrElse {
        Log.w(TAG, "An add ended early: ${it.javaClass.simpleName}")
        live.adding = null
        live.dirtyAt = 0
        publish()
        AddResult(failed = sources.size)
    }

    private fun copyAll(live: Live, tree: SafTree, sources: List<Source>, extraTooDeep: Int, from: SafTree? = null): AddResult {
        val files = sources.filter { !it.dir }
        val dirs = sources.filter { it.dir }
        val admitted = FolderSync.admit(files.map { it.size.coerceAtLeast(0) }, bucketBytes(live), bucketItems(live) + dirs.size, live.limit)
        val wanted = admitted.accepted.map { files[it] }
        var added = 0
        var failed = 0
        val total = dirs.size + wanted.size
        var done = 0
        var cancelled = false
        fun step() { live.adding = done to total; publish() }
        for (d in dirs) {
            if (cancelAdding.get()) { cancelled = true; break }
            if (FolderSync.skipReason(d.path, true) == null) runCatching { tree.mkdirs(d.path) }
            done++
            step()
        }
        for (f in wanted) {
            if (cancelled || cancelAdding.get()) { cancelled = true; break }
            step()
            val ok = runCatching {
                val target = uniquePath(tree, f.path)
                app.contentResolver.openInputStream(f.uri)?.use { input -> tree.place(target, input, null) != null } ?: false
            }.onFailure { Log.w(TAG, "Could not add a file: ${it.javaClass.simpleName}") }.getOrDefault(false)
            if (ok) added++ else failed++
            done++
        }
        live.adding = null
        touched(live)
        publish()
        return AddResult(added, admitted.tooLarge, admitted.bucketFull, admitted.overAddLimit, extraTooDeep, failed, cancelled)
    }

    fun cancelAdd() = cancelAdding.set(true)

    private fun join(dir: String, name: String) = if (dir.isEmpty()) name else "$dir/$name"

    /** A pasted or shared text or link, saved as a file (F8b, ≤ 1 MiB). */
    fun addText(deviceId: String, text: String, into: String = "", onDone: (Boolean) -> Unit) = worker.execute {
        val live = buckets[deviceId]
        val tree = live?.let(::tree)
        val (name, bytes) = FolderSync.textItem(text, System.currentTimeMillis()) ?: return@execute onDone(false)
        if (tree == null || FolderSync.admit(listOf(bytes.size.toLong()), bucketBytes(live), bucketItems(live), live.limit).accepted.isEmpty()) return@execute onDone(false)
        val placed = runCatching { tree.place(uniquePath(tree, join(into, name)), bytes.inputStream(), null) }
            .onFailure { Log.w(TAG, "Could not add a text: ${it.javaClass.simpleName}") }.getOrNull()
        if (placed != null) touched(live)
        onDone(placed != null)
    }

    /** A shared file's name, made a valid single name (folders come from the picker, never from a name). */
    fun safeName(raw: String): String {
        val cleaned = raw.substringAfterLast('/').filter { it != '\\' && it != ':' && !it.isISOControl() }.trim().trimStart('.').trimEnd('.', ' ')
        var name = cleaned.ifBlank { "File" }
        while (name.toByteArray().size > FolderSync.MAX_SEGMENT_BYTES) name = name.dropLast(1)
        return name
    }

    /** [path], or "name (2).ext" beside it when taken (also when only the case differs). */
    private fun uniquePath(tree: SafTree, path: String): String {
        val dir = path.substringBeforeLast('/', "")
        val name = path.substringAfterLast('/')
        val taken = tree.find(dir)?.let { tree.names(it) }.orEmpty().map { FolderSync.foldName(it) }.toSet()
        return join(dir, uniqueName(name, taken))
    }

    /** Pure: [name], or "stem (2).ext" until it is not in [taken] (lower-case names). */
    fun uniqueName(name: String, taken: Set<String>): String {
        if (FolderSync.foldName(name) !in taken) return name
        val dot = name.lastIndexOf('.').takeIf { it > 0 } ?: name.length
        for (n in 2..999) {
            val candidate = name.substring(0, dot) + " ($n)" + name.substring(dot)
            if (FolderSync.foldName(candidate) !in taken && candidate.toByteArray().size <= FolderSync.MAX_SEGMENT_BYTES) return candidate
        }
        return name.substring(0, dot) + " " + UUID.randomUUID().toString().take(8) + name.substring(dot)
    }

    /** "Rename" a file or folder in place: the old path goes and the new one appears on both sides (found by hash). */
    fun rename(deviceId: String, path: String, newName: String, onDone: (Boolean) -> Unit) = worker.execute {
        val live = buckets[deviceId]
        val tree = live?.let(::tree)
        val target = safeName(newName)
        val item = tree?.find(path)
        val to = join(path.substringBeforeLast('/', ""), target)
        val ok = item != null && FolderSync.skipReason(to, item.dir) == null && !FolderSync.ignored(to, false) &&
            tree.find(to) == null && tree.rename(item, target)
        if (ok) touched(live)
        onDone(ok)
    }

    /** "New folder" at the top or inside a level-1 folder (hidden at level 2). */
    fun newFolder(deviceId: String, parent: String, name: String, onDone: (Boolean) -> Unit) = worker.execute {
        val live = buckets[deviceId]
        val tree = live?.let(::tree)
        val clean = safeName(name)
        val path = join(parent, clean)
        val ok = tree != null && FolderSync.skipReason(path, true) == null && tree.find(path) == null && bucketItems(live) < FolderSync.MAX_BUCKET_ITEMS && tree.mkdirs(path) != null
        if (ok) touched(live)
        onDone(ok)
    }

    /** W0: removing something that is arriving or queued cancels its transfer first. */
    private fun cancelTransfers(live: Live, path: String) {
        val prefix = "$path/"
        fun hit(p: String) = p == path || p.startsWith(prefix)
        live.toRequest.removeAll(::hit)
        live.sendQueue.removeAll(::hit)
        live.roomHold.forgetWhere(::hit)
        if (live.roomHold.isEmpty) live.storageFull = false
        val arriving = live.outstanding.filter(::hit)
        live.outstanding.removeAll(arriving.toSet())
        arriving.forEach { p ->
            synchronized(wanted) { wanted.remove(live.deviceId to p) }
            DeskLinkApplication.getInstance().webRtcCoordinator(live.deviceId)?.cancelBucketReceive(p)
        }
        // Being sent from here: ended in the transfer layer too (the computer then deletes it), not left to run to the end.
        (live.sendActive.filter(::hit) + live.sending.keys.filter(::hit)).toSet().forEach { p ->
            DeskLinkApplication.getInstance().webRtcCoordinator(live.deviceId)?.cancelBucketSend(p)
        }
        live.tracks.keys.removeAll(::hit)
        live.sending.keys.removeAll(::hit)
        live.sendActive.removeAll(::hit)
    }

    /** "Remove from both" for one or many items: transfers cancelled, deleted here (a folder as one item), tombstones follow. */
    fun remove(deviceId: String, paths: Collection<String>, onDone: (Int) -> Unit = {}) = worker.execute {
        val live = buckets[deviceId] ?: return@execute onDone(0)
        val tree = tree(live) ?: return@execute onDone(0)
        var removed = 0
        // A folder takes its children with it: only the topmost paths are deleted.
        val tops = paths.filter { p -> paths.none { it != p && p.startsWith("$it/") } }
        for (path in tops) {
            cancelTransfers(live, path)
            if (tree.find(path)?.let(tree::delete) != false) removed++
            live.conflicts.removeAll { it == path || it.startsWith("$path/") }
        }
        touched(live)
        publish()
        onDone(removed)
    }

    /** "Move to folder…": each item into [target] ("" = top). Items that would pass the depth limit or clash are refused (counted). */
    fun move(deviceId: String, paths: Collection<String>, target: String, onDone: (moved: Int, refused: Int) -> Unit) = worker.execute {
        val live = buckets[deviceId] ?: return@execute onDone(0, paths.size)
        val tree = tree(live) ?: return@execute onDone(0, paths.size)
        var moved = 0
        var refused = 0
        val tops = paths.filter { p -> paths.none { it != p && p.startsWith("$it/") } }
        for (path in tops) {
            val entry = live.manifest[path]
            val dir = entry?.dir == true
            val descendants = live.manifest.filter { (p, e) -> !e.deleted && p.startsWith("$path/") }.map { it.key to it.value.dir }
            val to = FolderSync.moveInto(target, path, dir, descendants)
            if (to == null || tree.find(to) != null || !tree.move(path, to)) refused++ else moved++
        }
        touched(live)
        onDone(moved, refused)
    }

    /** "Save a copy": the items are copied to a folder the person picks (files and folders, recursively). */
    fun saveCopy(deviceId: String, paths: Collection<String>, destination: Uri, onDone: (Int) -> Unit) = worker.execute {
        val live = buckets[deviceId] ?: return@execute onDone(0)
        val tree = tree(live) ?: return@execute onDone(0)
        val out = SafTree(app.contentResolver, destination)
        var copied = 0
        for (top in paths.filter { p -> paths.none { it != p && p.startsWith("$it/") } }) {
            val prefix = "$top/"
            val all = listOf(top) + live.manifest.filter { (p, e) -> !e.deleted && p.startsWith(prefix) }.keys.sorted()
            for (p in all) runCatching {
                val item = tree.find(p) ?: return@runCatching
                val rel = p.substringAfterLast('/', p).let { if (p == top) it else top.substringAfterLast('/') + "/" + p.removePrefix(prefix) }
                if (item.dir) out.mkdirs(rel) else if (tree.open(item)?.use { out.place(rel, it, null) } != null) copied++
            }.onFailure { Log.w(TAG, "Could not copy a file out: ${it.javaClass.simpleName}") }
        }
        onDone(copied)
    }

    /** A conflict copy: keep both, keep this phone's (it replaces the desk's), or keep the desk's (the copy goes). */
    enum class Resolve { BOTH, PHONE, DESK }

    fun resolve(deviceId: String, copy: String, how: Resolve) = worker.execute {
        val live = buckets[deviceId] ?: return@execute
        val tree = tree(live) ?: return@execute
        val original = Regex(" \\(conflict from .* \\d{4}-\\d{2}-\\d{2}\\)( \\d+)?").replace(copy, "")
        when (how) {
            Resolve.BOTH -> Unit
            Resolve.DESK -> tree.find(copy)?.let(tree::delete)
            Resolve.PHONE -> {
                val copyItem = tree.find(copy)
                if (copyItem != null && original != copy) {
                    tree.find(original)?.let(tree::delete)
                    tree.rename(copyItem, original)
                }
            }
        }
        live.conflicts -= copy
        touched(live)
        publish()
    }

    private fun computerOf(deviceId: String) = DeskLinkApplication.getInstance().getDevice(deviceId)?.name

    /**
     * Whether the folder behind [tree] no longer exists. A grant taken back (SecurityException) is not "gone": the folder is
     * there and must be chosen again; an unreadable answer from the provider other than that is.
     */
    private fun folderGone(context: Context, tree: Uri): Boolean = try {
        val children = DocumentsContract.buildChildDocumentsUriUsingTree(tree, DocumentsContract.getTreeDocumentId(tree))
        context.contentResolver.query(children, arrayOf(DocumentsContract.Document.COLUMN_DOCUMENT_ID), null, null, null)?.use { false } ?: true
    } catch (_: SecurityException) {
        false
    } catch (_: Exception) {
        true
    }

    private fun keepGrant(context: Context, tree: Uri) = runCatching {
        context.contentResolver.takePersistableUriPermission(tree, Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_GRANT_WRITE_URI_PERMISSION)
    }.isSuccess

    private fun release(tree: String) {
        if (buckets.values.any { it.treeUri == tree } || asked.values.any { it.first == tree }) return
        runCatching { app.contentResolver.releasePersistableUriPermission(Uri.parse(tree), Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_GRANT_WRITE_URI_PERMISSION) }
    }

    private fun stash() = File(app.cacheDir, "bucket-stash").apply { mkdirs() }

    // ---- the desk's packets -------------------------------------------------------------------------------------

    fun onPacket(deviceId: String, packet: NetworkPacket) {
        if (!limiter.allow(deviceId)) return
        worker.execute { runCatching { handle(deviceId, packet) }.onFailure { Log.w(TAG, "Bucket packet failed (${it.javaClass.simpleName})") } }
    }

    private fun handle(deviceId: String, packet: NetworkPacket) {
        val id = packet.getStringOrNull("id")
        val bucket = id == FolderSync.BUCKET_ID
        when (packet.getStringOrNull("op")) {
            "pairs" -> buckets[deviceId]?.let { live ->
                live.onDesk = FolderSync.BUCKET_ID in packet.getStringList("ids").orEmpty().take(64)
                live.limit = FolderSync.deskLimit(packet.getLong("limitBytes", 0L))
                if (!live.onDesk) live.phase = Phase.NOT_ON_DESK
            }
            "offer" -> when {
                // F8b: the Bucket is the only pair; any other offer is declined.
                !bucket || !packet.getBoolean("bucket", false) -> id?.takeIf { it.length in 1..64 }?.let { other ->
                    send(deviceId, packet("decline").apply { this["id"] = other })
                }
                deviceId in buckets -> send(deviceId, packet("accept").apply { this["id"] = FolderSync.BUCKET_ID })
                // Both turned it on at once: the phone's own ask already holds a folder.
                deviceId in asked -> {
                    val (tree, _) = asked.remove(deviceId)!!
                    buckets[deviceId] = Live(deviceId, tree, folderFor(deviceId, tree, computerOf(deviceId))).also { it.dirtyAt = 0; watch(it) }
                    save()
                    send(deviceId, packet("accept").apply { this["id"] = FolderSync.BUCKET_ID })
                }
                else -> {
                    offers[deviceId] = SystemClock.elapsedRealtime()
                    BucketNotice.show(app, deviceId)
                }
            }
            "accept" -> if (bucket) asked.remove(deviceId)?.let { (tree, _) ->
                buckets[deviceId] = Live(deviceId, tree, folderFor(deviceId, tree, computerOf(deviceId))).also { it.dirtyAt = 0; watch(it) }
                save()
            }
            "decline" -> if (bucket) asked.remove(deviceId)?.let { (tree, _) -> release(tree) }
            "remove" -> if (bucket) {
                buckets.remove(deviceId)?.let { unwatch(it); release(it.treeUri) }
                asked.remove(deviceId)?.let { release(it.first) }
                offers.remove(deviceId)
                save()
            }
            "manifest" -> if (bucket) onManifest(deviceId, packet)
            "request" -> if (bucket) onRequest(deviceId, packet)
        }
        publish()
    }

    private fun onManifest(deviceId: String, packet: NetworkPacket) {
        val live = buckets[deviceId] ?: return
        val parts = packet.getInt("parts", 0)
        val part = packet.getInt("part", 0)
        if (parts !in 1..FolderSync.MAX_PARTS || part !in 1..parts) return
        live.onDesk = true
        if (part == 1) live.incoming.clear()
        if (live.incoming.values.sumOf { it.size } >= FolderSync.MAX_MANIFEST_ENTRIES) return live.incoming.clear()
        live.incoming[part] = entries(packet.getJSONArray("entries") ?: JSONArray(), fromDesk = true, ids = ids(live.deviceId), known = { live.manifest[it]?.vv ?: Vv() })
        if (live.incoming.size != parts) return
        val received = FolderSync.takeManifest(live.incoming.values.flatten()).toMap()
        live.incoming.clear()
        // Manifest guard (W3 case clashes): of two live paths differing only in capitals the later one, and what is below it,
        // is dropped before planning, so nothing is requested, deleted or tombstoned for it. A tombstone stays as it is, and
        // so does an entry this phone already synced (kept untouched).
        val (remote, dropped) = FolderSync.guardManifest(received) { path -> live.manifest[path]?.deleted == false }
        live.manifestClashes = dropped
        if (live.phase == Phase.HELD_EMPTY) return
        live.remote = HashMap(remote.filterValues { !it.deleted && !it.dir }.mapValues { it.value.sha256 })
        live.remoteDirs = remote.filterValues { !it.deleted && it.dir }.keys
        live.sending.entries.removeAll { (path, sha) -> live.remote[path] == sha }
        applyPlan(live, remote)
    }

    /** Manifest entries, bounded and checked; the desk's are also filtered by the phone's own rules (P6, F8b). */
    private fun entries(array: JSONArray, fromDesk: Boolean, ids: Ids, known: (String) -> Vv = { Vv() }, stored: Int = STORED_VERSION): List<Pair<String, Entry>> = (0 until minOf(array.length(), FolderSync.MAX_MANIFEST_ENTRIES)).mapNotNull { i ->
        val o = array.optJSONObject(i) ?: return@mapNotNull null
        val path = o.opt("path") as? String ?: return@mapNotNull null
        val deleted = o.opt("deleted") == true
        val sha = (o.opt("sha256") as? String).orEmpty().lowercase()
        val size = (o.opt("size") as? Number)?.toLong() ?: return@mapNotNull null
        val mtime = (o.opt("mtime") as? Number)?.toLong() ?: return@mapNotNull null
        val dir = o.opt("dir") == true
        if (fromDesk && !FolderSync.takesIncoming(path, dir)) return@mapNotNull null
        val sane = FolderSync.validRelpath(path) && (deleted || dir || (FolderSync.validSha(sha) && size in 0..FolderSync.MAX_BUCKET_FILE_BYTES))
        if (!sane) return@mapNotNull null
        // A book of version 1 holds the legacy `vv`, re-keyed by this pair's ids (versioned, idempotent: P6 migration).
        val vv = if (stored < 2) o.optJSONObject("vv")?.let { j -> BucketVvWire.parseLegacyStored(j, ids) } else BucketVvWire.read(o, known(path), ids)
        path to Entry(if (dir) 0 else size, mtime, if (dir) "" else sha, deleted, vv ?: return@mapNotNull null, dir)
    }

    private fun applyPlan(live: Live, remote: Map<String, Entry>) {
        val tree = tree(live) ?: return
        val steps = FolderSync.plan(Side.PHONE, live.manifest, remote, DeviceHelper.getDeviceName(app), ids(live.deviceId))
        val downloads = mutableListOf<Pair<String, Entry>>()
        var rescan = false
        val clashing = live.manifestClashes.toMutableSet()
        for (step in steps) when (step) {
            is Step.Take -> live.manifest[step.path] = step.entry
            is Step.Bump -> live.manifest[step.path]?.let { live.manifest[step.path] = it.copy(vv = step.vv) }
            is Step.Delete -> {
                val old = live.manifest[step.path]
                if (old?.dir == true) {
                    // A folder goes only when empty once its files are gone; otherwise it stays and wins back.
                    val item = tree.find(step.path)
                    when {
                        item == null || (tree.isEmptyFolder(item) && tree.delete(item)) -> live.manifest[step.path] = step.entry
                        else -> live.manifest[step.path] = old.copy(vv = old.vv.max(step.entry.vv).bumped(ids(live.deviceId).phone))
                    }
                } else if (delete(tree, live, step.path)) live.manifest[step.path] = step.entry else rescan = true
            }
            is Step.Download -> if (step.entry.dir) {
                if (tree.mkdirs(step.path) != null) live.manifest[step.path] = step.entry else rescan = true
            } else if (tree.caseVariantOf(step.path) != null) clashing += step.path else {
                downloads += step.path to step.entry
                // Deleted here, edited on the computer meanwhile: the edit wins and comes back, and the tile says so.
                if (step.restored) live.restored += step.path
            }
            // A move within the Bucket (a rename on the desk): renamed here, no transfer.
            is Step.Move -> {
                val item = tree.find(step.from)
                if (item != null && unchanged(item, live.manifest[step.from]) && tree.find(step.to) == null && tree.caseVariantOf(step.to) == null && tree.move(step.from, step.to)) {
                    live.manifest[step.from] = step.tombstone
                    tree.find(step.to)?.let { placed -> live.manifest[step.to] = step.entry.copy(size = placed.size, mtime = placed.mtime) }
                    live.from[step.to] = live.from.remove(step.from) ?: Side.DESK
                } else {
                    downloads += step.to to step.entry
                    rescan = true
                }
            }
            // ponytail: a duplicate is fetched again rather than copied through SAF; correct, more bytes.
            is Step.Copy -> downloads += step.to to step.entry
            is Step.Rename -> {
                // P3: the phone's own version moves aside (" 2", " 3"… if taken); it reaches the desk as a new file.
                val item = tree.find(step.from)
                val target = freeName(tree, step.to)
                if (item == null || target == null || !unchanged(item, live.manifest[step.from]) || !tree.rename(item, target)) {
                    rescan = true
                } else {
                    live.conflicts += target
                    live.from[target] = Side.PHONE
                }
            }
            is Step.Conflict -> Unit
        }
        // Names the plan itself brings (moves, copies) that differ only in capitals: the first syncs, the later ones do not.
        val among = FolderSync.caseClashes(downloads.map { it.first })
        clashing += among
        downloads.removeAll { it.first in among }
        synchronized(wanted) {
            // All of it (at most [FolderSync.MAX_MANIFEST_ENTRIES]): a file asked for and not in here is refused when it comes.
            downloads.forEach { (path, entry) -> wanted[live.deviceId to path] = entry }
        }
        val before = live.remoteClashes.toSet()
        live.remoteClashes.clear()
        live.remoteClashes += clashing
        live.notSynced = live.notSynced.filterNot { it.second == Skip.CASE_CLASH && it.first in before } + clashing.sorted().map { it to Skip.CASE_CLASH }
        // Given up on, and the file has not changed since: not asked for again by a rescan (only Retry does that). A changed file is
        // a new chance; a path the plan no longer wants is forgotten.
        val wasGivenUp = FetchTracker.keepGivenUp(downloads.associate { it.first to it.second.sha256 }, live.gaveUp)
        live.gaveUpEntries.keys.retainAll(wasGivenUp)
        downloads.removeAll { it.first in wasGivenUp }
        synchronized(wanted) { wasGivenUp.forEach { wanted.remove(live.deviceId to it) } }
        live.notSynced = live.notSynced.filterNot { it.second == Skip.COULDNT_FETCH } + live.gaveUp.keys.sorted().map { it to Skip.COULDNT_FETCH }
        // A file held for room that the plan no longer wants (gone on the computer, changed): not asked for later.
        live.roomHold.retain(downloads.map { it.first }.toSet())
        if (live.roomHold.isEmpty) live.storageFull = false
        live.toRequest.clear()
        live.toRequest.addAll(downloads.map { it.first })
        live.outstanding.clear()
        // This plan asks for all that is missing: a wait begun before it would bring an older version of its file back.
        live.backingOff.clear()
        if (rescan) live.dirtyAt = SystemClock.elapsedRealtime()
        requestMore(live)
        settle(live)
        save()
    }

    private fun freeName(tree: SafTree, path: String): String? {
        if (tree.find(path) == null) return path
        val dot = path.lastIndexOf('.').takeIf { it > 0 } ?: path.length
        for (n in 2..20) {
            val candidate = path.substring(0, dot) + " $n" + path.substring(dot)
            if (FolderSync.validSegment(candidate) && tree.find(candidate) == null) return candidate
        }
        return null
    }

    private fun unchanged(item: SafTree.Item?, entry: Entry?) = when {
        entry == null || entry.deleted -> item == null
        entry.dir -> item != null && item.dir
        else -> item != null && item.size == entry.size && item.mtime == entry.mtime
    }

    private fun delete(tree: SafTree, live: Live, path: String): Boolean {
        val item = tree.find(path) ?: return true
        return unchanged(item, live.manifest[path]) && tree.delete(item)
    }

    private fun requestMore(live: Live) {
        if (live.userPaused) return
        // F8c: two files in flight at a time; the rest wait their turn.
        val batch = FolderSync.nextBatch(live.toRequest.toList(), live.outstanding.size)
        val asked = SystemClock.elapsedRealtime()
        batch.forEach { live.toRequest.remove(it); live.outstanding += it; live.requestedAt[it] = asked }
        if (batch.isNotEmpty()) send(live.deviceId, packet("request").apply { this["id"] = FolderSync.BUCKET_ID; this["paths"] = batch })
    }

    /**
     * Every Bucket receive that ends without the file (refused, failed, cancelled; the transfer layer says so) comes here: the slot is
     * freed at once, the path is asked for again after a backoff, and after three tries it is listed as "couldn't fetch".
     */
    fun receiveEnded(deviceId: String, path: String) {
        worker.execute {
            val live = buckets[deviceId] ?: return@execute
            retryFetch(live, path)
            publish()
        }
    }

    /** The transfer layer accepted a Bucket receive for [path] (it is live until it ends): not to be judged silent meanwhile. */
    fun receiveStarted(deviceId: String, path: String) {
        worker.execute { buckets[deviceId]?.receiving?.add(path) }
    }

    /**
     * "Retry" on the files that could not be fetched: just those paths are asked for again (no tree scan) when their entries are
     * known; otherwise the next scan finds them. Clears the durable give-up.
     */
    fun retryGaveUp(deviceId: String) {
        worker.execute {
            val live = buckets[deviceId] ?: return@execute
            val paths = live.gaveUp.keys.toList()
            paths.forEach { path ->
                val entry = live.gaveUpEntries[path]
                live.gaveUp.remove(path); live.gaveUpEntries.remove(path); live.fetches.forget(path)
                live.notSynced = live.notSynced.filterNot { it.first == path && it.second == Skip.COULDNT_FETCH }
                if (entry != null) {
                    synchronized(wanted) { wanted[deviceId to path] = entry }
                    live.toRequest.add(path)
                } else {
                    live.dirtyAt = SystemClock.elapsedRealtime()
                }
            }
            requestMore(live)
            save()
            publish()
        }
    }

    private fun retryFetch(live: Live, path: String) {
        live.outstanding -= path
        live.requestedAt.remove(path)
        live.receiving.remove(path)
        live.tracks.remove(path)
        val entry = synchronized(wanted) { wanted.remove(live.deviceId to path) }
        // Refused for lack of room: not a failure. It waits (no tries counted, no deadline) until the free space rises.
        when (val decision = if (live.roomHold.holds(path)) null else live.fetches.failed(path)) {
            null -> Unit
            FetchTracker.Decision.GiveUp -> {
                live.notSynced = live.notSynced.filter { it.first != path } + (path to Skip.COULDNT_FETCH)
                if (entry != null) { live.gaveUp[path] = entry.sha256; live.gaveUpEntries[path] = entry }
                save()
            }
            is FetchTracker.Decision.Retry -> {
                val wait = Any()
                live.backingOff[path] = wait
                // After the backoff the path is asked for again itself: a rescan finds the phone's manifest unchanged and the desk
                // sends nothing, so the dirty flag alone never re-requested it (and Bucket then read "up to date").
                val scheduled = runCatching {
                    worker.schedule({
                        if (buckets[live.deviceId] !== live || live.backingOff[path] !== wait) return@schedule
                        live.backingOff.remove(path)
                        if (entry != null) {
                            synchronized(wanted) { wanted[live.deviceId to path] = entry }
                            live.toRequest.add(path)
                            live.phase = Phase.SYNCING
                            requestMore(live)
                        } else {
                            live.dirtyAt = SystemClock.elapsedRealtime()
                        }
                        publish()
                    }, decision.afterMs, TimeUnit.MILLISECONDS)
                }
                if (scheduled.isFailure) live.backingOff -= path
            }
        }
        // The next file does not wait on this one.
        requestMore(live)
        if (live.toRequest.isEmpty() && live.outstanding.isEmpty()) settle(live)
    }

    private fun settle(live: Live) {
        live.phase = if (live.toRequest.isEmpty() && live.outstanding.isEmpty() && live.backingOff.isEmpty()) {
            live.lastSync = System.currentTimeMillis()
            Phase.UP_TO_DATE
        } else {
            Phase.SYNCING
        }
    }

    /** P4: the desk asks for files; each is queued and sent two at a time unless it changed or vanished meanwhile. */
    private fun onRequest(deviceId: String, packet: NetworkPacket) {
        val live = buckets[deviceId]?.takeIf { !it.userPaused } ?: return
        val tree = tree(live) ?: return
        for (path in packet.getStringList("paths").orEmpty().take(FolderSync.REQUEST_PATHS)) {
            val entry = live.manifest[path]?.takeIf { !it.deleted && !it.dir } ?: continue
            if (path in live.sendQueue || path in live.sendActive) continue
            val item = tree.find(path)
            if (item == null || !unchanged(item, entry)) {
                live.dirtyAt = SystemClock.elapsedRealtime()
                continue
            }
            if (live.sending.size < FolderSync.MAX_OUTSTANDING) live.sending[path] = entry.sha256
            live.sendQueue += path
        }
        pumpSends(live)
    }

    private fun pumpSends(live: Live) {
        val device = DeskLinkApplication.getInstance().getDevice(live.deviceId) ?: return
        val tree = tree(live) ?: return
        val deviceId = live.deviceId
        while (live.sendActive.size < FolderSync.MAX_IN_FLIGHT && live.sendQueue.isNotEmpty() && !live.userPaused) {
            val path = live.sendQueue.removeFirst()
            val entry = live.manifest[path]?.takeIf { !it.deleted && !it.dir } ?: continue
            val item = tree.find(path)
            // A file that changed while queued restarts through the next scan ("changed, sending again").
            if (item == null || !unchanged(item, entry)) { live.sending.remove(path); live.dirtyAt = SystemClock.elapsedRealtime(); continue }
            live.sendActive += path
            device.sendBulk(NetworkPacket(DeskLinkProtocol.PACKET_TYPE_SHARE_REQUEST).apply {
                this["filename"] = path.substringAfterLast('/')
                this["folder"] = FolderSync.BUCKET_ID
                this["relpath"] = path
                this["mtime"] = entry.mtime
                this["contentSha256"] = entry.sha256
                // Read in place from the Bucket folder, a block at a time (no copy, re-read after a lost link).
                payload = NetworkPacket.Payload(entry.size).also { it.source = org.desklink.mobile.webrtc.UriFileSource(app, tree.uri(item)) }
            }, object : Device.SendPacketStatusCallback() {
                override fun onPayloadProgressChanged(percent: Int) = progress(deviceId, path, entry.size * percent.coerceIn(0, 100) / 100, entry.size, sending = true)

                override fun onSuccess() = worker.execute { live.sendActive.remove(path); finished(live, path); pumpSends(live); publish() }

                override fun onFailure(e: Throwable) {
                    Log.w(TAG, "A Bucket file was not sent: ${e.javaClass.simpleName}")
                    // A dropped link pauses it (it resumes from the checkpoint); anything else ends it.
                    val resuming = e is org.desklink.mobile.webrtc.TransferResumingException
                    worker.execute {
                        live.sendActive.remove(path)
                        if (resuming) live.tracks[path]?.paused = true else { live.sending.remove(path); live.tracks.remove(path) }
                        pumpSends(live)
                        publish()
                    }
                }
            })
            progress(deviceId, path, 0, entry.size, sending = true)
        }
    }

    // ---- progress -------------------------------------------------------------------------------------------------

    private val lastPosted = java.util.concurrent.ConcurrentHashMap<Pair<String, String>, Long>()
    @Volatile private var publishQueued = false
    private var lastPublishAt = 0L

    /**
     * How far a Bucket file has moved (from the transfer manager's chunks and acknowledgements, on
     * their threads). Posted to the worker at most [BucketProgress.UPDATE_EVERY_MS] apart per file.
     */
    fun progress(deviceId: String, path: String, done: Long, total: Long, sending: Boolean) {
        val now = SystemClock.elapsedRealtime()
        if (done < total) lastMoved[deviceId] = now
        val key = deviceId to path
        val last = lastPosted[key]
        if (last != null && now - last < BucketProgress.UPDATE_EVERY_MS && done < total && done > 0) return
        lastPosted[key] = now
        worker.execute {
            val live = buckets[deviceId] ?: return@execute
            val track = live.tracks.getOrPut(path) { Track(total, sending, now) }
            track.done = done.coerceIn(0, total)
            track.at = now
            track.paused = false
            track.meter.update(track.done, now)
            live.burst += path
            publishSoon()
        }
    }

    private fun finished(live: Live, path: String) {
        live.tracks.remove(path)
        lastPosted.remove(live.deviceId to path)
        live.burst += path
    }

    /** At most 4 state emits a second, from the worker. */
    private fun publishSoon() {
        val wait = BucketProgress.UPDATE_EVERY_MS - (SystemClock.elapsedRealtime() - lastPublishAt)
        if (wait <= 0) return publish()
        if (publishQueued) return
        publishQueued = true
        worker.schedule({ publishQueued = false; publish() }, wait, TimeUnit.MILLISECONDS)
    }

    /** "Pause sync" / "Resume": nothing is requested or sent while paused; what is moving finishes. */
    fun setPaused(deviceId: String, paused: Boolean) = worker.execute {
        val live = buckets[deviceId] ?: return@execute
        live.userPaused = paused
        if (!paused) {
            live.dirtyAt = 0
            // The computer's requests were refused meanwhile: the list goes again, and it asks for what it still lacks.
            live.scannedAt = null
            requestMore(live)
            pumpSends(live)
        }
        publish()
    }

    // ---- files the desk sends --------------------------------------------------------------------------------

    /** The transfer manager asks before accepting a synced file (P4): asked for, same content, and room for it. */
    fun accepts(deviceId: String, ref: FolderRef, sha256: String, size: Long): Boolean {
        if (ref.folder != FolderSync.BUCKET_ID) return false
        val entry = synchronized(wanted) { wanted[deviceId to ref.relpath] }?.takeIf { it.sha256.equals(sha256, true) && it.size == size }
        if (entry == null) return false
        if (!FolderSync.enoughSpace(freeSpace(), size)) {
            worker.execute { buckets[deviceId]?.let { it.storageFull = true; it.roomHold.hold(ref.relpath, entry) }; publish() }
            return false
        }
        return true
    }

    /** The room on the phone's storage; a test replaces it. */
    @Volatile
    internal var freeSpace: () -> Long = {
        runCatching { minOf(StatFs(app.cacheDir.path).availableBytes, StatFs(android.os.Environment.getExternalStorageDirectory().path).availableBytes) }.getOrDefault(Long.MAX_VALUE)
    }

    /** A requested file arrived at [partial]; it is moved aside now and placed on the worker. */
    fun arrived(deviceId: String, ref: FolderRef, partial: File, sha256: String, size: Long) {
        val stash = File(stash(), UUID.randomUUID().toString())
        setAside(partial, stash)
        worker.execute {
            try {
                runCatching { place(deviceId, ref, stash, sha256, size) }.onFailure {
                    Log.w(TAG, "A received Bucket file could not be placed (${it.javaClass.simpleName})")
                    // Not a silent hole: nothing is outstanding for it now, and the next scan re-plans (the file is still missing here).
                    buckets[deviceId]?.let { live -> retryFetch(live, ref.relpath) }
                    publish()
                }
            } finally {
                stash.delete()
            }
        }
    }

    /** Thrown, not swallowed: the receiver then tells the sender it failed, instead of `complete` for a file nobody has. */
    internal fun setAside(partial: File, stash: File) {
        if (!partial.renameTo(stash)) throw java.io.IOException("The Bucket file could not be set aside")
    }

    private fun place(deviceId: String, ref: FolderRef, stash: File, sha256: String, size: Long) {
        // Taken only by the version asked for: an older one that arrives late leaves the newer request standing.
        val key = deviceId to ref.relpath
        val entry = synchronized(wanted) { wanted[key]?.takeIf { it.sha256.equals(sha256, true) && it.size == size }?.also { wanted.remove(key) } }
        val live = buckets[deviceId] ?: return
        if (entry == null) {
            live.receiving.remove(ref.relpath)
            return
        }
        live.outstanding -= ref.relpath
        live.requestedAt.remove(ref.relpath)
        live.receiving.remove(ref.relpath)
        live.gaveUp.remove(ref.relpath); live.gaveUpEntries.remove(ref.relpath)
        live.fetches.succeeded(ref.relpath)
        finished(live, ref.relpath)
        live.roomHold.forget(ref.relpath)
        live.storageFull = !live.roomHold.isEmpty
        val tree = tree(live)
        val existing = tree?.find(ref.relpath)
        val placed = if (tree != null && unchanged(existing, live.manifest[ref.relpath])) tree.place(ref.relpath, stash, existing) else null
        if (placed != null) {
            live.manifest[ref.relpath] = entry.copy(size = placed.size, mtime = placed.mtime)
            live.from[ref.relpath] = Side.DESK
        } else if (tree != null && ref.relpath in tree.caseClashes) {
            // Not synced, and not asked for again: reported as such until the other name goes.
            live.remoteClashes += ref.relpath
            live.notSynced = live.notSynced.filter { it.first != ref.relpath } + (ref.relpath to Skip.CASE_CLASH)
        } else {
            live.dirtyAt = SystemClock.elapsedRealtime()
        }
        requestMore(live)
        if (live.toRequest.isEmpty() && live.outstanding.isEmpty()) {
            settle(live)
            save()
            sendManifest(live)
        }
        publish()
    }

    // ---- scanning ---------------------------------------------------------------------------------------------

    private fun tick() {
        // Verified files kept because the phone was full are saved again once there is room (no tap), even with no Bucket.
        if (org.desklink.mobile.plugins.share.UnpublishedFiles.waitingForRoom) {
            org.desklink.mobile.helpers.ThreadHelper.execute { runCatching { org.desklink.mobile.plugins.share.UnpublishedFiles.retryWhereRoom(app, org.desklink.mobile.plugins.share.DeviceStorageDestination(app)) } }
        }
        // Nothing to look after (no Bucket, no link, no offer waiting): the 5 s tick costs nothing and publishes nothing.
        if (buckets.isEmpty() && ready.isEmpty() && offers.isEmpty() && asked.isEmpty()) return
        // A link that dropped: sync stops until the next feature-ready.
        ready.filter { DeskLinkApplication.getInstance().getDevice(it)?.hasActiveWebRtcFeatureTransport != true }.forEach(::down)
        val now = SystemClock.elapsedRealtime()
        offers.entries.removeAll { now - it.value > OFFER_LAPSES_MS }
        asked.entries.removeAll { (_, v) -> (now - v.second > OFFER_LAPSES_MS).also { if (it) release(v.first) } }
        val screenOn = app.getSystemService(PowerManager::class.java)?.isInteractive != false
        if (screenOn && !screenWasOn) buckets.values.forEach { it.quietScans = 0 }
        screenWasOn = screenOn
        var changed = offers.isNotEmpty() || asked.isNotEmpty()
        for (live in buckets.values) {
            if (live.deviceId !in ready || !live.onDesk) continue
            val every = BucketRescan.every(screenOn, live.quietScans)
            val due = live.dirtyAt?.let { now - it >= SETTLE_MS } == true || live.scannedAt?.let { now - it >= every } != false
            // A scan that found nothing and left what is shown as it was publishes nothing (the quick rescans stay cheap).
            if (due) {
                val shown = live.phase to live.notSynced
                rescan(live)
                if (live.quietScans == 0 || shown != (live.phase to live.notSynced)) changed = true
            }
            // A request nothing has been heard of for two minutes is lost: freed and asked for again (or given up).
            // (Never while the person has paused the sync, and never for a receive that is live: the transfer layer has no deadline.)
            val quiet = if (live.userPaused) emptyList() else FetchTracker.silent(live.outstanding - live.receiving - live.tracks.keys, live.requestedAt, live.tracks.mapValues { it.value.at }, now)
            if (quiet.isNotEmpty()) { quiet.forEach { retryFetch(live, it) }; changed = true }
            if (live.tracks.isNotEmpty() || live.outstanding.isNotEmpty() || live.sendActive.isNotEmpty()) changed = true
            if (!live.roomHold.isEmpty && !live.userPaused) {
                val again = live.roomHold.risen(freeSpace())
                if (again.isNotEmpty()) {
                    synchronized(wanted) { again.forEach { (path, entry) -> wanted[live.deviceId to path] = entry } }
                    again.forEach { (path, _) -> if (path !in live.toRequest && path !in live.outstanding) live.toRequest.add(path) }
                    if (live.roomHold.isEmpty) live.storageFull = false
                    requestMore(live)
                    changed = true
                }
            }
        }
        // Only when something moved or was scanned: an idle Bucket builds no views every five seconds.
        if (changed) publish()
    }

    private fun rescan(live: Live) {
        val first = live.scannedAt == null
        live.dirtyAt = null
        val now0 = SystemClock.elapsedRealtime()
        live.scannedAt = now0
        val tree = tree(live) ?: return
        live.phase = Phase.SCANNING
        val scan = runCatching { tree.scan() }.getOrElse { error ->
            if (error is SafListingException) {
                // A listing that failed is not an empty folder: nothing is tombstoned; looked at again shortly.
                live.phase = Phase.LISTING_FAILED
                live.dirtyAt = now0 + LISTING_RETRY_MS - SETTLE_MS
            } else {
                // Not the same as a grant that is gone: say which, so a folder that is chosen again and still refused can be told apart.
                Log.w(TAG, "Bucket scan refused (${error.javaClass.simpleName}: ${error.message?.take(120)})")
                live.phase = Phase.NO_ACCESS
            }
            return
        }
        // W3 case clashes: the first name in UTF-8 byte order syncs; the others, and what is below a left-out folder, never
        // enter the manifest and are never offered (listed as not synced).
        val clashes = FolderSync.caseClashes(scan.found.keys)
        live.notSynced = scan.skipped + clashes.sorted().map { it to Skip.CASE_CLASH } + (live.remoteClashes + live.manifestClashes).sorted().map { it to Skip.CASE_CLASH }
        val found = scan.found.filterKeys { !FolderSync.isLeftOut(it, clashes) }
        live.documents = found.mapValues { it.value.documentId }
        val settling = mutableSetOf<String>()
        val stats = HashMap<String, Stat>()
        for ((path, item) in found) {
            val stat = Stat(item.size, item.mtime, item.dir)
            val known = live.manifest[path]
            // A new or changed file is taken once its size and time hold for two seconds (another app may be writing it).
            if (!item.dir && (known == null || known.deleted || known.dir || known.size != item.size || known.mtime != item.mtime)) {
                val before = live.seen[path]
                if (before?.first != stat) {
                    live.seen[path] = stat to now0
                    settling += path
                    continue
                }
                if (!FolderSync.settled(before, stat, now0)) { settling += path; continue }
            }
            stats[path] = stat
        }
        live.seen.keys.retainAll(found.keys)
        if (settling.isNotEmpty()) live.dirtyAt = now0 + FolderSync.WRITE_SETTLE_MS - BucketEngine.SETTLE_MS
        // W0: a Bucket that had files and now scans empty (folder deleted, card out, grant revoked) is held, never tombstoned.
        if (FolderSync.holdEmpty(live.manifest, stats, live.confirmedEmpty) && settling.isEmpty()) {
            live.phase = Phase.HELD_EMPTY
            return
        }
        live.confirmedEmpty = false
        // A path already synced that now loses a clash is kept as it is, never tombstoned.
        val leftOutSynced = live.manifest.filter { (path, entry) -> !entry.deleted && path !in found && FolderSync.isLeftOut(path, clashes) }.keys
        val keep = live.toRequest.toSet() + live.outstanding + settling.filter { live.manifest[it]?.deleted == false } + leftOutSynced +
            FolderSync.unseenWhenTruncated(live.manifest, found.keys, scan.truncated)
        // Many files "gone" at once is more likely a partial listing than that many deletions: held until a second scan
        // names the same missing files.
        val expected = live.manifest.filter { (path, entry) -> !entry.deleted && path !in keep }.keys
        val missing = FolderSync.suspiciousShrink(expected, found.keys)
        if (missing != null && live.shrinkSeen != missing) {
            live.shrinkSeen = missing
            live.phase = Phase.LISTING_FAILED
            live.dirtyAt = now0 + LISTING_RETRY_MS - SETTLE_MS
            return
        }
        live.shrinkSeen = null
        val before = live.manifest.filterValues { !it.deleted }.keys
        val changed = FolderSync.applyScan(Side.PHONE, live.manifest, stats, { path -> found[path]?.let(tree::sha256) }, System.currentTimeMillis(), keep, ids(live.deviceId))
        live.quietScans = if (changed || settling.isNotEmpty()) 0 else live.quietScans + 1
        live.manifest.filterValues { !it.deleted }.keys.filter { it !in before && it !in live.from }.forEach { live.from[it] = Side.PHONE }
        live.from.keys.retainAll(live.manifest.keys)
        live.conflicts.retainAll(found.keys)
        live.restored.retainAll(found.keys)
        live.phase = when {
            live.manifest.values.count { !it.deleted } >= FolderSync.MAX_BUCKET_ITEMS -> Phase.TOO_MANY
            live.toRequest.isEmpty() && live.outstanding.isEmpty() && live.backingOff.isEmpty() -> Phase.UP_TO_DATE.also { live.lastSync = live.lastSync ?: System.currentTimeMillis() }
            else -> Phase.SYNCING
        }
        if (changed) save()
        if (changed || first) sendManifest(live)
    }

    private fun tree(live: Live): SafTree? {
        val uri = Uri.parse(live.treeUri)
        val granted = app.contentResolver.persistedUriPermissions.any { it.uri == uri && it.isReadPermission && it.isWritePermission }
        if (!granted) {
            Log.w(TAG, "Bucket folder has no persisted read and write grant (${app.contentResolver.persistedUriPermissions.size} grants held)")
            live.phase = Phase.NO_ACCESS
            return null
        }
        // One Bucket per computer: its own folder inside the picked one (a state saved before that keeps the root).
        // An old Bucket in the root leaves the other computers' folders inside it alone.
        val others = if (live.computer != null) emptySet() else folders[live.treeUri].orEmpty().toSet()
        return SafTree(app.contentResolver, uri, live.computer?.let(SafTree::folderName), others)
    }

    /** Something the person just did in the Bucket (our own, finished writes): looked at now, not at the next 5 s tick, and sent on. */
    private fun touched(live: Live?) {
        live ?: return
        live.dirtyAt = SystemClock.elapsedRealtime() - SETTLE_MS
        worker.execute { tick() }
    }

    private fun watch(live: Live) {
        if (live.observer != null) return
        val uri = Uri.parse(live.treeUri)
        val observer = object : ContentObserver(null) {
            override fun onChange(selfChange: Boolean) {
                worker.execute { buckets[live.deviceId]?.dirtyAt = SystemClock.elapsedRealtime() }
                // Looked at when the folder has been quiet for the settle time, not at the next 5 s tick.
                worker.schedule({ tick() }, SETTLE_MS, TimeUnit.MILLISECONDS)
            }
        }
        runCatching {
            app.contentResolver.registerContentObserver(DocumentsContract.buildChildDocumentsUriUsingTree(uri, DocumentsContract.getTreeDocumentId(uri)), true, observer)
            live.observer = observer
        }
    }

    private fun unwatch(live: Live) {
        live.observer?.let { runCatching { app.contentResolver.unregisterContentObserver(it) } }
        live.observer = null
    }

    // ---- wire --------------------------------------------------------------------------------------------------

    private fun packet(op: String) = NetworkPacket(DeskLinkProtocol.PACKET_TYPE_FOLDERS).apply { this["op"] = op }

    /**
     * Every Bucket packet takes the same (bulk) lane, so a `remove` or `decline` can never overtake the
     * `manifest` queued ahead of it for the same pair.
     */
    private fun send(deviceId: String, packet: NetworkPacket) {
        DeskLinkApplication.getInstance().getDevice(deviceId)?.sendBulk(packet)
    }

    private fun sendManifest(live: Live) {
        if (live.deviceId !in ready) return
        manifestPackets(FolderSync.BUCKET_ID, live.manifest, ids(live.deviceId), modern(live.deviceId)).forEach { DeskLinkApplication.getInstance().getDevice(live.deviceId)?.sendBulk(it) }
    }

    /** P2: the whole manifest, split so each packet stays under the budget. */
    fun manifestPackets(id: String, manifest: Map<String, Entry>, ids: Ids = Ids.LEGACY, modern: Boolean = false): List<NetworkPacket> {
        val parts = mutableListOf(JSONArray())
        var size = 0
        for ((path, e) in manifest.toSortedMap()) {
            val value = entryJson(path, e, ids, modern)
            val length = value.toString().toByteArray().size + 1
            if (size + length > FolderSync.PACKET_BUDGET - 512) {
                parts += JSONArray()
                size = 0
            }
            size += length
            parts.last().put(value)
        }
        val count = minOf(parts.size, FolderSync.MAX_PARTS)
        return parts.take(count).mapIndexed { index, entries ->
            packet("manifest").apply {
                this["id"] = id
                this["part"] = index + 1
                this["parts"] = count
                this["entries"] = entries
            }
        }
    }

    private fun entryJson(path: String, e: Entry, ids: Ids, modern: Boolean) =
        BucketVvWire.put(JSONObject().put("path", path).put("size", e.size).put("mtime", e.mtime).put("sha256", e.sha256), e.vv, ids, modern)
            .apply { if (e.deleted) put("deleted", true); if (e.dir) put("dir", true) }

    /** This pair's ids: the peer is the "desk" of the vector, this device the "phone". */
    private fun ids(peer: String) = Ids(peer, runCatching { DeviceHelper.getDeviceId(app) }.getOrNull() ?: "phone")

    /** Whether [peer] said it reads `vv2` (a peer with no caps, or not yet known, is old and gets both). */
    private fun modern(peer: String) = DeskLinkApplication.getInstance().getDevice(peer)?.deviceInfo?.caps?.contains(BucketVvWire.CAP) == true

    // ---- storage (atomic, versioned, unreadable file kept aside) ---------------------------------------------

    private fun load() {
        val file = AtomicFile(File(app.filesDir, STATE_FILE))
        if (!file.baseFile.exists()) return
        val json = runCatching {
            JSONObject(String(file.readFully(), Charsets.UTF_8)).also { require(it.optInt("version", 1) <= STORED_VERSION) { "newer" } }
        }.getOrElse {
            Log.w(TAG, "The Bucket's state could not be read (${it.javaClass.simpleName}); set aside")
            file.baseFile.renameTo(File(file.baseFile.path + ".unreadable"))
            return
        }
        readFolders(json)
        val array = json.optJSONArray("buckets") ?: return
        val stored = json.optInt("version", 1)
        for (i in 0 until minOf(array.length(), 16)) {
            val o = array.optJSONObject(i) ?: continue
            val deviceId = o.optString("deviceId").takeIf(String::isNotEmpty) ?: continue
            val live = Live(deviceId, o.optString("treeUri").takeIf(String::isNotEmpty) ?: continue, o.optString("computer").takeIf(String::isNotEmpty))
            live.lastSync = o.optLong("lastSync").takeIf { it > 0 }
            live.manifest = HashMap(entries(o.optJSONArray("entries") ?: JSONArray(), fromDesk = false, ids = ids(deviceId), stored = stored).toMap())
            o.optJSONObject("from")?.let { f -> f.keys().forEach { k -> if (k in live.manifest) live.from[k] = if (f.optString(k) == "desk") Side.DESK else Side.PHONE } }
            o.optJSONObject("gaveUp")?.let { g -> g.keys().asSequence().take(200).forEach { k -> live.gaveUp[k] = g.optString(k) } }
            o.optJSONArray("conflicts")?.let { c -> (0 until minOf(c.length(), 200)).forEach { live.conflicts += c.optString(it) } }
            buckets[deviceId] = live
            rememberFolder(live.treeUri, live.computer)
            watch(live)
        }
        // P6: the re-keyed book is written back as version 2 (idempotent; nothing but the vectors changes).
        if (stored < 2 && buckets.isNotEmpty()) save()
    }

    @androidx.annotation.VisibleForTesting
    internal val isStarted get() = started

    /** A test's way to make the engine look freshly started (state read) or not started yet, on the worker, before what the test does next. */
    @androidx.annotation.VisibleForTesting
    internal fun resetForTest(context: Context, loaded: Boolean) {
        app = context.applicationContext
        startQueued.set(false)
        worker.execute {
            buckets.clear()
            folders.clear()
            started = false
            if (loaded) load()
            started = loaded
        }
    }

    /** A screenshot test's way to put views on screen without a running engine. */
    @androidx.annotation.VisibleForTesting
    internal fun setViewsForTest(views: Map<String, BucketView>) { _views.value = views }

    /**
     * Every folder ever given to a computer's Bucket, by picked folder. A Bucket that lives in the root of the same folder (a
     * state from before each had its own) leaves them alone also after that computer's Bucket was turned off: it took the
     * leftover folder for its own files, and sent one computer's files to the other.
     */
    private val folders = HashMap<String, MutableSet<String>>()

    private fun rememberFolder(tree: String, computer: String?) {
        if (!computer.isNullOrEmpty()) folders.getOrPut(tree) { sortedSetOf() } += SafTree.folderName(computer)
    }

    /** Removes [deviceId]'s record from the saved state without loading it (the files in its folder are not touched). */
    @androidx.annotation.VisibleForTesting
    internal fun dropRecord(deviceId: String): String? {
        val file = AtomicFile(File(app.filesDir, STATE_FILE))
        if (!file.baseFile.exists()) return null
        val json = runCatching { JSONObject(String(file.readFully(), Charsets.UTF_8)) }.getOrNull() ?: return null
        val kept = JSONArray()
        val all = json.optJSONArray("buckets") ?: return null
        var tree: String? = null
        (0 until all.length()).forEach { i ->
            val record = all.optJSONObject(i) ?: return@forEach
            if (record.optString("deviceId") == deviceId) {
                tree = record.optString("treeUri").takeIf(String::isNotEmpty)
                tree?.let { rememberFolder(it, record.optString("computer")) }
            } else kept.put(record)
        }
        readFolders(json)
        json.put("buckets", kept).put("folders", foldersJson())
        runCatching {
            val out = file.startWrite()
            try { out.write(json.toString().toByteArray(Charsets.UTF_8)); file.finishWrite(out) } catch (e: Exception) { file.failWrite(out); throw e }
        }
        // The folder's grant goes unless another computer's record uses the same one.
        return tree?.takeIf { gone -> (0 until kept.length()).none { kept.getJSONObject(it).optString("treeUri") == gone } }
    }

    private fun foldersJson() = JSONObject().apply { folders.forEach { (tree, names) -> put(tree, JSONArray(names.toList())) } }

    private fun readFolders(json: JSONObject) {
        val saved = json.optJSONObject("folders") ?: return
        saved.keys().forEach { tree -> saved.optJSONArray(tree)?.let { a -> (0 until a.length()).forEach { rememberFolder(tree, a.optString(it)) } } }
    }

    private fun save() {
        buckets.values.forEach { rememberFolder(it.treeUri, it.computer) }
        val json = JSONObject().put("version", STORED_VERSION).put("folders", foldersJson()).put("buckets", JSONArray().apply {
            buckets.values.forEach { l ->
                put(JSONObject().put("deviceId", l.deviceId).put("treeUri", l.treeUri).put("computer", l.computer ?: "").put("lastSync", l.lastSync ?: 0)
                    .put("entries", JSONArray().apply { l.manifest.forEach { (p, e) -> put(entryJson(p, e, ids(l.deviceId), true)) } })
                    .put("from", JSONObject().apply { l.from.forEach { (p, s) -> put(p, if (s == Side.DESK) "desk" else "phone") } })
                    .put("gaveUp", JSONObject().apply { l.gaveUp.forEach { (p, sha) -> put(p, sha) } })
                    .put("conflicts", JSONArray(l.conflicts.toList())))
            }
        })
        val file = AtomicFile(File(app.filesDir, STATE_FILE).apply { parentFile?.mkdirs() })
        runCatching {
            val out = file.startWrite()
            try {
                out.write(json.toString().toByteArray(Charsets.UTF_8))
                file.finishWrite(out)
            } catch (e: Exception) {
                file.failWrite(out)
                throw e
            }
        }.onFailure { Log.e(TAG, "Could not save the Bucket's state (${it.javaClass.simpleName})") }
    }

    private fun publish() {
        lastPublishAt = SystemClock.elapsedRealtime()
        val devices = buckets.keys + asked.keys + offers.keys
        _views.value = devices.associateWith { deviceId ->
            val live = buckets[deviceId]
            if (live == null) {
                BucketView(deviceId, asked[deviceId]?.first, if (deviceId in asked) Phase.ASKING else Phase.OFF, emptyList(), emptyList(), null, 0, deviceId in offers, false, null)
            } else {
                val tree = Uri.parse(live.treeUri)
                val local = live.manifest.filterValues { !it.deleted }
                val items = local.map { (path, e) ->
                    val name = path
                    val state = when {
                        name in live.conflicts -> BucketItem.State.CONFLICT
                        name in live.outstanding || name in live.toRequest -> BucketItem.State.RECEIVING
                        name in live.sending -> BucketItem.State.SENDING
                        e.dir -> if (live.remote[name] != null || live.remoteDirs.contains(name)) BucketItem.State.SYNCED else BucketItem.State.WAITING
                        live.remote[name] == e.sha256 -> BucketItem.State.SYNCED
                        else -> BucketItem.State.WAITING
                    }
                    BucketItem(
                        path.substringAfterLast('/'), e.size, e.mtime, live.from[path], state,
                        live.documents[path]?.let { DocumentsContract.buildDocumentUriUsingTree(tree, it) },
                        if (e.dir) null else live.tracks[path]?.progress(lastPublishAt) ?: waiting(live, path, state, e.size),
                        path, e.dir, restored = path in live.restored,
                    )
                } + (live.toRequest + live.outstanding + live.tracks.filterValues { !it.sending }.keys).distinct().filter { it !in local }.map { name ->
                    val size = synchronized(wanted) { wanted[deviceId to name]?.size } ?: 0
                    BucketItem(name.substringAfterLast('/'), size, System.currentTimeMillis(), Side.DESK, BucketItem.State.RECEIVING, null, live.tracks[name]?.progress(lastPublishAt) ?: Progress(0, size, null, 0, deviceId !in ready), name, false)
                }
                BucketView(
                    deviceId, tree.toString(), live.phase,
                    items.sortedByDescending { it.mtime }, live.notSynced, live.lastSync, bucketBytes(live),
                    false, live.storageFull, live.adding,
                    BucketProgress.summary(items.filter { !it.dir }.mapNotNull { it.progress }),
                    live.userPaused,
                    live.limit,
                )
            }
        }
        // The notification: every second at most while files move, then "up to date" once.
        for ((deviceId, view) in _views.value) {
            val live = buckets[deviceId] ?: continue
            val flights = view.items.mapNotNull { item ->
                item.progress?.let {
                    org.desklink.mobile.plugins.share.TransferNotification.Item(
                        item.name, item.state == BucketItem.State.SENDING, it.done, it.total, it.etaSeconds, it.bytesPerSecond, it.paused, bucket = true,
                    )
                }
            }
            if (org.desklink.mobile.plugins.share.TransferNotification.bucket(app, deviceId, flights, deviceId in ready, view.userPaused, view.storageFull, live.burst.size)) live.burst.clear()
        }
    }

    /** A file the desk has asked for, or one queued to receive, before bytes move: "Waiting…". */
    private fun waiting(live: Live, name: String, state: BucketItem.State, size: Long): Progress? =
        if (state == BucketItem.State.SENDING || state == BucketItem.State.RECEIVING) Progress(0, size, null, 0, live.deviceId !in ready) else null
}
