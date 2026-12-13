/*
 * SPDX-FileCopyrightText: 2026 DeskLink contributors
 *
 * SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only OR LicenseRef-KDE-Accepted-GPL
 */
package org.desklink.mobile.plugins.notes

import org.desklink.mobile.NetworkPacket
import org.desklink.mobile.R
import org.desklink.mobile.helpers.RateLimiter
import org.desklink.mobile.helpers.ThreadHelper
import org.desklink.mobile.plugins.Plugin
import org.desklink.mobile.plugins.PluginFactory.LoadablePlugin
import org.desklink.mobile.plugins.notes.att.AttHub
import org.desklink.mobile.plugins.notes.att.Attachments
import org.desklink.mobile.plugins.notes.att.NotesAttOps
import org.desklink.mobile.protocol.desklinkv9.DeskLinkProtocol
import org.desklink.mobile.webrtc.SyncDigest
import org.desklink.mobile.webrtc.WebRtcFeatureProfile

/**
 * Snippets and notes with this desk (F6). Neither side owns them: both send an index on
 * feature-ready and fetch what they lack; [NotesStore] keeps them and pushes local edits. Turning
 * this off or unpairing never deletes them (they are the person's).
 */
@LoadablePlugin
class NotesPlugin : Plugin() {
    override val displayName: String
        get() = context.getString(R.string.notes_title)

    override val description: String
        get() = context.getString(R.string.pref_plugin_notes_desc)

    override val supportedPacketTypes: Array<String> = arrayOf(DeskLinkProtocol.PACKET_TYPE_SNIPPETS, DeskLinkProtocol.PACKET_TYPE_NOTES)

    override val outgoingPacketTypes: Array<String> = supportedPacketTypes

    override fun onFeatureReady() {
        // One notebook per phone on each computer: notes sync only with computers, never phone to phone.
        if (!syncsWith(device)) return
        ThreadHelper.execute {
            // Per index: on a new link the desk may already hold exactly this one.
            NotesStore.indexes(context, device.deviceId, peerHasMeta(device.deviceId)).groupBy { it.type }.forEach { (type, packets) ->
                val feature = if (type == DeskLinkProtocol.PACKET_TYPE_NOTES) SyncDigest.NOTES else SyncDigest.SNIPPETS
                device.sendSnapshot(feature, indexRev(packets), packets)
            }
            // Attachments (notes-att-v1): only with a desk that lists the capability both ways; the session asks for missing blobs.
            if (peerHasAtt(device.deviceId)) AttHub.open(context, device.deviceId)
        }
    }

    override fun onFeatureLost() = AttHub.close(device.deviceId)

    override fun onCreate(): Boolean {
        // The 7-day blob grace is checked once a day, off the main thread.
        ThreadHelper.execute { runCatching { Attachments.sweepIfDue(context) } }
        return true
    }

    /** A desk's index, fetches and pushes: a busy sync is a few packets a second, a flood is dropped. */
    private val limiter = RateLimiter(MAX_PACKETS_PER_MINUTE, 60_000, "DeskLink/Notes")

    override fun onPacketReceived(np: NetworkPacket): Boolean {
        if (ShelfKind.of(np.type) == null) return false
        if (!syncsWith(device)) {
            android.util.Log.i("DeskLink/Notes", "Notes from ${device.name} ignored: notes sync only with computers, never phone to phone")
            return true
        }
        if (!limiter.allow(np.type)) return true
        if (NotesAttOps.isAttOp(np)) {
            // From a desk without the capability an att op is not ours to answer (nothing att-specific is ever sent to it).
            if (peerHasAtt(device.deviceId)) ThreadHelper.execute { AttHub.session(device.deviceId)?.onPacket(np) }
            return true
        }
        ThreadHelper.execute {
            NotesStore.onPacket(context, np, device.deviceId, peerHasMeta(device.deviceId)).forEach(device::sendPacket)
            // A note landed: the blobs its manifest names may be missing here.
            if (peerHasAtt(device.deviceId) && np.getStringOrNull("op") == "items") AttHub.noteChanged(device.deviceId)
        }
        return true
    }

    companion object {
        /** Notes sync with computers only: each keeps one notebook per phone, and nothing passes from phone to phone. */
        fun syncsWith(device: org.desklink.mobile.Device): Boolean =
            org.desklink.mobile.plugins.permissions.PeerKind.of(device.deviceType) == org.desklink.mobile.plugins.permissions.PeerKind.DESKTOP

        /**
         * The index's rev from its content only: every `id@modified@deleted`, sorted. A packet's own
         * serialization carries a timestamp id, so hashing it would change the rev on every call.
         */
        /** Whether [deviceId] confirmed `desklink.notes.meta.v1` both ways in its handover (as the fast lane is checked). */
        fun peerHasMeta(deviceId: String): Boolean = DeskLinkProtocol.PACKET_TYPE_NOTES_META_V1.let { type ->
            WebRtcFeatureProfile.peer(deviceId)?.let { type in it.incoming && type in it.outgoing } == true
        }

        /** Whether [deviceId] confirmed `desklink.notes.att.v1` (and meta v1) both ways: only then is anything att-specific sent. */
        fun peerHasAtt(deviceId: String): Boolean = DeskLinkProtocol.PACKET_TYPE_NOTES_ATT_V1.let { type ->
            peerHasMeta(deviceId) && WebRtcFeatureProfile.peer(deviceId)?.let { type in it.incoming && type in it.outgoing } == true
        }

        fun indexRev(packets: List<NetworkPacket>): String = SyncDigest.rev(
            packets.flatMap { packet ->
                val items = packet.getJSONArray("items") ?: org.json.JSONArray()
                (0 until items.length()).mapNotNull { items.optJSONObject(it) }
                    .map { "${it.optString("id")}@${it.optLong("modified")}@${it.optBoolean("deleted", false)}" + Shelf.mhOf(it)?.let { mh -> "@$mh" }.orEmpty() }
            }.sorted(),
        )

        /** Per type per desk: a 4,000-note first sync is ~40 fetch replies plus pushes, well under this. */
        const val MAX_PACKETS_PER_MINUTE = 240
    }
}
