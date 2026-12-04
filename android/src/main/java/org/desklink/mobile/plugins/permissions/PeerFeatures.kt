/*
 * SPDX-FileCopyrightText: 2026 DeskLink contributors
 *
 * SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only OR LicenseRef-KDE-Accepted-GPL
 */

package org.desklink.mobile.plugins.permissions

import org.desklink.mobile.webrtc.WebRtcFeatureProfile

/** The effective view of one feature with one live peer: what the screens read ([effective], docs/ANY-TO-ANY.md section 3). */
object PeerFeatures {
    /**
     * Step 1 from the real handover: before it is recorded the types are unknown (connecting); after it, every one of [types] must be
     * in the peer's incoming list (this app sends them) and in this profile (`peerAccepts`). Never the identity capability list.
     */
    fun negotiation(deviceId: String, types: List<String>): Negotiation = when {
        WebRtcFeatureProfile.peer(deviceId) == null -> Negotiation.CONNECTING
        types.all { WebRtcFeatureProfile.peerAccepts(deviceId, it) } -> Negotiation.OK
        else -> Negotiation.UNSUPPORTED
    }

    /**
     * [key] with [deviceId] from its live report. A feature without a grant ([key] null: ring, lock, ping...) needs only the
     * handover. [localBlocked] is what this device lacks to use it (an OS reason), if anything.
     */
    fun effective(deviceId: String, key: String?, types: List<String>, localBlocked: String? = null): Effective {
        // This device is the actor (a phone or a tablet); an impossible pair is greyed whatever the link says.
        val target = org.desklink.mobile.DeskLinkApplication.getInstance().getDevice(deviceId)?.let { PeerKind.of(it.deviceType) } ?: PeerKind.DESKTOP
        if (key != null && !Compat.supported(PeerKind.PHONE, target, key)) return Effective.Disabled(Neutral.NOT_SUPPORTED)
        val negotiation = negotiation(deviceId, types)
        if (key == null) return effective(negotiation, "", Grant.ON, null, localBlocked)
        return effective(negotiation, key, PeerPermissions.get(deviceId), localBlocked)
    }

    /** What the peer allows now, as neutral keys: `on` or `ask` and not blocked. */
    fun allowed(deviceId: String): List<String> =
        PeerPermissions.get(deviceId)?.let { r -> Neutral.KEYS.filter { r.grantOf(it) != Grant.OFF } }.orEmpty()
}
