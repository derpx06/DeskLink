/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.protocol.desklinkv9

import org.desklink.mobile.protocol.desklinkv9.DeskLinkProtocol as P

/**
 * Neutral capabilities for the identity (`caps`, docs/ANY-TO-ANY.md section 1), the desktop's `caps.rs` `derive` plus a phone's
 * halves. A peer that gets any `caps` stops deriving them from the lists, so this sends the whole set the desk would have derived
 * for a phone, plus `bucket.vv2`.
 */
object Caps {
    const val BUCKET_VV2 = "bucket.vv2"

    /** Capability for `desklink.fix.request` (docs/HEALTH.md): in [local] when the plugin lists the packet both ways. */
    const val FIXREQUEST_V1 = "fixrequest.v1"

    /** What a computer says it cannot do at all (a Windows one says these). An older one says none of them, which means "as before". */
    const val EXTEND_NONE = "extend.none"
    const val MIC_NONE = "mic.none"
    const val UNLOCK_NONE = "unlock.none"
    const val DND_NONE = "dnd.none"

    /** The "cannot" part of a peer's [caps]; empty for a peer that sends none. */
    fun lacks(caps: Set<String>?): Set<String> = caps.orEmpty().intersect(setOf(EXTEND_NONE, MIC_NONE, UNLOCK_NONE, DND_NONE))

    /** What the desk assumes of a phone or tablet that sends no caps (`MOBILE_HALVES`). */
    private val MOBILE_HALVES = listOf("glide.receive", "unlock.approve", "terminal.client", "telephony.host", "contacts.host", "dnd.host")

    fun local(incoming: Set<String>, outgoing: Set<String>): Set<String> {
        val either = { t: String -> t in incoming || t in outgoing }
        val caps = sortedSetOf(BUCKET_VV2)
        caps += MOBILE_HALVES
        if (listOf(P.PACKET_TYPE_SCREEN_REQUEST, P.PACKET_TYPE_SCREEN_READY, P.PACKET_TYPE_SCREEN_ERROR, P.PACKET_TYPE_SCREEN_STOP).any(either)) caps += listOf("screen.share", "screen.view")
        if (P.PACKET_TYPE_MOUSEPAD_REQUEST in incoming) caps += "control.host"
        if (P.PACKET_TYPE_MOUSEPAD_REQUEST in outgoing) caps += "control.client"
        if (P.PACKET_TYPE_NOTIFICATION in outgoing) caps += "notify.send"
        if (P.PACKET_TYPE_NOTIFICATION in incoming) caps += "notify.receive"
        if (either(P.PACKET_TYPE_SHARE_REQUEST)) caps += "files"
        if (either(P.PACKET_TYPE_NOTES)) caps += "notes"
        if (either(P.PACKET_TYPE_CLIPBOARD)) caps += "clipboard"
        if (either(P.PACKET_TYPE_MPRIS)) caps += "media"
        if (P.PACKET_TYPE_FIX_REQUEST in incoming && P.PACKET_TYPE_FIX_REQUEST in outgoing) caps += FIXREQUEST_V1
        if (P.PACKET_TYPE_SHARE_INPUT_DEVICES_REQUEST in outgoing) caps += "glide.send"
        if (P.PACKET_TYPE_SHARE_INPUT_DEVICES_REQUEST in incoming) caps += "glide.receive"
        // The desktop's own halves are never a phone's.
        caps -= setOf("glide.send", "keepawake.host", "unlock.host", "terminal.host", "dnd.client", "telephony.client", "contacts.client")
        return caps
    }
}
