/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.plugins.notes.att

import android.content.Context
import android.os.SystemClock
import org.desklink.mobile.DeskLinkApplication
import org.desklink.mobile.Device
import org.desklink.mobile.NetworkPacket
import org.desklink.mobile.protocol.desklinkv9.DeskLinkProtocol
import org.desklink.mobile.webrtc.FileSource
import java.io.File
import java.io.InputStream

/** A blob read in place for a send: decrypted a block at a time, never copied out. */
class BlobFileSource(private val store: AttBlobStore, private val hash: String) : FileSource {
    override fun stat(): FileSource.Stat? = store.size(hash)?.let { FileSource.Stat(it, 0L) }

    override fun open(offset: Long): InputStream = store.open(hash, offset)
}

/**
 * The live attachment sessions, one per desk that has `desklink.notes.att.v1` (and only those: toward any other peer nothing
 * att-specific is ever sent). The transfer manager asks it about `notes-att` offers.
 */
object AttHub {
    /** The `folder` of an offer that carries a notes attachment (notes-att-v1 section 5). */
    const val FOLDER = "notes-att"

    private val sessions = HashMap<String, AttSync>()
    private val sends = HashSet<String>()

    @Synchronized fun session(deviceId: String): AttSync? = sessions[deviceId]

    /** Whether a desk with the capability is connected (so a missing blob is on its way rather than waiting). */
    @Synchronized fun connected(): Boolean = connectedForTest ?: sessions.isNotEmpty()

    /** Tests (screenshots) say whether a desk is connected. */
    @Volatile internal var connectedForTest: Boolean? = null

    @Synchronized fun sending(): Set<String> = sends.toSet()

    /** A desk with the capability is ready: its session starts clean (tries are per connection) and asks for what is missing. */
    fun open(context: Context, deviceId: String) {
        val app = context.applicationContext
        val device = DeskLinkApplication.getInstance().getDevice(deviceId) ?: return
        lateinit var session: AttSync
        session = AttSync(
            store = { Attachments.store(app) },
            wants = { Attachments.wants(app, deviceId) },
            may = { hash -> Attachments.names(app, deviceId, hash) },
            out = { device.sendPacket(it) },
            startSend = { hash, size -> send(app, device, session, hash, size) },
            now = { SystemClock.elapsedRealtime() },
            later = { delay, block ->
                android.os.Handler(android.os.Looper.getMainLooper()).postDelayed({
                    // Only the session that is still the desk's current one asks again.
                    if (synchronized(this) { sessions[deviceId] } === session) org.desklink.mobile.helpers.ThreadHelper.execute { block() }
                }, delay)
            },
        )
        synchronized(this) { sessions.put(deviceId, session) }?.closed()
        session.scan()
    }

    fun close(deviceId: String) {
        synchronized(this) { sessions.remove(deviceId) }?.closed()
    }

    private fun send(context: Context, device: Device, session: AttSync, hash: String, size: Long) {
        synchronized(this) { sends += hash }
        val finish = { synchronized(this) { sends -= hash }; session.sendEnded(hash) }
        device.sendBulk(
            NetworkPacket(DeskLinkProtocol.PACKET_TYPE_SHARE_REQUEST).apply {
                this["filename"] = hash
                this["folder"] = FOLDER
                this["relpath"] = hash
                this["mtime"] = 0L
                this["contentSha256"] = hash
                payload = NetworkPacket.Payload(size).also { it.source = BlobFileSource(Attachments.store(context), hash) }
            },
            object : Device.SendPacketStatusCallback() {
                override fun onSuccess() = finish()
                override fun onFailure(e: Throwable) {
                    android.util.Log.w("DeskLink/NotesAtt", "A blob was not sent: ${e.javaClass.simpleName}")
                    finish()
                }
            },
        )
    }

    // ---- what the transfer manager asks ------------------------------------------------------------------------------

    /** An offer of [hash] with [size]: taken only when this phone asked for it. */
    fun accepts(deviceId: String, hash: String, size: Long): Boolean = session(deviceId)?.accepts(hash, size) == true

    fun progress(deviceId: String, hash: String, done: Long, total: Long) {
        session(deviceId)?.progress(hash, done, total)
    }

    /** The file arrived at [partial]; throws when it is not what was asked for (the receiver then tells the sender it failed). */
    fun arrived(deviceId: String, hash: String, partial: File) {
        val s = session(deviceId) ?: run { partial.delete(); throw java.io.IOException("no attachment session") }
        if (!s.received(hash, partial)) throw java.io.IOException("attachment refused")
    }

    fun receiveEnded(deviceId: String, hash: String) {
        session(deviceId)?.receiveEnded(hash)
    }

    /** A note was merged from [deviceId]: its blobs may be missing here. */
    fun noteChanged(deviceId: String) {
        session(deviceId)?.let { it.peerNoteChanged(); it.scan() }
    }

    /** "Retry" on a note's failed files: every session asks again. */
    fun retry() {
        val all = synchronized(this) { sessions.values.toList() }
        all.forEach { it.retry() }
    }

    fun failed(): Set<String> = synchronized(this) { sessions.values.toList() }.flatMap { it.failed() }.toSet()
}
