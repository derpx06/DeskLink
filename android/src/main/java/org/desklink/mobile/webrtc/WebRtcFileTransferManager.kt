/*
 * SPDX-License-Identifier: GPL-3.0-or-later
 */
package org.desklink.mobile.webrtc

import android.content.Context
import android.os.SystemClock
import android.util.Log
import org.desklink.mobile.Device
import org.desklink.mobile.NetworkPacket
import org.desklink.mobile.plugins.folders.BucketEngine
import org.desklink.mobile.plugins.notes.att.AttHub
import org.desklink.mobile.plugins.folders.FolderRef
import org.desklink.mobile.plugins.share.TransferHistory
import org.desklink.mobile.plugins.share.TransferProgress
import org.desklink.mobile.protocol.desklinkv9.DeskLinkProtocol
import java.io.File
import java.util.UUID
import java.util.concurrent.CompletableFuture
import java.util.concurrent.Executors
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicBoolean
import java.util.concurrent.atomic.AtomicLong

/**
 * Transfers v2 (W3): 1 MiB blocks, per-block SHA-256, the file read in place (no copy), an
 * adaptive window, checkpoints, and resume from the last verified block. This class only routes:
 * [FileSender] and [FileReceiver] hold each transfer's state, all on [FileRunner]'s thread.
 *
 * Every file this class touches lives at a path derived from a *validated* transfer UUID in the
 * private transfer root. Neither the peer's filename nor a URI read back from a checkpoint ever
 * selects where bytes are read, written or deleted.
 */
