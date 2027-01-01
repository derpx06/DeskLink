/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.webrtc

import java.io.IOException
import java.io.InputStream
import java.security.MessageDigest
import java.util.UUID

/**
 * One outgoing file (transfers v2). Single-threaded: every call comes from the manager's file
 * thread. It reads the source **in place**, one 1 MiB block at a time, hashing each block as it
 * reads it, and sends frames while the data channel's buffered amount and the unacknowledged bytes
 * are under their limits ([FileV2.IN_FLIGHT_TARGET], [FileV2.UNACKED_MAX]). The source is re-stat'ed
 * before every block and after the last: a change ends this transfer (the manager may start a new
 * one), a missing file fails it. Nothing is ever read twice except to rewind a failed block.
 */
class FileSender(
    val wire: WebRtcWireBinding,
    private val store: FileTransferStore,
    private val link: FileLink,
    private val clock: () -> Long,
    private val listener: Listener,
    val transferId: String,
    val token: String,
    private val source: FileSource,
    val filename: String,
    val totalSize: Long,
    val mtime: Long,
    private val meta: Map<String, String>,
    private val spooled: Boolean,
    /** W18: the bulk lanes, or null (everything over the data channel). */
    private val lanes: FileLanes? = null,
    /** Runs a task on the file thread (a lane's callbacks come from other threads). */
    private val post: (() -> Unit) -> Unit = { it() },
) {
    interface Listener {
        /** Bytes acknowledged plus the current block's, at most four times a second. */
        fun progress(sender: FileSender, bytesDone: Long)

        fun ended(sender: FileSender, outcome: Outcome, message: String?)
    }

    enum class Outcome { COMPLETED, FAILED, CANCELLED, SUSPENDED, BUSY, SOURCE_CHANGED }

    private enum class State { OFFERED, STREAMING, AWAITING_COMPLETE, ENDED }

    private val uuid: UUID = UUID.fromString(transferId)
    private val blocksTotal = FileV2.blockCount(totalSize)
    private var state = State.OFFERED
    private var frameBytes = FileV2.FRAME_BYTES_PROVEN

    /** Hashes of the blocks read so far, by index; the first [ackedBlocks] are acknowledged. */
    private val hashes = ArrayList<ByteArray>()
    private var ackedBlocks = 0
    private var cursor = 0
    private var pass = 0
    private var stream: InputStream? = null
    private var block: ByteArray? = null
    private var blockLength = 0
    private var blockHash: ByteArray? = null
    private var emitted = 0
    private var peerPaused: String? = null
    private var noProgress = false
    private var rewinds = 0
    private var lastProgressAt = clock()
    private var lastCheckpointAt = clock()
    private var unsavedBlocks = 0
    private var lastReportAt = 0L
    private var ended = false

    /** W18: the open TCP lane, or null (frames go over the data channel); [laneDialling] while it is being opened. */
    private var laneOut: LaneOut? = null
    private var laneDialling = false

    /** A lane was offered on this transfer, when the last one failed (or 0), and how many failed in a row (a delivered block clears it). */
    private var laneOffered = false
    private var laneFailedAt = 0L
    private var laneRetryPending = false

    /** Lane failures of this transfer, all told: after [FileLaneProtocol.MAX_FAILURES] it stays on the data channel. A delivered block clears nothing. */
    private var laneFailures = 0
    private var laneWasUp = false

    /** "fast lane" while frames go over TCP; for the transfer's detail line. */
    val onFastLane: Boolean get() = laneOut != null

    // Where the time of this send went, in nanoseconds (see [summary]).
    private val startedAt = System.nanoTime()
    private var readNs = 0L
    private var hashNs = 0L
    private var sendNs = 0L
    private var windowWaitNs = 0L
    private var ackWaitNs = 0L
    private var blockedSince = 0L
    private var blockedOnAcks = false
    private var framesSent = 0L

    private fun blocked(onAcks: Boolean) {
        if (blockedSince == 0L) {
            blockedSince = System.nanoTime()
            blockedOnAcks = onAcks
        }
    }

    private fun unblocked() {
        if (blockedSince == 0L) return
        val waited = System.nanoTime() - blockedSince
        if (blockedOnAcks) ackWaitNs += waited else windowWaitNs += waited
        blockedSince = 0L
    }

    /**
     * One line for the debug log when a send is over: bytes, seconds, MB/s, and the milliseconds spent reading the source,
     * hashing, handing frames to the data channel, held back by the channel's buffered amount ("window") and held back
     * waiting for the receiver's acknowledgements ("acks"). The rest is waiting for something else to call this.
     */
    fun summary(): String {
        val seconds = (System.nanoTime() - startedAt) / 1e9
        fun ms(ns: Long) = ns / 1_000_000
        return "send-stats $filename bytes=$totalSize seconds=${"%.1f".format(seconds)} MBps=${"%.1f".format(totalSize / 1e6 / seconds.coerceAtLeast(0.001))} " +
            "frames=$framesSent readMs=${ms(readNs)} hashMs=${ms(hashNs)} sendMs=${ms(sendNs)} windowWaitMs=${ms(windowWaitNs)} ackWaitMs=${ms(ackWaitNs)}"
    }

    fun sourceForRestart(): FileSource = source
    fun metaForRestart(): Map<String, String> = meta
    fun isSpooled(): Boolean = spooled

    val isPaused: String? get() = peerPaused ?: if (noProgress) FileCodes.NO_PROGRESS else null
    val acknowledgedBlocks: Int get() = ackedBlocks

    /** The block hashes read so far: a retry of the same transfer carries them over (the sidecar is never rewritten empty). */
    fun hashesSnapshot(): List<ByteArray> = hashes.toList()

    /** Resume state from a stored checkpoint: the block hashes already acknowledged in an earlier connection. */
    fun restore(acknowledged: List<ByteArray>) {
        hashes.clear()
        hashes.addAll(acknowledged)
    }

    /** The offer; sent on every (re)connection with the same id and token. */
    fun start() {
        saveCheckpoint(force = true)
        send(
            control(WebRtcFileAction.OFFER).copy(
                filename = filename, totalSize = totalSize, mtime = meta["mtime"]?.toLongOrNull() ?: mtime, blockSize = FileV2.BLOCK_BYTES,
                maxFrameBytes = FileV2.FRAME_BYTES_PROVEN,
                clipboard = meta["clipboard"]?.let { true },
                gallery = meta["gallery"]?.let { true },
                lane = if (laneAllowed()) FileLaneSpec(v = FileLaneProtocol.V).also { laneOffered = true } else null,
                mimeType = meta["mimeType"], captureId = meta["captureId"],
                folder = meta["folder"], relpath = meta["relpath"], contentSha256 = meta["contentSha256"],
            ),
        )
    }

    // ------------------------------------------------------------ control

    fun onControl(message: WebRtcFileControl) {
        if (ended) return
        when (message.action) {
            WebRtcFileAction.ACCEPT -> if (state == State.OFFERED) {
                frameBytes = minOf(requireNotNull(message.maxFrameBytes), FileV2.FRAME_BYTES_PROVEN)
                // Ends the transfer if the source changed while its prefix was being checked.
                if (!restartAt(requireNotNull(message.resumeBlock), requireNotNull(message.prefixSha256), pass)) return
                state = State.STREAMING
                // The receiver answered from where it is, not held: a pause that crossed the offer is over (one that still holds comes after this).
                peerPaused = null
                touch()
                openLane(message.lane)
                pump()
            }
            WebRtcFileAction.BLOCK_ACK -> onAck(requireNotNull(message.blockIndex), requireNotNull(message.sha256))
            WebRtcFileAction.BLOCK_NACK ->
                if (message.reason == FileLaneProtocol.NACK_REASON) onLaneNack(requireNotNull(message.blockIndex), requireNotNull(message.pass))
                else onNack(requireNotNull(message.blockIndex), requireNotNull(message.pass))
            // "no-progress" is informational: it never stops the sender.
            WebRtcFileAction.PAUSE -> if (message.reason != FileCodes.NO_PROGRESS) {
                peerPaused = FileCodes.pauseReason(message.reason)
                // A long hold (no space, the person) lets the lane go; a backlog is short and keeps it.
                if (peerPaused != FileCodes.BACKLOG) releaseLane()
            }
            WebRtcFileAction.RESUME -> {
                peerPaused = null
                touch()
                if (message.resumeBlock != null) {
                    if (!restartAt(message.resumeBlock, requireNotNull(message.prefixSha256), requireNotNull(message.pass))) return
                    if (state == State.AWAITING_COMPLETE) state = State.STREAMING
                }
                pump()
            }
            WebRtcFileAction.COMPLETE -> {
                if (message.fileHash.equals(FileHashes.fileHash(hashes), ignoreCase = true) && ackedBlocks == blocksTotal) {
                    finish(Outcome.COMPLETED, null, tellPeer = null, keep = false)
                } else {
                    finish(Outcome.FAILED, "The computer reported a different file than the one sent.", control(WebRtcFileAction.ERROR).copy(code = FileCodes.HASH_MISMATCH, message = "The file does not match."), keep = false)
                }
            }
            WebRtcFileAction.CANCEL, WebRtcFileAction.ERROR -> when {
                message.action == WebRtcFileAction.ERROR && message.code == FileCodes.BUSY -> finish(Outcome.BUSY, null, null, keep = true)
                else -> finish(
                    if (message.action == WebRtcFileAction.CANCEL) Outcome.CANCELLED else Outcome.FAILED,
                    message.message ?: if (message.action == WebRtcFileAction.CANCEL) "The computer cancelled the transfer." else "The computer refused the file.",
                    null, keep = false,
                )
            }
            else -> Unit
        }
    }

    /**
     * Start (or restart) streaming at the receiver's verified block when our hashes agree with its prefix, else at
     * block 0 under the next pass (the receiver adopts the new pass). Hashes we do not hold (a retry, a lost
     * sidecar) are read again from the source, hashing only, exactly as the desk does. False: the source
     * changed or went while that was done, and the transfer has ended.
     */
    private fun restartAt(resumeBlock: Int, prefix: String, pass: Int): Boolean {
        if (resumeBlock in hashes.size + 1..blocksTotal && !rehashPrefix(resumeBlock)) return false
        val agree = resumeBlock <= hashes.size && resumeBlock <= blocksTotal &&
            FileHashes.prefixHash(hashes, resumeBlock).equals(prefix, ignoreCase = true)
        val start = if (agree) resumeBlock else 0
        rewindTo(start)
        ackedBlocks = start
        this.pass = if (agree) pass else (pass + 1) and 0xff
        return true
    }

    /** Reads blocks [hashes].size until [upto] from the source and hashes them (nothing is sent). */
    private fun rehashPrefix(upto: Int): Boolean {
        if (!sourceUnchanged()) return false
        try {
            source.open(hashes.size.toLong() * FileV2.BLOCK_BYTES).use { input ->
                val buffer = ByteArray(FileV2.BLOCK_BYTES)
                while (hashes.size < upto) {
                    val length = minOf(FileV2.BLOCK_BYTES.toLong(), totalSize - hashes.size.toLong() * FileV2.BLOCK_BYTES).toInt()
                    var read = 0
                    while (read < length) {
                        val n = input.read(buffer, read, length - read)
                        if (n < 0) break
                        read += n
                    }
                    if (read < length) {
                        sourceChanged()
                        return false
                    }
                    hashes.add(MessageDigest.getInstance("SHA-256").apply { update(buffer, 0, length) }.digest())
                }
            }
        } catch (error: IOException) {
            fail("The file could not be read.", FileCodes.INTERNAL)
            return false
        }
        return true
    }

    private fun rewindTo(index: Int) {
        while (hashes.size > index) hashes.removeAt(hashes.size - 1)
        moveTo(index)
        if (ackedBlocks > index) ackedBlocks = index
    }

    /** The next frame is the first of block [index]. */
    private fun moveTo(index: Int) {
        cursor = index
        block = null
        blockHash = null
        emitted = 0
        runCatching { stream?.close() }
        stream = null
    }

    // ---------------------------------------------------------------- lanes (W18)

    /** The accept carried a lane: it is dialled (at most 3 s) while nothing is sent; failing, the data channel carries the stream. */
    private fun openLane(spec: FileLaneSpec?) {
        val token = spec?.token ?: return
        val dialler = lanes ?: return
        if (spec.port == null || laneOut != null || laneDialling || !FileLaneProtocol.validToken(token)) return
        laneDialling = true
        dialler.dial(transferId, spec, pass, ackedBlocks) { out ->
            post {
                laneDialling = false
                val abandoned = dialAbandoned.also { dialAbandoned = false }
                if (ended || out == null || abandoned) {
                    out?.close() // let go while it was being made (a pause): nobody is waiting for it
                    if (!ended && !abandoned) noteLaneFailure() // connect refused or past 3 s: the data channel carries it, a re-offer asks again later
                } else {
                    laneOut = out
                    laneWasUp = true
                    out.onFailure = { post { laneFailed() } }
                    touch()
                    // From the settled block on, over the lane (the receiver already put the lane in place when it accepted the token).
                    send(control(WebRtcFileAction.LANE).copy(lane = FileLaneSpec(kind = FileLaneSpec.TCP, startBlock = ackedBlocks, pass = pass)))
                }
                pump()
            }
        }
    }

    /**
     * The lane failed (a write error, the receiver closed it, no block acknowledged for [FileLaneProtocol.STALL_MS]): the data channel
     * carries on from the first unacknowledged block under the next pass, and the receiver is told. Never from 0, never a verified block twice.
     */
    private fun laneFailed() {
        val lane = laneOut ?: return
        runCatching { lane.close() }
        laneOut = null
        if (ended) return
        noteLaneFailure()
        switchToWebRtc(ackedBlocks)
    }

    /**
     * The receiver's word about a lane (`block-nack`, reason `lane`, not a rewind): it saw the lane close or fail under it, or it answers a
     * lane switch of ours with where it stands. Only the current pass counts: the echo of a failover we already made, or the late end of an
     * older lane, names an older pass and changes nothing.
     */
    private fun onLaneNack(blockIndex: Int, nackPass: Int) {
        if (nackPass != pass || state == State.OFFERED) return
        val lane = laneOut
        if (lane == null) {
            // Our own switch, answered: the receiver has verified more than we saw acknowledged, and none of that needs to go again.
            if (state != State.STREAMING || blockIndex !in ackedBlocks + 1..hashes.size) return
            if (blockIndex > cursor) moveTo(blockIndex)
            ackedBlocks = blockIndex
            touch()
            return pump()
        }
        runCatching { lane.close() }
        laneOut = null
        noteLaneFailure()
        switchToWebRtc(minOf(blockIndex, hashes.size, blocksTotal))
    }

    /**
     * The receiver holds the transfer still for a long while: its lane is let go (an idle one would only be found silent by the receiver and
     * counted a failure). No failure is counted and no back-off set; a lane is asked for again once the transfer moves ([maybePromote]).
     */
    private fun releaseLane() {
        if (ended) return
        val lane = laneOut
        if (lane == null) {
            // A dial under way is let go when it completes; nothing was sent on a lane yet.
            if (!laneDialling) return
            dialAbandoned = true
            letGo()
            return
        }
        runCatching { lane.close() }
        laneOut = null
        letGo()
        // Every block acknowledged and `complete` awaited: nothing to carry on, and `done` is not said again.
        if (state != State.AWAITING_COMPLETE) switchToWebRtc(ackedBlocks)
    }

    /** A lane let go by a pause: no failure, no back-off; asked for again after a wait that grows, and not for ever. */
    private fun letGo() {
        laneFailedAt = clock()
        laneReleases++
        laneRetryPending = laneOffered && laneFailures < FileLaneProtocol.MAX_FAILURES && laneReleases < FileLaneProtocol.MAX_FAILURES
    }

    /** The lane being dialled was let go: its connection is closed when it arrives. */
    private var dialAbandoned = false

    /** Times a long pause let the lane go (no failure counted). */
    private var laneReleases = 0

    /** Since when a promotion waits for the blocks in flight to be acknowledged (0: none does). */
    private var promoteSince = 0L

    /** Tests: bytes sent and not yet acknowledged when the last promotion re-offered. */
    internal var promoteInFlight = -1L
        private set

    private fun laneAllowed() = laneFailures < FileLaneProtocol.MAX_FAILURES && lanes?.cooling(clock()) != true && lanes?.canOffer(totalSize) == true

    private fun noteLaneFailure() {
        laneFailures++
        laneFailedAt = clock()
        laneRetryPending = laneFailures < FileLaneProtocol.MAX_FAILURES
        lanes?.failed(laneFailedAt)
    }

    /**
     * Promotion: a failed lane is asked for again by a re-offer (the receiver answers with where it is and a fresh token) after
     * 10 s, doubling with each failure of this transfer, while the LAN path still holds, the peer's back-off is over, and the
     * transfer has not failed [FileLaneProtocol.MAX_FAILURES] times.
     */
    private fun maybePromote(now: Long) {
        if (!canPromote(now)) {
            promoteSince = 0L // whatever started a wait for acknowledgements has gone: never leave the stream held
            return
        }
        // The receiver restarts at its verified block and what is in flight past it is thrown away: finish the block in progress and
        // let the acknowledgements catch up first (PROMOTE_DRAIN_MS at most, then it goes ahead anyway).
        if (promoteSince == 0L) promoteSince = maxOf(now, 1L)
        if (!(emitted == 0 && sentBytes() == ackedBytes()) && now - promoteSince < FileLaneProtocol.PROMOTE_DRAIN_MS) return
        promoteInFlight = sentBytes() - ackedBytes()
        promoteSince = 0L
        laneRetryPending = false
        pass = (pass + 1) and 0xff // the receiver tells the restarted stream from frames still in the pipe by its pass
        state = State.OFFERED
        start()
    }

    private fun canPromote(now: Long): Boolean {
        if (!laneRetryPending || !laneOffered || laneOut != null || laneDialling || state != State.STREAMING || peerPaused != null) return false
        val wait = FileLaneProtocol.RETRY_MS shl (laneFailures + laneReleases - 1).coerceIn(0, 5)
        return now - laneFailedAt >= wait && laneAllowed()
    }

    private fun switchToWebRtc(from: Int) {
        // The hashes stay: the receiver may answer that it verified blocks we saw no acknowledgement of ([onLaneNack]).
        moveTo(from)
        ackedBlocks = from
        pass = (pass + 1) and 0xff
        if (state == State.AWAITING_COMPLETE) state = State.STREAMING
        send(control(WebRtcFileAction.LANE).copy(lane = FileLaneSpec(kind = FileLaneSpec.WEBRTC, startBlock = from, pass = pass)))
        touch()
        pump()
    }

    private fun onAck(index: Int, sha: String) {
        // [cursor]: a block not sent (yet, or not again since a lane failed) is not acknowledged.
        if (state == State.OFFERED || index !in 0 until cursor || index + 1 <= ackedBlocks) return
        if (!sha.equals(hashes[index].toHex(), ignoreCase = true)) {
            // The receiver verified a block that is not the one we read: read and send it again under the next pass.
            if (++rewinds > FileV2.MAX_REWINDS) {
                return finish(Outcome.FAILED, "The file got damaged on the way and could not be fixed.", control(WebRtcFileAction.ERROR).copy(code = FileCodes.HASH_MISMATCH, message = "Too many damaged blocks."), keep = false)
            }
            rewindTo(index)
            pass = (pass + 1) and 0xff
            if (state == State.AWAITING_COMPLETE) state = State.STREAMING
            touch()
            return pump()
        }
        unsavedBlocks += index + 1 - ackedBlocks
        ackedBlocks = index + 1
        touch()
        report(force = ackedBlocks == blocksTotal)
        saveCheckpoint(force = false)
        pump()
    }

    private fun onNack(index: Int, newPass: Int) {
        if (state == State.OFFERED || index !in 0 until maxOf(1, hashes.size + 1)) return
        if (++rewinds > FileV2.MAX_REWINDS) {
            return finish(Outcome.FAILED, "The file got damaged on the way and could not be fixed.", control(WebRtcFileAction.ERROR).copy(code = FileCodes.HASH_MISMATCH, message = "Too many damaged blocks."), keep = false)
        }
        rewindTo(index)
        pass = newPass
        if (state == State.AWAITING_COMPLETE) state = State.STREAMING
        touch()
        pump()
    }

    // ------------------------------------------------------------- sending

    /** Sends frames while the window allows; call after any event that may have opened it. */
    fun pump() {
        if (ended || state != State.STREAMING || peerPaused != null || laneDialling) return
        try {
            while (true) {
                if ((laneOut?.buffered() ?: link.bufferedAmount()) >= FileV2.IN_FLIGHT_TARGET) return blocked(onAcks = false)
                if (sentBytes() - ackedBytes() >= FileV2.UNACKED_MAX) return blocked(onAcks = true)
                unblocked()
                if (cursor >= blocksTotal) {
                    // Everything is read; once it is all acknowledged, one last look at the source before `done`.
                    if (ackedBlocks == blocksTotal) {
                        if (!sourceUnchanged()) return
                        sendDone()
                    }
                    return
                }
                // A lane promotion waits for the blocks in flight: the block in progress is finished, no new one begins.
                if (promoteSince != 0L && emitted == 0 && clock() - promoteSince < 2 * FileLaneProtocol.PROMOTE_DRAIN_MS) return
                if (block == null && !prepareBlock()) return
                emitFrame()
            }
        } catch (error: Throwable) {
            when {
                linkClosed(error) -> suspend()
                error is IOException -> fail("The file could not be read.", FileCodes.INTERNAL)
                else -> throw error
            }
        }
    }

    private fun sentBytes(): Long = minOf(totalSize, cursor.toLong() * FileV2.BLOCK_BYTES + emitted)

    private fun ackedBytes(): Long = minOf(totalSize, ackedBlocks.toLong() * FileV2.BLOCK_BYTES)

    private var spare: ByteArray? = null

    /** Reads and hashes block [cursor] straight from the source; false if the transfer ended instead. */
    private fun prepareBlock(): Boolean {
        if (!sourceUnchanged()) return false
        val offset = cursor.toLong() * FileV2.BLOCK_BYTES
        val length = minOf(FileV2.BLOCK_BYTES.toLong(), totalSize - offset).toInt()
        val input = stream ?: source.open(offset).also { stream = it }
        val buffer = block?.takeIf { it.size >= length } ?: spare?.takeIf { it.size >= length } ?: ByteArray(FileV2.BLOCK_BYTES)
        val readStart = System.nanoTime()
        var read = 0
        while (read < length) {
            val n = input.read(buffer, read, length - read)
            if (n < 0) break
            read += n
        }
        if (read < length) {
            sourceChanged()
            return false
        }
        val hashStart = System.nanoTime()
        readNs += hashStart - readStart
        val digest = MessageDigest.getInstance("SHA-256").apply { update(buffer, 0, length) }.digest()
        hashNs += System.nanoTime() - hashStart
        block = buffer
        blockLength = length
        blockHash = digest
        if (hashes.size == cursor) hashes.add(digest)
        emitted = 0
        return true
    }

    private fun emitFrame() {
        val data = requireNotNull(block)
        val count = minOf(FileV2.payloadCapacity(frameBytes), blockLength - emitted)
        val last = emitted + count == blockLength
        val sendStart = System.nanoTime()
        val frame = FileFrame.encode(uuid, pass, cursor, cursor.toLong() * FileV2.BLOCK_BYTES + emitted, data, emitted, count, if (last) blockHash else null)
        val lane = laneOut
        if (lane != null) {
            try {
                lane.write(frame)
            } catch (error: IOException) {
                // Not sent: the stream goes on from the first unacknowledged block on the data channel (on this thread, now).
                laneFailed()
                return
            }
        } else {
            link.sendFrame(frame)
        }
        sendNs += System.nanoTime() - sendStart
        framesSent++
        emitted += count
        if (last) {
            cursor++
            spare = block // the next block is read into the same 1 MiB, not a fresh one
            block = null
            emitted = 0
        }
        report(force = false)
    }

    private fun sendDone() {
        if (state == State.AWAITING_COMPLETE) return
        state = State.AWAITING_COMPLETE
        send(control(WebRtcFileAction.DONE).copy(fileHash = FileHashes.fileHash(hashes), blocks = blocksTotal, totalSize = totalSize))
    }

    private fun sourceUnchanged(): Boolean {
        val stat = source.stat()
        if (stat == null) {
            finish(Outcome.FAILED, "The file no longer exists.", control(WebRtcFileAction.CANCEL).copy(code = FileCodes.SOURCE_GONE, message = "The file no longer exists."), keep = false)
            return false
        }
        if (stat.size != totalSize || stat.mtime != mtime) {
            sourceChanged()
            return false
        }
        return true
    }

    private fun sourceChanged() = finish(
        Outcome.SOURCE_CHANGED, "The file changed while it was being sent.",
        control(WebRtcFileAction.CANCEL).copy(code = FileCodes.SOURCE_CHANGED, message = "The file changed while it was being sent."), keep = false,
    )

    // -------------------------------------------------------------- clock

    fun tick(now: Long) {
        if (ended) return
        saveCheckpoint(force = false)
        // A lane stalls only while this side is sending and nobody is holding it: not while the receiver is paused, nor waiting for `complete`.
        if (laneOut != null && state == State.STREAMING && peerPaused == null && !noProgress && sentBytes() > ackedBytes() &&
            now - lastProgressAt >= FileLaneProtocol.STALL_MS
        ) laneFailed()
        if (peerPaused == null && !noProgress && now - lastProgressAt >= FileV2.NO_PROGRESS_MS) {
            noProgress = true
            send(control(WebRtcFileAction.PAUSE).copy(reason = FileCodes.NO_PROGRESS))
        }
        maybePromote(now)
        pump() // a wake-up for a window that opened without an event
    }

    private fun touch() {
        lastProgressAt = clock()
        if (noProgress) {
            noProgress = false
            send(control(WebRtcFileAction.RESUME))
        }
    }

    private fun report(force: Boolean) {
        val now = clock()
        if (!force && now - lastReportAt < REPORT_INTERVAL_MS) return
        lastReportAt = now
        listener.progress(this, minOf(totalSize, ackedBytes() + if (block != null) emitted else 0))
    }

    // ------------------------------------------------------- persistence

    private fun saveCheckpoint(force: Boolean) {
        val now = clock()
        val due = force || unsavedBlocks >= FileV2.CHECKPOINT_BLOCKS || (unsavedBlocks > 0 && now - lastCheckpointAt >= FileV2.CHECKPOINT_MS)
        if (!due) return
        // Every hash read so far, not only the acknowledged ones: the receiver may have verified blocks whose
        // acknowledgement was still on the wire when the link dropped, and a resume must agree with it.
        val read = hashes.toList()
        // Never an empty sidecar over a stored one: a sender that has read nothing yet has nothing to add.
        if ((read.isEmpty() || store.writeBlocks(transferId, read)) &&
            store.save(
                FileCheckpoint(
                    transferId, "send", token, wire.peerDeviceId, filename, totalSize, mtime, ackedBlocks,
                    sourceUri = source.persistentUri, spooled = spooled, meta = meta,
                ),
            )
        ) unsavedBlocks = 0
        lastCheckpointAt = now
    }

    /** The link went away: what is acknowledged is kept (to the block) for the next connection. */
    fun suspend() {
        if (ended) return
        saveCheckpoint(force = true)
        close()
        ended = true
        state = State.ENDED
        listener.ended(this, Outcome.SUSPENDED, null)
    }

    /** The person (or the Bucket) cancelled it. */
    fun cancel(code: String, message: String) =
        finish(Outcome.CANCELLED, message, control(WebRtcFileAction.CANCEL).copy(code = code, message = message), keep = false)

    private fun fail(message: String, code: String) =
        finish(Outcome.FAILED, message, control(WebRtcFileAction.ERROR).copy(code = code, message = message), keep = false)

    private fun finish(outcome: Outcome, message: String?, tellPeer: WebRtcFileControl?, keep: Boolean) {
        if (ended) return
        // A transfer a lane carried to the end without a failure clears the peer's back-off.
        if (outcome == Outcome.COMPLETED && laneWasUp && laneFailures == 0) lanes?.clean()
        ended = true
        state = State.ENDED
        close()
        tellPeer?.let { runCatching { link.sendControl(it) } }
        if (!keep) store.remove(transferId)
        listener.ended(this, outcome, message)
    }

    private fun close() {
        runCatching { laneOut?.close() }
        laneOut = null
        runCatching { stream?.close() }
        stream = null
        block = null
        spare = null
    }

    private fun send(control: WebRtcFileControl) {
        try {
            link.sendControl(control)
        } catch (error: Throwable) {
            if (linkClosed(error)) suspend() else throw error
        }
    }

    private fun control(action: WebRtcFileAction) = WebRtcFileControl(
        action = action, transferId = transferId, deviceId = wire.senderDeviceId, sessionId = wire.sessionId,
        connectionGeneration = wire.generation, transferToken = token,
    )

    companion object {
        const val REPORT_INTERVAL_MS = 250L
    }
}
