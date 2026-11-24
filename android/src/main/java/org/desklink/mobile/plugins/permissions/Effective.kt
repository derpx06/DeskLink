/*
 * SPDX-FileCopyrightText: 2026 DeskLink contributors
 *
 * SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only OR LicenseRef-KDE-Accepted-GPL
 */

package org.desklink.mobile.plugins.permissions

/** What one feature with one peer is right now (docs/ANY-TO-ANY.md section 3). The UI renders only this. */
sealed interface Effective {
    /** Works now (the peer may still prompt its person each time when its grant is `ask`). */
    data object Enabled : Effective

    /** The peer has it off: the button reads "Ask <peer> to allow", and only its person can turn it on. */
    data class AskPeer(val key: String) : Effective

    /** Cannot work now, for [reason] (a [Neutral] blocked reason, [CONNECTING], or a local OS reason). */
    data class Disabled(val reason: String) : Effective

    companion object {
        /** No handover yet: the packet types both sides carry are not known. */
        const val CONNECTING = "connecting"
    }
}

/** Step 1 of the effective view: the handover intersection (`peerAccepts` / `peerSends`), never the identity capability list. */
enum class Negotiation { CONNECTING, UNSUPPORTED, OK }

/**
 * The one effective-view function (pinned against the shared fixture `permissions.json`, `effective`):
 * 1. [negotiation]: no handover yet is `Disabled(connecting)`; a handover without the packet types is `Disabled(not_supported)`.
 * 2. The peer's grant for [key]: [peerBlocked] is `Disabled(reason)` whatever the grant says (blocked reads as off); `on` and `ask`
 *    are enabled; `off` or never reported ([peerGrant] null) is `AskPeer(key)`.
 * 3. [localBlocked], what this device needs to use it (an OS permission...), else `Disabled(reason)`.
 */
fun effective(negotiation: Negotiation, key: String, peerGrant: Grant?, peerBlocked: String?, localBlocked: String?): Effective = when {
    negotiation == Negotiation.CONNECTING -> Effective.Disabled(Effective.CONNECTING)
    negotiation == Negotiation.UNSUPPORTED -> Effective.Disabled(Neutral.NOT_SUPPORTED)
    peerBlocked != null -> Effective.Disabled(peerBlocked)
    peerGrant == null || peerGrant == Grant.OFF -> Effective.AskPeer(key)
    localBlocked != null -> Effective.Disabled(localBlocked)
    else -> Effective.Enabled
}

/** [effective] for a peer's [report] (null: it never reported). */
fun effective(negotiation: Negotiation, key: String, report: PermissionReport?, localBlocked: String? = null): Effective =
    effective(negotiation, key, report?.grantOf(key), report?.blockedReason(key), localBlocked)
