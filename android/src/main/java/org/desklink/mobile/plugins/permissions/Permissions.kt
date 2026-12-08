/*
 * SPDX-FileCopyrightText: 2026 DeskLink contributors
 *
 * SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only OR LicenseRef-KDE-Accepted-GPL
 */

package org.desklink.mobile.plugins.permissions

import android.util.Log
import org.desklink.mobile.NetworkPacket
import org.desklink.mobile.protocol.desklinkv9.DeskLinkProtocol
import org.desklink.mobile.webrtc.SyncDigest
import org.json.JSONObject

/**
 * The neutral permission vocabulary of `desklink.permissions` (docs/ANY-TO-ANY.md section 2): one set of keys, three states and
 * a closed set of blocked reasons, identical on every device kind. Pinned against the shared fixture `permissions.json`.
 */
object Neutral {
    const val SCREEN = "screen"
    const val CONTROL = "control"
    const val NOTIFICATIONS = "notifications"
    const val CLIPBOARD = "clipboard"
    const val FILES = "files"
    const val TERMINALS = "terminals"
    const val GLIDE = "glide"
    const val UNLOCK = "unlock"
    const val PHOTOS = "photos"
    const val CONTACTS = "contacts"
    const val CALLS = "calls"
    const val MEDIA = "media"
    const val DND = "dnd"
    const val KEEP_AWAKE = "keepAwake"

    val KEYS = listOf(SCREEN, CONTROL, NOTIFICATIONS, CLIPBOARD, FILES, TERMINALS, GLIDE, UNLOCK, PHOTOS, CONTACTS, CALLS, MEDIA, DND, KEEP_AWAKE)

    const val ACCESSIBILITY_OFF = "accessibility_off"
    const val OS_PERMISSION_MISSING = "os_permission_missing"
    const val LOCKED = "locked"
    const val NOT_SUPPORTED = "not_supported"
    const val NEEDS_USER_PRESENT = "needs_user_present"

    val BLOCKED_REASONS = listOf(ACCESSIBILITY_OFF, OS_PERMISSION_MISSING, LOCKED, NOT_SUPPORTED, NEEDS_USER_PRESENT)

    /** The legacy `desklink.settings` / asks.json keys, mapped to the neutral ones (both directions are used: see [legacyAskKey]). */
    val LEGACY_TO_NEUTRAL = mapOf(
        "glide" to GLIDE, "contacts" to CONTACTS, "notifications" to NOTIFICATIONS, "calls" to CALLS, "media" to MEDIA,
        "photos" to PHOTOS, "galleryAccepted" to PHOTOS, "dnd" to DND, "dndSync" to DND, "clipboard" to CLIPBOARD,
        "control" to CONTROL, "terminalAccess" to TERMINALS, "unlockNearby" to UNLOCK, "keepAwakeAllowed" to KEEP_AWAKE,
    )

    /** The neutral key for a wire key of either vocabulary; null for anything else. */
    fun fromWire(key: String): String? = LEGACY_TO_NEUTRAL[key] ?: key.takeIf { it in KEYS }

    /** What an older desk calls the keys it can be asked for (asks.json toDesk); every other neutral key is its own name. */
    private val ASK_LEGACY = mapOf(TERMINALS to "terminalAccess", UNLOCK to "unlockNearby", PHOTOS to "galleryAccepted", KEEP_AWAKE to "keepAwakeAllowed", DND to "dndSync")

    /** The key to put in `settings.request {set:{...}}` for a peer that only knows the legacy names. */
    fun legacyAskKey(neutral: String): String = ASK_LEGACY[neutral] ?: neutral

    /**
     * Keys an older peer (no `desklink.permissions`) has no switch for: it never gated them, so its absence of a report means on.
     * Everything else it does not report reads off, so it is asked.
     */
    val UNGATED_BY_LEGACY_PEERS = setOf(SCREEN, FILES)
}

enum class Grant(val wire: String) {
    ON("on"), OFF("off"), ASK("ask");

    companion object {
        fun of(wire: String?): Grant? = entries.firstOrNull { it.wire == wire }
    }
}

/**
 * What one device allows ANOTHER to do to it. A report, never a command: nothing local changes because a peer sent one.
 * [legacy] marks a report derived from an older peer's `desklink.settings` (never on the wire).
 */