@Suppress("UsableSpace") // a plain free-space check on the private transfer root: the quota APIs do not apply to it
class WebRtcFileTransferManager(
    context: Context,
    private val device: Device,
    private val link: FileLink,
    private val runner: FileRunner = ThreadFileRunner(),
    private val clock: () -> Long = { SystemClock.elapsedRealtime() },
    private val freeSpace: () -> Long = { File(context.applicationContext.filesDir.path).usableSpace },
    /** Where a verified received file is put; replaced by tests. */
    private val destination: org.desklink.mobile.plugins.share.ReceiveDestination = org.desklink.mobile.plugins.share.DeviceStorageDestination(context.applicationContext),
    /**
     * Where a received file is copied into place: one at a time, apart from the file thread, so a copy of several GiB holds
     * up no other transfer (and the sender waits for `complete` while it runs).
     */
    private val publisher: java.util.concurrent.Executor = ThreadPublisher.shared,
    /** The bulk lanes (W18); the real ones unless a test brings its own. */
    lanes: FileLanes? = null,
) {
    private val appContext = context.applicationContext
    private val store = FileTransferStore(File(appContext.filesDir, "webrtc-transfers"))

    /** What the lane layer asks of this manager: where the receive stands, and where frames go. Called from lane threads. */
    private val laneHost = object : RealFileLanes.Host {
        override fun onLan() = device.connectionPath == WebRtcConnectionPath.LAN
        override fun peerLanAddress() = device.lanAddress() // the selected ICE pair's address, never a peer-supplied one
        override fun peerHasLane(): Boolean {
            val peer = WebRtcFeatureProfile.peer(device.deviceId) ?: return false
            return DeskLinkProtocol.PACKET_TYPE_FILELANE_V1.let { it in peer.incoming && it in peer.outgoing }
        }
        override fun nextBlock(transferId: String) = onFileThread { receives[transferId]?.nextBlockForLane() }
        override fun expectedPass(transferId: String) = onFileThread { receives[transferId]?.passForLane() }
        override fun onFrame(frame: ByteArray, connection: Long) = handleLaneFrame(frame, connection)
        override fun laneAccepted(transferId: String, pass: Int, startBlock: Int, connection: Long) {
            runner.post { receives[transferId]?.onLaneUp(connection, pass, startBlock) } // queued ahead of the lane's first frame
        }
        override fun laneClosed(transferId: String, connection: Long) { runner.post { receives[transferId]?.onLaneClosed(connection) } }
    }

    private val lanes: FileLanes? = lanes ?: RealFileLanes(context.applicationContext, device.deviceId, laneHost)
        .also { RealFileLanes.register(context.applicationContext, device.deviceId, laneHost) }

    /** Runs [block] on the file thread and waits (briefly) for its answer: the lane layer's questions come from its own thread. */
    private fun <T> onFileThread(block: () -> T?): T? {
        val done = java.util.concurrent.CompletableFuture<T?>()
        runner.post { done.complete(runCatching(block).getOrNull()) }
        return runCatching { done.get(1, java.util.concurrent.TimeUnit.SECONDS) }.getOrNull()
    }

    /** Transfers already in place: a re-offer of one is answered, never received twice. */
    private val delivered = DeliveredTransfers(File(appContext.filesDir, "webrtc-delivered.json"))

    /** The "Saving…" notification of a file being put in place, reused for how it ended. */
    private val savingNotes = HashMap<String, org.desklink.mobile.plugins.share.ReceiveNotification>()

    private class SendEntry(
        var sender: FileSender,
        var callback: Device.SendPacketStatusCallback,
        var completion: CompletableFuture<Boolean>,
        var packet: NetworkPacket?,
        var restarts: Int = 0,
    )

    // File thread only.
    private val sends = HashMap<String, SendEntry>()
    private val receives = HashMap<String, FileReceiver>()
    private var pausedForBacklog = false

    /** Debug: how many times the file thread fell so far behind that the senders were paused. */
    private var backlogPauses = 0
    private val folderOffers = HashMap<String, FolderRef>()
    private val clipboardOffers = HashSet<String>()
    /** Offers of a file that is being saved, made again on a newer connection (see [receiveOffer]). */
    private val offersWhileSaving = HashMap<String, Pair<WebRtcWireBinding, WebRtcFileControl>>()

    /** Whether the Clipboard plugin is on for [deviceId]; true where no application exists (JVM tests). */
    private fun clipboardAllowed(deviceId: String): Boolean {
        val app = runCatching { org.desklink.mobile.DeskLinkApplication.getInstance() }.getOrNull() ?: return true
        val key = org.desklink.mobile.plugins.Plugin.getPluginKey(org.desklink.mobile.plugins.clipboard.ClipboardPlugin::class.java)
        return app.devices[deviceId]?.isPluginEnabled(key) == true
    }

    private val queuedBytes = AtomicLong()
    private val backlogged = AtomicBoolean(false)
    private val pumpPending = AtomicBoolean(false)
    private var lastSweepAt = System.currentTimeMillis()
    @Volatile private var currentWire: WebRtcWireBinding? = null

    init {
        store.purgeLegacy()
        store.sweepStale(System.currentTimeMillis())
        runCatching { org.desklink.mobile.plugins.share.UnpublishedFiles.prune(appContext) }
    }

    /** The clock (stalls, checkpoints) runs only while a transfer is live: an idle phone has no timer here. */
    private var ticking = false

    private fun armTick() {
        if (ticking) return
        ticking = true
        runner.tickWhile(TICK_MS) {
            // A tick that throws must not end the clock for good (the 60 s pause and the checkpoints depend on it).
            runCatching { tick() }.onFailure { Log.w(TAG, "a transfer tick failed (${it.javaClass.simpleName})") }
            (sends.isNotEmpty() || receives.isNotEmpty()).also { if (!it) ticking = false }
        }
    }

    // ------------------------------------------------------------------ send

    /**
     * Blocks until the peer has the file, the person cancels, or it fails; every failure is reported
     * through [callback] exactly once. There is no deadline: a stalled transfer pauses and goes on.
     */
    fun sendPayload(wire: WebRtcWireBinding, packet: NetworkPacket, callback: Device.SendPacketStatusCallback): Boolean {
        val payload = packet.payload ?: run {
            callback.onFailure(IllegalArgumentException("File packet has no payload"))
            return false
        }
        val filename = try {
            packet.getString("filename").also(::validateFilename)
        } catch (error: Throwable) {
            payload.close()
            callback.onFailure(error)
            return false
        }
        val id = UUID.randomUUID().toString()
        val source: FileSource
        val spooled: Boolean
        try {
            val given = payload.source
            spooled = given == null
            source = given ?: spool(id, payload)
        } catch (error: Throwable) {
            Log.w(TAG, "send $id could not start (${error.javaClass.simpleName})")
            store.remove(id)
            payload.close()
            callback.onFailure(error)
            return false
        }
        val stat = source.stat()
        if (stat == null || stat.size > FileV2.MAX_TRANSFER_BYTES) {
            Log.w(TAG, "send $id refused: ${if (stat == null) "the file cannot be read" else "over the size limit"}")
            if (spooled) store.remove(id)
            runCatching { source.close() }
            payload.close()
            callback.onFailure(IllegalArgumentException(if (stat == null) "The file no longer exists." else "File exceeds the DeskLink transfer limit"))
            return false
        }
        payload.close() // the stream is not used: the source is read in place
        val meta = buildMap {
            if (packet.getBoolean("clipboard", false)) {
                put("clipboard", "true")
                packet.getStringOrNull("mimeType")?.let { put("mimeType", it) }
            }
            if (packet.getBoolean("gallery", false)) {
                put("gallery", "true")
                packet.getStringOrNull("mimeType")?.let { put("mimeType", it) }
            }
            packet.getStringOrNull("captureId")?.let {
                put("captureId", it)
                packet.getStringOrNull("mimeType")?.let { m -> put("mimeType", m) }
            }
            packet.getStringOrNull("folder")?.let { put("folder", it) }
            packet.getStringOrNull("relpath")?.let { put("relpath", it) }
            packet.getStringOrNull("contentSha256")?.let { put("contentSha256", it) }
            // The time the offer advertises (a Bucket entry's, a share's lastModified); the source's own is only for change detection.
            if (packet.has("mtime")) put("mtime", packet.getLong("mtime", 0).toString())
            else if (packet.has("lastModified")) put("mtime", packet.getLong("lastModified", 0).toString())
        }
        val completion = CompletableFuture<Boolean>()
        runner.post {
            // A synced file is one transfer however often the link drops: found by what it is (peer, folder, path, content),
            // not by an id, so a new request for it picks up the verified blocks of the one that was cut.
            val prior = bucketSendKey(meta)?.let { findStoredSend(wire.peerDeviceId, meta, stat.size) }
            val live = prior?.let { sends[it.transferId] }
            if (live != null) {
                live.callback = callback
                live.completion = completion
                live.packet = packet
                return@post
            }
            val sendId = prior?.transferId ?: id
            val sender = newSender(
                wire, sendId, prior?.token ?: randomToken(), source, filename, stat.size, stat.mtime, meta, spooled,
                resumedHashes = if (prior != null) store.readBlocks(sendId) else emptyList(),
            )
            val entry = SendEntry(sender, callback, completion, packet)
            sends[sendId] = entry
            armTick()
            TransferHistory.peekSource(packet)?.let { TransferHistory.rememberResumable(appContext, sendId, it) }
            startSender(entry)
        }
        while (true) {
            if (packet.isCanceled) {
                runner.post { sends.values.firstOrNull { it.packet === packet }?.let { cancelSend(it, FileCodes.USER, "Cancelled.") } }
            }
            try {
                return completion.get(250, TimeUnit.MILLISECONDS)
            } catch (_: java.util.concurrent.TimeoutException) {
                // Check cancellation again. There is deliberately no deadline.
            } catch (interrupted: InterruptedException) {
                // The job was cancelled (Cancel on the notification interrupts its thread before the packet is marked): the file
                // must not go on to the computer with nobody waiting for it.
                runner.post { sends.values.firstOrNull { it.packet === packet }?.let { cancelSend(it, FileCodes.USER, "Cancelled.") } }
                throw interrupted
            }
        }
    }

    /** A synced-file receive that did not happen: the Bucket asks for its path again later, the notes asks for its blob again. */
    private fun folderEnded(deviceId: String, ref: FolderRef) {
        if (ref.folder == AttHub.FOLDER) AttHub.receiveEnded(deviceId, ref.relpath) else BucketEngine.receiveEnded(deviceId, ref.relpath)
    }

    private fun bucketSendKey(meta: Map<String, String>): Triple<String, String, String>? {
        val folder = meta["folder"] ?: return null
        val relpath = meta["relpath"] ?: return null
        val sha = meta["contentSha256"] ?: return null
        return Triple(folder, relpath, sha.lowercase())
    }

    private fun sameBucketFile(meta: Map<String, String>, other: Map<String, String>): Boolean =
        bucketSendKey(meta) != null && bucketSendKey(meta) == bucketSendKey(other)

    /** A cut send of the same synced file to [deviceId], if one is kept (the newest if several). */
    private fun findStoredSend(deviceId: String, meta: Map<String, String>, size: Long): FileCheckpoint? =
        store.list().filter { it.direction == "send" && it.deviceId == deviceId && it.totalSize == size && sameBucketFile(meta, it.meta) }
            .also { found -> found.dropLast(1).forEach { if (sends[it.transferId] == null) store.remove(it.transferId) } }
            .lastOrNull()

    /**
     * An offer of a synced file under a new id while a receive of the same file (peer, folder, path, content) was cut:
     * what was verified is kept under the new id, so only the unverified part of one block is sent again.
     */
    internal fun adoptBucketCheckpoint(wire: WebRtcWireBinding, offer: WebRtcFileControl): FileCheckpoint? {
        val meta = FileReceiver.offerMeta(offer)
        val found = store.list().filter {
            it.direction == "receive" && it.deviceId == wire.peerDeviceId && it.transferId != offer.transferId &&
                it.totalSize == offer.totalSize && receives[it.transferId] == null && sameBucketFile(meta, it.meta)
        }
        found.dropLast(1).forEach { store.remove(it.transferId) }
        val keep = found.lastOrNull() ?: return null
        return store.adopt(keep.transferId, offer.transferId, offer.transferToken, offer.mtime ?: keep.mtime)
            .also { if (it == null) store.remove(keep.transferId) }
    }

    private fun spool(id: String, payload: NetworkPacket.Payload): FileSource {
        val input = requireNotNull(payload.inputStream) { "File payload stream is unavailable" }
        val file = store.spool(id)
        var size = 0L
        java.io.FileOutputStream(file).use { output ->
            val buffer = ByteArray(64 * 1024)
            while (true) {
                val n = input.read(buffer)
                if (n < 0) break
                size += n
                require(size <= FileV2.MAX_TRANSFER_BYTES) { "File exceeds the DeskLink transfer limit" }
                output.write(buffer, 0, n)
            }
            output.fd.sync()
        }
        return PlainFileSource(file)
    }

    private fun newSender(
        wire: WebRtcWireBinding, id: String, token: String, source: FileSource, filename: String, size: Long,
        mtime: Long, meta: Map<String, String>, spooled: Boolean, resumedHashes: List<ByteArray>,
    ) = FileSender(wire, store, link, clock, senderListener, id, token, source, filename, size, mtime, meta, spooled, lanes, { task -> runner.post(Runnable(task)) }).also {
        if (!spooled) liveSources[id] = source
        it.restore(resumedHashes)
        currentWire = wire
    }

    private fun startSender(entry: SendEntry) {
        try {
            entry.sender.start()
        } catch (error: Throwable) {
            if (linkClosed(error)) entry.sender.suspend() else {
                entry.sender.cancel(FileCodes.USER, "The file could not be sent.")
                throw error
            }
        }
    }

    private val senderListener: FileSender.Listener = object : FileSender.Listener {
        override fun progress(sender: FileSender, bytesDone: Long) {
            val entry = sends[sender.transferId] ?: return
            org.desklink.mobile.plugins.share.TransferNotification.lane(device.deviceId, sender.transferId, sender.filename, true, laneKind(sender.onFastLane))
            val percent = if (sender.totalSize == 0L) 100 else (bytesDone * 100 / sender.totalSize).toInt().coerceIn(0, 100)
            entry.callback.onPayloadProgressChanged(percent)
        }

        override fun ended(sender: FileSender, outcome: FileSender.Outcome, message: String?) {
            val id = sender.transferId
            org.desklink.mobile.helpers.AppLog.event("transfer", "send ${outcome.name.lowercase()}")
            val entry = sends[id] ?: return
            if (entry.sender !== sender) return
            sends.remove(id)
            org.desklink.mobile.plugins.share.TransferNotification.lane(sender.wire.peerDeviceId, sender.transferId, sender.filename, true, null)
            if (outcome != FileSender.Outcome.SUSPENDED && outcome != FileSender.Outcome.BUSY) {
                // A slot is free: the next stored send, if any, starts (after this one's own bookkeeping below).
                runner.post { currentWire?.let(::startStoredSends) }
            }
            when (outcome) {
                FileSender.Outcome.COMPLETED -> {
                    if (org.desklink.mobile.BuildConfig.DEBUG) Log.i(TAG, sender.summary())
                    cleanupSend(id, sender)
                    entry.callback.onPayloadProgressChanged(100)
                    entry.callback.onSuccess()
                    entry.completion.complete(true)
                }
                FileSender.Outcome.SUSPENDED -> {
                    // The link went away: the checkpoint stays, the owner shows "resuming", resumeSends continues it.
                    entry.callback.onFailure(TransferResumingException(message ?: "The connection closed", id))
                    entry.completion.complete(false)
                }
                FileSender.Outcome.BUSY -> {
                    // The receiver is full: stay queued, offer again shortly. No deadline.
                    sends[id] = entry
                    armTick()
                    runner.postDelayed(FileV2.BUSY_RETRY_MS) {
                        if (sends[id] !== entry) return@postDelayed
                        if (entry.packet?.isCanceled == true) cancelSend(entry, FileCodes.USER, "Cancelled.") else {
                            entry.sender = cloneSender(entry.sender)
                            startSender(entry)
                        }
                    }
                }
                FileSender.Outcome.SOURCE_CHANGED -> {
                    cleanupSend(id, sender, keepSource = true)
                    if (entry.restarts >= FileV2.MAX_RESTARTS) {
                        Log.w(TAG, "send $id ended: the source kept changing")
                        cleanupSource(sender)
                        entry.callback.onFailure(IllegalStateException("The file keeps changing, so it was not sent."))
                        entry.completion.complete(false)
                        return
                    }
                    val source = sender.sourceForRestart()
                    val stat = source.stat()
                    if (stat == null) {
                        Log.w(TAG, "send $id ended: the file cannot be read any more")
                        cleanupSource(sender)
                        entry.callback.onFailure(IllegalStateException("The file no longer exists."))
                        entry.completion.complete(false)
                        return
                    }
                    entry.restarts++
                    val fresh = newSender(currentWire ?: sender.wire, UUID.randomUUID().toString(), randomToken(), source, sender.filename, stat.size, stat.mtime, sender.metaForRestart(), sender.isSpooled(), emptyList())
                    entry.sender = fresh
                    sends[fresh.transferId] = entry
                    armTick()
                    startSender(entry)
                }
                FileSender.Outcome.FAILED, FileSender.Outcome.CANCELLED -> {
                    Log.w(TAG, "send $id ended: $outcome${message?.let { " (${it.length} chars)" }.orEmpty()}")
                    cleanupSend(id, sender)
                    entry.callback.onFailure(IllegalStateException(message ?: "The file could not be sent."))
                    entry.completion.complete(false)
                }
            }
        }
    }

    /**
     * Ends [entry] for good, also while it waits to be offered again to a busy computer: its sender has ended by then and ignores a
     * cancel, and the "cancelled" file went out all the same.
     */
    private fun cancelSend(entry: SendEntry, code: String, message: String) {
        val sender = entry.sender
        sender.cancel(code, message)
        if (sends[sender.transferId] !== entry) return
        sends.remove(sender.transferId)
        cleanupSend(sender.transferId, sender)
        entry.callback.onFailure(IllegalStateException(message))
        entry.completion.complete(false)
        runner.post { currentWire?.let(::startStoredSends) } // its slot is free
    }

    /** The same transfer offered again (a busy receiver): the hashes already read go with it, so nothing stored is lost. */
    private fun cloneSender(old: FileSender) = newSender(
        currentWire ?: old.wire, old.transferId, old.token, old.sourceForRestart(), old.filename, old.totalSize, old.mtime, old.metaForRestart(), old.isSpooled(), old.hashesSnapshot(),
    )

    private fun cleanupSend(id: String, sender: FileSender, keepSource: Boolean = false) {
        liveSources.remove(id)
        if (!keepSource) runCatching { sender.sourceForRestart().close() }
        store.remove(id).also { if (keepSource && sender.isSpooled()) Unit }
        TransferHistory.forgetResumable(appContext, id)
        if (store.list().none { it.direction == "send" && it.deviceId == device.deviceId }) {
            TransferProgress.dropResumingSends(device.deviceId)
            org.desklink.mobile.plugins.share.TransferNotification.dropWaiting(device.deviceId)
        }
    }

    private fun cleanupSource(sender: FileSender) {
        liveSources.remove(sender.transferId)
        runCatching { sender.sourceForRestart().close() }
        if (sender.isSpooled()) store.spool(sender.transferId).delete()
    }

    // --------------------------------------------------------------- inbound

    fun handleControl(wire: WebRtcWireBinding, message: WebRtcFileControl) {
        runner.post {
            try {
                message.validate(wire)
                currentWire = wire
                route(wire, message)
            } catch (error: Throwable) {
                Log.w(TAG, "Rejected a file control message (${error.javaClass.simpleName})")
                if (message.action == WebRtcFileAction.OFFER && !sends.containsKey(message.transferId) && !receives.containsKey(message.transferId)) {
                    runCatching {
                        link.sendControl(
                            reply(wire, message.transferId, message.transferToken, WebRtcFileAction.ERROR).copy(
                                code = FileCodes.REFUSED, message = peerReason(error, "The phone could not accept the file"),
                            ),
                        )
                    }
                }
            }
        }
    }

    private fun route(wire: WebRtcWireBinding, message: WebRtcFileControl) {
        val id = message.transferId
        when (message.action) {
            WebRtcFileAction.OFFER -> receiveOffer(wire, message)
            WebRtcFileAction.ACCEPT, WebRtcFileAction.BLOCK_ACK, WebRtcFileAction.BLOCK_NACK, WebRtcFileAction.COMPLETE -> {
                sendEntry(wire, message)?.sender?.onControl(message)
            }
            WebRtcFileAction.LANE -> receiveEntry(wire, message)?.onLane(requireNotNull(message.lane))
            WebRtcFileAction.DONE -> {
                val receiver = receiveEntry(wire, message)
                if (receiver != null) receiver.onDone(message) else answerDeliveredDone(wire, message)
            }
            WebRtcFileAction.PAUSE, WebRtcFileAction.RESUME -> {
                val receiver = receives[id]?.takeIf { it.wire == wire && it.offer.transferToken == message.transferToken }
                if (receiver != null) {
                    if (message.action == WebRtcFileAction.PAUSE) receiver.onPeerPause(message.reason) else receiver.onPeerResume()
                } else {
                    sendEntry(wire, message)?.sender?.onControl(message)
                }
            }
            WebRtcFileAction.CANCEL, WebRtcFileAction.ERROR -> {
                val receiver = receives[id]?.takeIf { it.wire == wire && it.offer.transferToken == message.transferToken }
                when {
                    receiver != null -> receiver.onPeerEnded(message.action == WebRtcFileAction.CANCEL, message.message)
                    sends.containsKey(id) -> sendEntry(wire, message)?.sender?.onControl(message)
                    else -> {
                        // Not live, but a checkpoint from an earlier connection may be waiting: the peer's word ends it.
                        val stored = store.load(id) ?: return
                        if (stored.deviceId == wire.peerDeviceId && stored.token == message.transferToken) {
                            store.remove(id)
                            if (stored.direction == "send") dropRows(id)
                        }
                    }
                }
            }
        }
    }

    private fun sendEntry(wire: WebRtcWireBinding, message: WebRtcFileControl): SendEntry? {
        val entry = sends[message.transferId] ?: return null
        require(entry.sender.wire == wire) { "WebRTC transfer response has a stale binding" }
        require(entry.sender.token == message.transferToken) { "WebRTC transfer response has the wrong token" }
        return entry
    }

    private fun receiveEntry(wire: WebRtcWireBinding, message: WebRtcFileControl): FileReceiver? {
        val receiver = receives[message.transferId] ?: return null
        require(receiver.wire == wire) { "WebRTC transfer message has a stale binding" }
        require(receiver.offer.transferToken == message.transferToken) { "WebRTC transfer message has the wrong token" }
        return receiver
    }

    private fun receiveOffer(wire: WebRtcWireBinding, message: WebRtcFileControl) {
        val id = message.transferId
        var stored = store.load(id)
        require(stored?.direction != "send" && !sends.containsKey(id)) { "Incoming file offer collides with an outgoing transfer" }
        val totalSize = requireNotNull(message.totalSize)
        // A synced file is taken only when this phone asked for it, else refused: before anything else, as the desk does,
        // so an unrequested file is never answered "busy" (which would make its sender offer it again).
        var ref: FolderRef? = null
        if (message.folder != null) {
            ref = FolderRef(message.folder, requireNotNull(message.relpath), message.mtime)
            val taken = if (ref.folder == AttHub.FOLDER) {
                // A notes attachment (notes-att-v1): the hash is its path and its content hash; taken only when asked for.
                ref.relpath == message.contentSha256 && AttHub.accepts(wire.peerDeviceId, ref.relpath, totalSize)
            } else BucketEngine.accepts(wire.peerDeviceId, ref, requireNotNull(message.contentSha256), totalSize)
            if (!taken) {
                link.sendControl(reply(wire, id, message.transferToken, WebRtcFileAction.ERROR).copy(code = FileCodes.REFUSED, message = "folder-refused"))
                return // answered once: nothing was requested, nothing is stored
            }
        }
        // Cancelled here while the connection was away: the computer hears it now, instead of the file starting again.
        if (cancelledReceives.remove(receiveJob(id))) {
            store.remove(id)
            link.sendControl(reply(wire, id, message.transferToken, WebRtcFileAction.CANCEL).copy(code = FileCodes.USER, message = "Cancelled."))
            return
        }
        val existing = receives[id]
        if (existing != null) {
            if (existing.isPublishing && existing.wire != wire) {
                // Arrived whole on the connection before this one and still being saved: answered once it is, on this one.
                offersWhileSaving[id] = wire to message
                return
            }
            if (existing.offer.transferToken != message.transferToken || existing.totalSize != totalSize || existing.filename != message.filename) {
                link.sendControl(reply(wire, id, message.transferToken, WebRtcFileAction.ERROR).copy(code = FileCodes.REFUSED, message = "That transfer does not match"))
                return
            }
            existing.onReoffer(message.lane) // the sender did not get our accept: answered again from where we are
            return
        }
        // Already in place (a crash, or a `complete` that never arrived, before the sender heard it): "I have all of it", then
        // `complete` when the sender's `done` comes. Never a second full copy.
        delivered.find(id, message.transferToken, wire.peerDeviceId, message.filename, totalSize)?.let { record ->
            link.sendControl(
                reply(wire, id, message.transferToken, WebRtcFileAction.ACCEPT).copy(
                    resumeBlock = FileV2.blockCount(totalSize), prefixSha256 = record.fileHash,
                    maxFrameBytes = minOf(message.maxFrameBytes ?: FileV2.FRAME_BYTES_PROVEN, FileV2.FRAME_BYTES_PROVEN),
                ),
            )
            return
        }
        if (stored == null && ref != null && receives.size < FileV2.ACTIVE_PER_DIRECTION) stored = adoptBucketCheckpoint(wire, message)
        // A new file bigger than the free space (less the reserve) cannot fit: refused now, not filled to the last byte and paused.
        if (stored == null && freeSpace() < totalSize + FileReceiver.MIN_FREE_BYTES) {
            link.sendControl(reply(wire, id, message.transferToken, WebRtcFileAction.ERROR).copy(code = FileCodes.STORAGE_FULL, message = "Not enough space on the phone."))
            if (ref != null) folderEnded(wire.peerDeviceId, ref)
            return
        }
        // Saving copies it into Downloads while the received file is still kept: room for one was said only after the whole file had arrived.
        if (stored == null && ref == null && message.clipboard != true) {
            val short = 2 * totalSize + org.desklink.mobile.plugins.share.UnpublishedFiles.RESERVE_BYTES - destination.freeBytes()
            if (short > 0) {
                val words = "Not enough space on the phone. Free up ${org.desklink.mobile.helpers.Sizes.iec(short)} and send it again."
                link.sendControl(reply(wire, id, message.transferToken, WebRtcFileAction.ERROR).copy(code = FileCodes.STORAGE_FULL, message = words))
                return
            }
        }
        if (receives.size >= FileV2.ACTIVE_PER_DIRECTION) {
            link.sendControl(reply(wire, id, message.transferToken, WebRtcFileAction.ERROR).copy(code = FileCodes.BUSY, message = "The phone is receiving other files."))
            // A Bucket file that was refused is asked for again later, not waited on for ever.
            if (ref != null) folderEnded(wire.peerDeviceId, ref)
            return
        }
        // CLIPBOARD-3: a desk's picture lands on the clipboard only when this phone shares it with that desk.
        if (message.clipboard == true && !clipboardAllowed(wire.peerDeviceId)) {
            link.sendControl(reply(wire, id, message.transferToken, WebRtcFileAction.ERROR).copy(code = FileCodes.REFUSED, message = "clipboard-off"))
            return
        }
        val receiver = FileReceiver(wire, store, link, clock, freeSpace, receiverListener, message, { task -> runner.post(Runnable(task)) }, lanes)
        if (ref != null) { folderOffers[id] = ref; if (ref.folder != AttHub.FOLDER) BucketEngine.receiveStarted(wire.peerDeviceId, ref.relpath) }
        if (message.clipboard == true && message.mimeType == org.desklink.mobile.plugins.clipboard.ClipboardImages.MIME &&
            totalSize <= org.desklink.mobile.plugins.clipboard.ClipboardImages.MAX_BYTES
        ) clipboardOffers.add(id)
        receives[id] = receiver
        armTick()
        try {
            receiver.start(stored)
        } catch (error: Throwable) {
            receives.remove(id)
            folderOffers.remove(id)
            clipboardOffers.remove(id)
            store.remove(id)
            if (linkClosed(error)) return
            throw error
        }
    }

    /** `done` for a file that is already in place: `complete` if it is the same file, else an error. */
    private fun answerDeliveredDone(wire: WebRtcWireBinding, message: WebRtcFileControl) {
        val record = delivered.find(message.transferId, message.transferToken, wire.peerDeviceId, null, null) ?: return
        val same = record.fileHash.equals(message.fileHash, ignoreCase = true) && message.totalSize == record.totalSize
        link.sendControl(
            if (same) reply(wire, record.transferId, record.token, WebRtcFileAction.COMPLETE).copy(fileHash = record.fileHash)
            else reply(wire, record.transferId, record.token, WebRtcFileAction.ERROR).copy(code = FileCodes.HASH_MISMATCH, message = "That is not the file received."),
        )
    }

    private val receiverListener: FileReceiver.Listener = object : FileReceiver.Listener {
        override fun progress(receiver: FileReceiver, bytesDone: Long) {
            val ref = folderOffers[receiver.id]
            if (ref != null) {
                if (ref.folder == AttHub.FOLDER) AttHub.progress(receiver.wire.peerDeviceId, ref.relpath, bytesDone, receiver.totalSize)
                else BucketEngine.progress(receiver.wire.peerDeviceId, ref.relpath, bytesDone, receiver.totalSize, sending = false)
            } else {
                // A received share shows on Home and keeps the phone awake while it moves.
                val percent = if (receiver.totalSize == 0L) 100 else (bytesDone * 100 / receiver.totalSize).toInt().coerceIn(0, 100)
                TransferProgress.update(receiver.wire.peerDeviceId, receiveJob(receiver.id), false, receiver.filename, percent, receiver.totalSize)
            }
        }

        override fun deliverAsync(receiver: FileReceiver, partial: File, fileHash: String, finished: (Throwable?) -> Unit) {
            // A Bucket file and a clipboard picture are quick and have their own places to go: on the file thread, as before.
            if (folderOffers.containsKey(receiver.id) || clipboardOffers.contains(receiver.id)) {
                finished(runCatching { deliver(receiver, partial, fileHash) }.exceptionOrNull())
                return
            }
            startSaving(receiver)
            publisher.execute { finished(runCatching { publishPlain(receiver, partial) }.exceptionOrNull()) }
        }

        override fun deliver(receiver: FileReceiver, partial: File, fileHash: String) {
            val offer = receiver.offer
            folderOffers.remove(receiver.id)?.let { ref ->
                // A notes attachment is verified and sealed into the notes store; it is never a share. Throws when it is refused.
                if (ref.folder == AttHub.FOLDER) return AttHub.arrived(receiver.wire.peerDeviceId, ref.relpath, partial)
                // F8: placed into the synced folder (the engine takes the file), never a share. Throws if it cannot be taken.
                BucketEngine.arrived(receiver.wire.peerDeviceId, ref, partial, requireNotNull(offer.contentSha256), receiver.totalSize)
                return
            }
            if (clipboardOffers.remove(receiver.id)) {
                // C3: an image copy goes on the clipboard, never into Downloads. A picture that cannot be used is a failure too.
                val packet = NetworkPacket(DeskLinkProtocol.PACKET_TYPE_SHARE_REQUEST).apply {
                    this["filename"] = receiver.filename
                    this["clipboard"] = true
                    this["mimeType"] = org.desklink.mobile.plugins.clipboard.ClipboardImages.MIME
                    payload = NetworkPacket.Payload(java.io.FileInputStream(partial), receiver.totalSize) { partial.delete() }
                }
                if (!org.desklink.mobile.plugins.clipboard.ClipboardImages.receive(appContext, packet)) {
                    throw java.io.IOException("The picture could not be put on the clipboard")
                }
                return
            }
            publishPlain(receiver, partial)
        }

        override fun keepUndelivered(receiver: FileReceiver, partial: File, error: Throwable): Boolean {
            // The class and the transfer id: a message can carry a path, and a name is the person's own.
            Log.w(TAG, "could not publish transfer ${receiver.id} (${error.javaClass.simpleName})")
            val offer = receiver.offer
            // A Bucket file or a clipboard picture has its own way to come again; only a plain file is worth keeping.
            if (offer.folder != null || offer.clipboard == true || !partial.isFile) return false
            val full = isStorageFull(error)
            val item = org.desklink.mobile.plugins.share.UnpublishedFiles.keep(
                appContext, partial, receiver.filename, offer.mimeType, offer.mtime?.takeIf { it > 0 }, receiver.wire.peerDeviceId,
                reason = if (full) "Not enough space on the phone" else null, storageFull = full,
            ) ?: return false
            org.desklink.mobile.plugins.share.TransferHistory.changed()
            return item.size >= 0
        }

        override fun ended(receiver: FileReceiver, outcome: FileReceiver.Outcome, message: String?) {
            org.desklink.mobile.helpers.AppLog.event("transfer", "receive ${outcome.name.lowercase()}")
            if (!folderOffers.containsKey(receiver.id)) {
                val job = receiveJob(receiver.id)
                when (outcome) {
                    FileReceiver.Outcome.FAILED -> {
                        TransferProgress.finish(job, receiver.filename, true)
                        announceReceiveFailed(receiver, message)
                    }
                    FileReceiver.Outcome.DELIVERED -> {
                        TransferProgress.finish(job, receiver.filename, false)
                        if (org.desklink.mobile.BuildConfig.DEBUG) Log.i(TAG, receiver.summary() + " backlogPauses=$backlogPauses")
                    }
                    // Cut by a lost link: the same id returns when it resumes, so it is not tombstoned like a cancel.
                    FileReceiver.Outcome.SUSPENDED -> TransferProgress.suspended(job)
                    else -> TransferProgress.cancel(job)
                }
            }
            org.desklink.mobile.plugins.share.TransferNotification.lane(receiver.wire.peerDeviceId, receiver.id, receiver.filename, false, null)
            if (outcome == FileReceiver.Outcome.CANCELLED) synchronized(savingNotes) { savingNotes.remove(receiver.id) }?.let { runCatching { it.cancel() } }
            if (receives[receiver.id] === receiver) { receives.remove(receiver.id); lanes?.forget(receiver.id) } // a token for it is void
            // A Bucket file that did not arrive (the delivered one was taken out of the map when it was handed over).
            folderOffers.remove(receiver.id)?.let { ref ->
                if (outcome != FileReceiver.Outcome.DELIVERED && outcome != FileReceiver.Outcome.SUSPENDED) {
                    folderEnded(receiver.wire.peerDeviceId, ref)
                }
            }
            clipboardOffers.remove(receiver.id)
            offersWhileSaving.remove(receiver.id)?.let { (wire, offer) -> runner.post { handleControl(wire, offer) } }
        }
    }

    /** One copy into place (on the publisher thread), then what only a file in place may do: remember it, record it, say so. */
    private fun publishPlain(receiver: FileReceiver, partial: File) {
        val needed = partial.length() + org.desklink.mobile.plugins.share.UnpublishedFiles.RESERVE_BYTES
        if (destination.freeBytes() < needed) {
            // The copy needs room for a second whole file while this one is still kept: said before a long copy fails halfway.
            throw java.io.IOException("No space left on device: ${needed} bytes are needed")
        }
        val offer = receiver.offer
        val published = destination.publish(partial, receiver.filename, offer.mtime?.takeIf { it > 0 }, offer.mimeType)
        partial.delete()
        // Written before `complete` can go out: a crash or a lost `complete` from here on is answered, not received again.
        runCatching {
            delivered.add(
                DeliveredTransfers.Record(receiver.id, offer.transferToken, receiver.wire.peerDeviceId, receiver.filename, receiver.totalSize, FileHashes.fileHash(receiver.blockHashes()), System.currentTimeMillis()),
            )
        }
        runCatching {
            org.desklink.mobile.plugins.share.TransferHistory.recordReceived(appContext, receiver.wire.peerDeviceId, published.name, published.size, published.uri, published.mime)
        }
        announceReceived(receiver, published)
    }

    /** "Saving report.pdf…": on Home, in the Files tab and as a notification, while the copy runs. */
    private fun startSaving(receiver: FileReceiver) {
        TransferProgress.saving(receiver.wire.peerDeviceId, receiveJob(receiver.id), receiver.filename, receiver.totalSize)
        runCatching {
            val note = org.desklink.mobile.plugins.share.ReceiveNotification(device, receiveJob(receiver.id))
            note.setTitle(appContext.getString(org.desklink.mobile.R.string.files_saving_title, receiver.filename))
            note.setProgress(100, appContext.getString(org.desklink.mobile.R.string.files_saving_text, device.name))
            note.show()
            synchronized(savingNotes) { savingNotes[receiver.id] = note }
        }
    }

    /** "Received report.pdf": the notification that opens it, as the old receive job showed. Never allowed to fail the transfer. */
    private fun announceReceived(receiver: FileReceiver, published: org.desklink.mobile.plugins.share.Published) {
        runCatching {
            val note = synchronized(savingNotes) { savingNotes.remove(receiver.id) } ?: org.desklink.mobile.plugins.share.ReceiveNotification(device, receiveJob(receiver.id))
            val where = if (published.fellBackToDownloads) " " + appContext.getString(org.desklink.mobile.R.string.files_fell_back) else ""
            note.setFinished(appContext.getString(org.desklink.mobile.R.string.files_received_notification, published.name, device.name) + where)
            note.setURI(published.uri, published.mime ?: "*/*", published.name)
            note.show()
        }.onFailure { Log.w(TAG, "could not show the received notification (${it.javaClass.simpleName})") }
    }

    private fun announceReceiveFailed(receiver: FileReceiver, message: String?) {
        runCatching {
            // A transfer the computer or the person ended says nothing more here; one that could not be saved does.
            val error = receiver.saveFailure ?: return
            val note = synchronized(savingNotes) { savingNotes.remove(receiver.id) } ?: org.desklink.mobile.plugins.share.ReceiveNotification(device, receiveJob(receiver.id))
            val text = if (isStorageFull(error)) appContext.getString(org.desklink.mobile.R.string.files_save_failed_full, receiver.filename)
            else appContext.getString(org.desklink.mobile.R.string.files_save_failed_notification, receiver.filename)
            note.setFailed(text)
            note.show()
        }
    }

    /**
     * One binary frame from the data channel, on libwebrtc's thread: bound-checked here (cheap,
     * no I/O) and queued to the file thread. Past [FileV2.FILE_QUEUE_MAX_BYTES] the receivers are
     * paused (`backlog`) instead of anything being dropped silently; they restart from their last
     * verified block when the queue has drained.
     */
    fun handleFrame(message: ByteArray) = handleFrame(message, viaLane = false, connection = 0L)

    private fun laneKind(fast: Boolean) = when {
        fast -> org.desklink.mobile.plugins.share.TransferNotification.LANE_FAST
        device.connectionPath == WebRtcConnectionPath.TURN -> org.desklink.mobile.plugins.share.TransferNotification.LANE_RELAY
        else -> org.desklink.mobile.plugins.share.TransferNotification.LANE_WEBRTC
    }

    private fun handleFrame(message: ByteArray, viaLane: Boolean, connection: Long) {
        val frame = try {
            FileFrame.decode(message, FileV2.FRAME_BYTES_PROVEN)
        } catch (error: IllegalArgumentException) {
            Log.w(TAG, "Dropped a malformed file frame")
            return
        }
        val queued = queuedBytes.addAndGet(message.size.toLong())
        if (queued > FileV2.FILE_QUEUE_MAX_BYTES) {
            queuedBytes.addAndGet(-message.size.toLong())
            if (backlogged.compareAndSet(false, true)) runner.post {
                pausedForBacklog = true
                backlogPauses++
                receives.values.toList().forEach(FileReceiver::pauseBacklog)
                resumeIfDrained() // the queue may have emptied while this task waited its turn
            }
            return
        }
        runner.post {
            queuedBytes.addAndGet(-message.size.toLong())
            receives[frame.transferId.toString()]?.takeIf { !viaLane || it.laneCurrent(connection) }?.let {
                // A frame from a lane the receiver has left (or never took) is dropped: the data channel carries the stream now.
                org.desklink.mobile.plugins.share.TransferNotification.lane(device.deviceId, it.id, it.filename, false, laneKind(viaLane))
                it.onFrame(frame)
            }
            resumeIfDrained()
        }
    }

    /**
     * A frame from a TCP lane (its reader thread). TCP's own back-pressure is the queue: while the file thread is behind, the reader
     * waits here instead of overflowing the queue (which would pause the receive).
     */
    /** A lane connection passed its token check for [transferId] (the real lanes call it through the host). */
    internal fun onLaneAccepted(transferId: String, pass: Int, startBlock: Int, connection: Long) = laneHost.laneAccepted(transferId, pass, startBlock, connection)

    /** A test's lane ended (the real ones call the host from their reader). */
    internal fun onLaneEnded(transferId: String, connection: Long) = laneHost.laneClosed(transferId, connection)

    fun handleLaneFrame(message: ByteArray, connection: Long) {
        var waited = 0
        while (queuedBytes.get() > FileV2.FILE_QUEUE_MAX_BYTES / 2 && waited++ < 600) Thread.sleep(10)
        handleFrame(message, viaLane = true, connection = connection)
    }

    private fun resumeIfDrained() {
        if (pausedForBacklog && queuedBytes.get() < FileV2.FILE_QUEUE_MAX_BYTES / 2) {
            pausedForBacklog = false
            backlogged.set(false)
            receives.values.toList().forEach(FileReceiver::resumeBacklog)
        }
    }

    /** Tests: the receive queue overflows (`on`) or drains, as if frames had piled up. */
    @androidx.annotation.VisibleForTesting
    internal fun testBacklog(on: Boolean) {
        runner.post {
            pausedForBacklog = on
            backlogged.set(on)
            receives.values.toList().forEach { if (on) it.pauseBacklog() else it.resumeBacklog() }
        }
    }

    /** The data channel's buffered amount fell under its low mark: send more. */
    fun onBufferedAmountLow() {
        if (pumpPending.compareAndSet(false, true)) runner.post {
            pumpPending.set(false)
            sends.values.toList().forEach { it.sender.pump() }
        }
    }

    // ------------------------------------------------------------- lifecycle

    /** Tests: runs inside every tick, to make one fail. */
    @androidx.annotation.VisibleForTesting
    internal var tickHook: (() -> Unit)? = null

    private fun tick() {
        tickHook?.invoke()
        val now = clock()
        val wall = System.currentTimeMillis()
        if (wall - lastSweepAt > 24L * 3600 * 1000) {
            lastSweepAt = wall
            store.sweepStale(wall, keep = (sends.keys + receives.keys).toSet())
        }
        sends.values.toList().forEach { it.sender.tick(now) }
        receives.values.toList().forEach { it.tick(now) }
    }

    @androidx.annotation.VisibleForTesting
    internal fun tickNow() = runner.post { tick() }

    /** Tests: the live sender of a transfer. */
    @androidx.annotation.VisibleForTesting
    internal fun senderForTest(id: String): FileSender? = sends[id]?.sender

    /**
     * The session ended. Checkpoints are kept (to the last verified block) so the next connection
     * resumes them, and a send's owner hears [TransferResumingException], not a failure.
     */
    fun close(reason: String) {
        runner.post {
            sends.values.toList().forEach { it.sender.suspend() }
            receives.values.toList().forEach(FileReceiver::suspend)
            queuedBytes.set(0)
            backlogged.set(false)
            pausedForBacklog = false
        }
    }

    /** A Bucket item removed while it arrives: its transfer ends on both sides. */
    fun cancelFolderReceive(relpath: String) {
        runner.post {
            val id = folderOffers.entries.firstOrNull { it.value.relpath == relpath }?.key ?: return@post
            receives[id]?.cancel(FileCodes.REMOVED, "The file was removed.")
        }
    }

    /** A Bucket item removed while it is being sent: its transfer ends on both sides. */
    fun cancelFolderSend(relpath: String) {
        runner.post {
            sends.values.firstOrNull { it.sender.metaForRestart()["folder"] != null && it.sender.metaForRestart()["relpath"] == relpath }
                ?.let { cancelSend(it, FileCodes.REMOVED, "The file was removed.") }
            // One paused by a lost link lives only in the store: forgotten, so it is not offered again when the link returns.
            store.list().filter { it.direction == "send" && it.deviceId == device.deviceId && it.meta["folder"] != null && it.meta["relpath"] == relpath && !sends.containsKey(it.transferId) }.forEach { stored ->
                store.remove(stored.transferId)
                TransferHistory.forgetResumable(appContext, stored.transferId)
            }
        }
    }

    /**
     * Cancel on the transfer notification: the receives and resumed sends whose job ids the notification showed end (the Bucket's
     * files, clipboard pictures and gallery pictures are not among them). Their waiting entries go with them.
     */
    fun cancelJobs(ids: Set<Long>) {
        runner.post {
            cancelWaitingReceives(ids - receives.keys.map(::receiveJob).toSet())
            receives.entries.filter { receiveJob(it.key) in ids && !folderOffers.containsKey(it.key) && !clipboardOffers.contains(it.key) }
                .forEach { it.value.cancel(FileCodes.USER, "Cancelled.") }
            sends.entries.filter { shownAs(it.key, ids) || it.value.packet?.isCanceled == true }.forEach {
                dropRows(it.key)
                cancelSend(it.value, FileCodes.USER, "Cancelled.")
            }
            store.list().filter { it.direction == "send" && it.deviceId == device.deviceId && shownAs(it.transferId, ids) && !sends.containsKey(it.transferId) }.forEach {
                dropRows(it.transferId)
                forgetStored(it.transferId)
            }
        }
    }

    /** The gallery switch went off: gallery pictures in flight are cancelled and the ones waiting to resume are forgotten. */
    fun cancelGallery() {
        runner.post {
            sends.values.filter { it.sender.metaForRestart()["gallery"] != null }.forEach { cancelSend(it, FileCodes.USER, "Turned off.") }
            store.list().filter { it.direction == "send" && it.deviceId == device.deviceId && it.meta["gallery"] != null && !sends.containsKey(it.transferId) }
                .forEach { forgetStored(it.transferId) }
        }
    }

    private fun forgetStored(id: String) {
        // A source held for a suspended send (a share's open file descriptor) is released with its record.
        liveSources.remove(id)?.let { runCatching { it.close() } }
        store.remove(id)
        TransferHistory.forgetResumable(appContext, id)
        dropRows(id)
        // Nothing left to resume for this computer: no "Waiting for <computer>" either.
        if (store.list().none { it.direction == "send" && it.deviceId == device.deviceId }) {
            TransferProgress.dropResumingSends(device.deviceId)
            org.desklink.mobile.plugins.share.TransferNotification.dropWaiting(device.deviceId)
        }
    }

    /** A new connection: sends that were paused by a lost link offer themselves again from their checkpoints. */
    fun resumeSends(wire: WebRtcWireBinding) {
        runner.post {
            currentWire = wire
            startStoredSends(wire)
        }
        // The computer offers a cut receive again at once: one it has not by then was ended there.
        runner.postDelayed(WAITING_RECEIVE_MS) { if (currentWire == wire) TransferProgress.dropWaitingReceives(device.deviceId) }
    }

    /**
     * Starts stored sends in order, never more than [FileV2.ACTIVE_PER_DIRECTION] at once (a third would be told busy);
     * the rest wait their turn and start as these end.
     */
    private fun startStoredSends(wire: WebRtcWireBinding) {
        store.list().filter { it.direction == "send" && it.deviceId == wire.peerDeviceId }.sortedBy { it.transferId }.forEach { stored ->
            val id = stored.transferId
            if (sends.containsKey(id)) return@forEach
            // A gallery picture is sent only while the switch is on and the computer accepts: otherwise forgotten, quietly (no "send again").
            if (stored.meta["gallery"] != null && !org.desklink.mobile.plugins.gallery.GalleryWatcher.mayResume(appContext, wire.peerDeviceId)) {
                forgetStored(id)
                return@forEach
            }
            val source = sourceOf(stored)
            val stat = source?.stat()
            if (source == null || stat == null || stat.size != stored.totalSize || stat.mtime != stored.mtime) {
                // Cannot be read any more (Android ended the sharing app's permission) or changed: never retried, never silent.
                // The person is told in the Files tab and a notification, and sends it again.
                Log.w(TAG, "send $id cannot be resumed: ${if (stat == null) "unreadable" else "changed"}")
                runCatching { source?.close() }
                store.remove(id)
                TransferHistory.forgetResumable(appContext, id)
                dropRows(id)
                // A synced (Bucket) file is not the person's to share again: the engine sends it again by itself.
                if (stored.meta["folder"] == null) runCatching {
                    org.desklink.mobile.plugins.share.SendAgain.add(appContext, device, id, wire.peerDeviceId, stored.filename, unreadable = stat == null)
                }
                return@forEach
            }
            if (sends.size >= FileV2.ACTIVE_PER_DIRECTION) return@forEach
            val hashes = store.readBlocks(id)
            val callback = resumedSendCallback(wire.peerDeviceId, id, stored.filename, stored.totalSize)
            val sender = newSender(wire, id, stored.token, source, stored.filename, stored.totalSize, stored.mtime, stored.meta, stored.spooled, hashes)
            val entry = SendEntry(sender, callback, CompletableFuture(), null)
            sends[id] = entry
            armTick()
            pausedShares.remove(id)?.let(TransferProgress::cancel) // from here its row is its own
            startSender(entry)
        }
    }

    /** Sources opened for sends in this process: a link cut resumes from these, not from a fresh ask to the provider. */
    private val liveSources = java.util.concurrent.ConcurrentHashMap<String, FileSource>()

    private fun sourceOf(stored: FileCheckpoint): FileSource? {
        liveSources[stored.transferId]?.let { return it }
        if (stored.spooled) return PlainFileSource(store.spool(stored.transferId))
        val uri = stored.sourceUri?.let { runCatching { android.net.Uri.parse(it) }.getOrNull() } ?: return null
        return when (uri.scheme) {
            "file" -> PlainFileSource(File(uri.path ?: return null)).takeIf { stored.sourceUri != null }
            "content" -> UriFileSource(appContext, uri)
            else -> null
        }
    }

    /** A resumed send reports like the original job did: Home's transfer row and the history. */
    private fun resumedSendCallback(deviceId: String, transferId: String, filename: String, size: Long) =
        object : Device.SendPacketStatusCallback() {
            private val jobId = RESUMED_JOB_BASE + (transferId.hashCode().toLong() and 0xffffffffL)

            override fun onPayloadProgressChanged(percent: Int) =
                TransferProgress.update(deviceId, jobId, true, filename, percent, size)

            override fun onSuccess() {
                TransferProgress.update(deviceId, jobId, true, filename, 100, size)
                TransferProgress.finish(jobId, filename, false)
                TransferHistory.recordResumedSent(appContext, deviceId, transferId, filename, size)
            }

            override fun onFailure(e: Throwable) {
                if (e is TransferResumingException) TransferProgress.resuming(jobId) else TransferProgress.finish(jobId, filename, true)
            }
        }

    private fun reply(wire: WebRtcWireBinding, id: String, token: String, action: WebRtcFileAction) = WebRtcFileControl(
        action = action, transferId = id, deviceId = wire.senderDeviceId, sessionId = wire.sessionId,
        connectionGeneration = wire.generation, transferToken = token,
    )

    private fun randomToken(): String = UUID.randomUUID().toString().replace("-", "")

    companion object {
        private const val TAG = "DeskLink/Files"
        private const val TICK_MS = 500L

        /** Job ids for resumed sends, apart from the share plugin's own. */
        private const val RESUMED_JOB_BASE = 1L shl 40

        /** Job ids for transfers being received, apart from the share plugin's and the resumed sends'. */
        private const val RECEIVE_JOB_BASE = 1L shl 41

        /** How long after a new connection a cut receive may still be offered again. */
        private const val WAITING_RECEIVE_MS = 30_000L

        private fun receiveJob(transferId: String) = RECEIVE_JOB_BASE + (transferId.hashCode().toLong() and 0xffffffffL)

        /** Receives cancelled here while they waited for the connection (their job ids), refused when offered again. */
        private val cancelledReceives: MutableSet<Long> = java.util.concurrent.ConcurrentHashMap.newKeySet()

        private fun cancelWaitingReceives(ids: Set<Long>) = ids.filter { it >= RECEIVE_JOB_BASE }.forEach {
            cancelledReceives += it
            TransferProgress.cancel(it)
        }

        /** A send cut by a lost link, by its transfer id: the share job its row is shown under, until it resumes under its own. */
        private val pausedShares = java.util.concurrent.ConcurrentHashMap<String, Long>()

        /** The share job [jobId] ended with [transferId] kept to resume. */
        @JvmStatic
        fun sharePaused(transferId: String?, jobId: Long) {
            if (transferId != null) pausedShares[transferId] = jobId
        }

        private fun resumedJob(transferId: String) = RESUMED_JOB_BASE + (transferId.hashCode().toLong() and 0xffffffffL)

        /** Whether the send [id] is what one of the rows [ids] shows. */
        private fun shownAs(id: String, ids: Set<Long>) = resumedJob(id) in ids || pausedShares[id]?.let { it in ids } == true

        /** The rows [id] was shown under go: it was cancelled, and whatever else waits for that computer keeps its own. */
        private fun dropRows(id: String) {
            TransferProgress.cancel(resumedJob(id))
            pausedShares.remove(id)?.let(TransferProgress::cancel)
        }

        /** [cancelJobs] with the computer away (no session, so no manager): what waits to resume is forgotten. */
        fun cancelStored(context: Context, deviceId: String, ids: Set<Long>) {
            cancelWaitingReceives(ids)
            val store = FileTransferStore(File(context.applicationContext.filesDir, "webrtc-transfers"))
            fun waiting() = store.list().filter { it.direction == "send" && it.deviceId == deviceId }
            waiting().filter { shownAs(it.transferId, ids) }.forEach {
                dropRows(it.transferId)
                store.remove(it.transferId)
                TransferHistory.forgetResumable(context, it.transferId)
            }
            if (waiting().isEmpty()) {
                TransferProgress.dropResumingSends(deviceId)
                org.desklink.mobile.plugins.share.TransferNotification.dropWaiting(deviceId)
            }
        }
    }
}