data class PermissionReport(
    val rev: String,
    val grants: Map<String, Grant>,
    val blocked: Map<String, String> = emptyMap(),
    val legacy: Boolean = false,
    /** docs/HEALTH.md: the unmet requirements the reporter lists about itself (`req`), and its schema (`health`; 0 = an older peer). */
    val req: List<Health.Reported> = emptyList(),
    val health: Int = 0,
    /** docs/HEALTH.md section 4: what the reporter answered to fix requests it could not or would not act on (`ans`). */
    val ans: List<FixAnswer> = emptyList(),
) {
    /** What the peer's person allows: a blocked key reads off, a missing one off; an older peer's ungated keys read on. */
    fun grantOf(key: String): Grant = when {
        key in blocked -> Grant.OFF
        key in grants -> grants.getValue(key)
        legacy && key in Neutral.UNGATED_BY_LEGACY_PEERS -> Grant.ON
        else -> Grant.OFF
    }

    fun blockedReason(key: String): String? = blocked[key]

    fun toPacket(): NetworkPacket = NetworkPacket(DeskLinkProtocol.PACKET_TYPE_PERMISSIONS).apply {
        this["rev"] = rev
        this["grants"] = JSONObject().also { body -> Neutral.KEYS.forEach { key -> grants[key]?.let { body.put(key, it.wire) } } }
        this["blocked"] = JSONObject().also { body -> Neutral.KEYS.forEach { key -> blocked[key]?.let { body.put(key, it) } } }
        if (health > 0) {
            this["health"] = health
            this["req"] = Health.reqToJson(req)
            if (ans.isNotEmpty()) this["ans"] = FixAnswer.toJson(ans)
        }
    }

    companion object {
        private const val TAG = "DeskLink/Permissions"

        /** A body bigger than the whole vocabulary many times over is not one of ours. */
        const val MAX_ENTRIES = 64
        const val MAX_REV_LENGTH = SyncDigest.MAX_REV_LENGTH

        /** A report for [grants]/[blocked] with a rev that changes only when the content does (independent of insertion order). */
        fun of(
            grants: Map<String, Grant>,
            blocked: Map<String, String> = emptyMap(),
            legacy: Boolean = false,
            req: List<Health.Reported> = emptyList(),
            health: Int = 0,
            ans: List<FixAnswer> = emptyList(),
        ): PermissionReport {
            val g = Neutral.KEYS.filter { it in grants }.associateWith { grants.getValue(it) }
            val b = Neutral.KEYS.filter { it in blocked }.associateWith { blocked.getValue(it) }
            val r = req.take(Health.MAX_REQ)
            // An empty req/ans adds nothing, so a report without health keeps the rev it always had.
            val rev = SyncDigest.rev(
                g.map { "${it.key}=${it.value.wire}" } + b.map { "${it.key}!${it.value}" } +
                    r.map { "req:${it.feature ?: "*"}|${it.id}|${it.reason.wire}|${it.fix?.wire.orEmpty()}" } +
                    ans.map { "ans:${it.feature}|${it.id}|${it.answer.wire}|${it.nonce}" },
            )
            return PermissionReport(rev, g, b, legacy, r, health, ans)
        }

        /**
         * A peer's `desklink.permissions` body, or null (logged, never thrown) when it is not one: no `grants` object, too many
         * entries, an oversized rev. Unknown keys are ignored, an unknown state reads off (the entry is dropped), a blocked reason
         * outside the closed set reads as `not_supported`; a key in `blocked` always reads off.
         */
        fun parse(body: JSONObject?): PermissionReport? {
            val grantsJson = body?.optJSONObject("grants")
            if (grantsJson == null) {
                Log.w(TAG, "Ignored a permissions report without grants")
                return null
            }
            val blockedJson = body.optJSONObject("blocked")
            if (grantsJson.length() > MAX_ENTRIES || (blockedJson?.length() ?: 0) > MAX_ENTRIES) {
                Log.w(TAG, "Ignored an oversized permissions report")
                return null
            }
            val rev = body.opt("rev").let { if (it == null || it == JSONObject.NULL) "" else it as? String }
            if (rev == null || rev.length > MAX_REV_LENGTH) {
                Log.w(TAG, "Ignored a permissions report with a bad rev")
                return null
            }
            val grants = Neutral.KEYS.mapNotNull { key -> Grant.of(grantsJson.opt(key) as? String)?.let { key to it } }.toMap()
            val blocked = blockedJson?.let { json ->
                Neutral.KEYS.mapNotNull { key ->
                    val reason = json.opt(key) as? String ?: return@mapNotNull null
                    key to (reason.takeIf { it in Neutral.BLOCKED_REASONS } ?: Neutral.NOT_SUPPORTED)
                }.toMap()
            }.orEmpty()
            val health = (body.opt("health") as? Int ?: 0).coerceIn(0, 99)
            // `req` only means something from a peer that says it speaks it; a field that is not an array reads as no entries.
            val req = if (health >= 1) Health.parseReq(body.opt("req")) else emptyList()
            val ans = if (health >= 1) FixAnswer.parse(body.opt("ans")) else emptyList()
            return PermissionReport(rev.ifEmpty { of(grants, blocked, req = req, health = health, ans = ans).rev }, grants, blocked, false, req, health, ans)
        }

        fun parse(np: NetworkPacket): PermissionReport? = parse(
            JSONObject().put("rev", np.getStringOrNull("rev")).put("grants", np.getJSONObject("grants")).put("blocked", np.getJSONObject("blocked"))
                .put("health", np.getIntOrNull("health")).put("req", np.getJSONArray("req")).put("ans", np.getJSONArray("ans")),
        )
    }
}
