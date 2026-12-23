/*
 * SPDX-FileCopyrightText: 2026 DeskLink contributors
 *
 * SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only OR LicenseRef-KDE-Accepted-GPL
 */

package org.desklink.mobile.plugins.permissions

import org.json.JSONArray
import org.json.JSONObject

/**
 * Feature health (docs/HEALTH.md): why a feature cannot work and what fixes it. The pure model only, the twin of the desk's
 * `core/src/permissions/health.rs`, pinned by the shared fixture `health.json`. Everything on the wire is a name from a closed
 * table here: a peer's report selects a row, it never carries an action. No UI and no Intents live here.
 */
object Health {
    const val MAX_REQ = 32
    const val MAX_TOKEN = 48
    const val SCHEMA = 1

    /** Which device a blocker sits on, as the viewer sees it. */
    enum class Side(val wire: String) { HERE("here"), PEER("peer") }

    /** What kind of thing is unmet; the declaration order is the order [evaluate] reports them in. */
    enum class Kind(val wire: String) {
        LINK("link"), CAPABILITY("capability"), SWITCH("switch"), OS_PERMISSION("os_permission"), SERVICE("service"), POWER("power"),
        PORTAL("portal"), EXTENSION("extension"), PASSWORD("password"), LOCKED("locked"), UNSUPPORTED("unsupported"), UNKNOWN("unknown"),
    }

    /** Why a requirement is unmet. A word this build does not know reads [OTHER]. */
    enum class Reason(val wire: String) {
        ACCESSIBILITY_OFF("accessibility_off"), OS_PERMISSION_MISSING("os_permission_missing"), LOCKED("locked"), NOT_SUPPORTED("not_supported"),
        NEEDS_USER_PRESENT("needs_user_present"), BATTERY_OPTIMISED("battery_optimised"), AUTOSTART_OFF("autostart_off"),
        NOTIFICATIONS_OFF("notifications_off"), SERVICE_OFF("service_off"), PORTAL_DENIED("portal_denied"), PORTAL_MISSING("portal_missing"),
        EXTENSION_OFF("extension_off"), PASSWORD_NEEDED("password_needed"), CONSENT_PENDING("consent_pending"),
        TERMINAL_ACCESS_OFF("terminal_access_off"), SWITCH_OFF("switch_off"), LINK_DOWN("link_down"), CONNECTING("connecting"),
        CANT_TELL("cant_tell"), OTHER("other");

        /** The line for a tooltip. [name]: this device's noun for [Side.HERE], the peer's name for [Side.PEER]; the peer's for link words. */
        fun words(name: String): String = when (this) {
            ACCESSIBILITY_OFF -> "$name has accessibility off"
            OS_PERMISSION_MISSING -> "$name hasn't given DeskLink the permission this needs"
            LOCKED -> "$name is locked"
            NOT_SUPPORTED -> "DeskLink on $name can't do this yet"
            NEEDS_USER_PRESENT -> "Someone needs to be at $name to allow this"
            BATTERY_OPTIMISED -> "Battery saving is limiting DeskLink on $name"
            AUTOSTART_OFF -> "DeskLink isn't allowed to run in the background on $name"
            NOTIFICATIONS_OFF -> "Notifications are off for DeskLink on $name"
            SERVICE_OFF -> "A DeskLink service is off on $name"
            PORTAL_DENIED -> "$name hasn't allowed DeskLink to share its screen or input"
            PORTAL_MISSING -> "$name is missing a component DeskLink needs for this"
            EXTENSION_OFF -> "The DeskLink top bar extension is off on $name"
            PASSWORD_NEEDED -> "$name needs a session password for this"
            CONSENT_PENDING -> "$name asks for permission each time"
            TERMINAL_ACCESS_OFF -> "Terminal access is off on $name"
            SWITCH_OFF -> "$name has this turned off"
            LINK_DOWN -> "Can't reach $name"
            CONNECTING -> "Connecting to $name…"
            CANT_TELL -> "Can't tell yet what $name needs"
            OTHER -> "$name needs attention"
        }.replaceFirstChar { it.uppercase() }

        /** The kind of requirement a bare reason (an older `blocked` entry, or an unknown id) stands for. */
        internal fun kind(): Kind = when (this) {
            ACCESSIBILITY_OFF, SERVICE_OFF -> Kind.SERVICE
            OS_PERMISSION_MISSING, NOTIFICATIONS_OFF, CONSENT_PENDING -> Kind.OS_PERMISSION
            LOCKED, NEEDS_USER_PRESENT -> Kind.LOCKED
            BATTERY_OPTIMISED, AUTOSTART_OFF -> Kind.POWER
            PORTAL_DENIED, PORTAL_MISSING -> Kind.PORTAL
            EXTENSION_OFF -> Kind.EXTENSION
            PASSWORD_NEEDED -> Kind.PASSWORD
            SWITCH_OFF, TERMINAL_ACCESS_OFF -> Kind.SWITCH
            LINK_DOWN, CONNECTING -> Kind.LINK
            NOT_SUPPORTED -> Kind.UNSUPPORTED
            CANT_TELL, OTHER -> Kind.UNKNOWN
        }

        companion object {
            fun of(wire: String?): Reason = entries.firstOrNull { it.wire == wire } ?: OTHER
        }
    }

    /** A fix, by name: the closed list a report's `fix` and a `fix.request` draw from. Never an intent, command, URL or component name. */
    enum class Fix(val wire: String, val words: String, val opensOs: Boolean = false, val sensitive: Boolean = false) {
        OPEN_ACCESSIBILITY("open:accessibility", "turn on the DeskLink accessibility service", opensOs = true),
        OPEN_LISTENER("open:listener", "allow notification access", opensOs = true),
        OPEN_NOTIFICATIONS("open:notifications", "allow notifications", opensOs = true),
        OPEN_BATTERY("open:battery", "let DeskLink run without battery limits", opensOs = true),
        OPEN_AUTOSTART("open:autostart", "let DeskLink start in the background", opensOs = true),
        OPEN_DND("open:dnd", "allow Do Not Disturb access", opensOs = true),
        OPEN_PRIVACY("open:privacy", "open the privacy settings", opensOs = true),
        GRANT_CONTACTS("grant:contacts", "allow access to contacts", opensOs = true),
        GRANT_CALLS("grant:calls", "allow phone calls", opensOs = true),
        GRANT_CAMERA("grant:camera", "allow the camera", opensOs = true),
        GRANT_AUDIO("grant:audio", "allow the microphone", opensOs = true),
        GRANT_MEDIA("grant:media", "allow access to photos and media", opensOs = true),
        CONSENT_SCREEN("consent:screen", "allow screen sharing", opensOs = true),
        PORTAL_RESTART("portal:restart", "allow screen and input access again"),
        EXTENSION_ENABLE("extension:enable", "turn on the DeskLink top bar extension"),
        PASSWORD_SET("password:set", "set a session password", sensitive = true),
        TERMINAL_ACCESS("terminal:access", "allow terminal access", sensitive = true),
        INSTALL_GSTREAMER("install:gstreamer", "install the missing media component"),
        INSTALL_SOUND("install:sound", "install the missing sound component"),
        INSTALL_PORTAL("install:portal", "install the missing screen sharing component"),
        SWITCH_SCREEN("switch:screen", "share its screen"),
        SWITCH_CONTROL("switch:control", "be controlled", sensitive = true),
        SWITCH_NOTIFICATIONS("switch:notifications", "show its notifications"),
        SWITCH_CLIPBOARD("switch:clipboard", "share the clipboard"),
        SWITCH_FILES("switch:files", "receive files"),
        SWITCH_TERMINALS("switch:terminals", "open terminals", sensitive = true),
        SWITCH_GLIDE("switch:glide", "use Glide"),
        SWITCH_UNLOCK("switch:unlock", "unlock the computer", sensitive = true),
        SWITCH_PHOTOS("switch:photos", "send new photos and screenshots"),
        SWITCH_CONTACTS("switch:contacts", "show its contacts"),
        SWITCH_CALLS("switch:calls", "show and answer its calls"),
        SWITCH_MEDIA("switch:media", "show and control its music"),
        SWITCH_DND("switch:dnd", "share Do Not Disturb"),
        SWITCH_KEEP_AWAKE("switch:keepAwake", "keep the computer awake");

        companion object {
            /** The fix named [wire]; null for a name outside the closed list. */
            fun of(wire: String?): Fix? = entries.firstOrNull { it.wire == wire }
        }
    }

    /** What the viewer's button does. */
    enum class Action(val wire: String) {
        /** A button here that changes this device after a tap. */ LOCAL("local"),
        /** A button here that opens the OS page or prompt on this device. */ OPEN("open"),
        /** "Ask <device>": only the peer's person can do it. */ ASK("ask"),
        /** Words only (wait, update, unknown, locked). */ NONE("none"),
    }

    /** One row of the closed requirement table. */
    data class Requirement(val id: String, val kind: Kind, val reason: Reason, val fix: Fix?)

    private fun sw(key: String) = Requirement("switch.$key", Kind.SWITCH, Reason.SWITCH_OFF, Fix.of("switch:$key"))
    private fun os(id: String, fix: Fix) = Requirement(id, Kind.OS_PERMISSION, Reason.OS_PERMISSION_MISSING, fix)
    private fun part(id: String, reason: Reason, fix: Fix) = Requirement(id, Kind.PORTAL, reason, fix)

    /** The closed requirement ids. The older `blocked` map's entries read as `blocked.<reason>` (not listed). */
    val REQUIREMENTS: List<Requirement> = listOf(
        Requirement("link.connecting", Kind.LINK, Reason.CONNECTING, null),
        Requirement("link.reach", Kind.LINK, Reason.LINK_DOWN, null),
        Requirement("cap.negotiated", Kind.CAPABILITY, Reason.NOT_SUPPORTED, null),
        Requirement("cap.matrix", Kind.CAPABILITY, Reason.NOT_SUPPORTED, null),
    ) + Neutral.KEYS.map(::sw) + listOf(
        Requirement("terminal.access", Kind.SWITCH, Reason.TERMINAL_ACCESS_OFF, Fix.TERMINAL_ACCESS),
        os("os.contacts", Fix.GRANT_CONTACTS),
        os("os.calls", Fix.GRANT_CALLS),
        os("os.camera", Fix.GRANT_CAMERA),
        os("os.audio", Fix.GRANT_AUDIO),
        os("os.media", Fix.GRANT_MEDIA),
        os("os.dnd", Fix.OPEN_DND),
        Requirement("os.notifications", Kind.OS_PERMISSION, Reason.NOTIFICATIONS_OFF, Fix.OPEN_NOTIFICATIONS),
        Requirement("consent.screen", Kind.OS_PERMISSION, Reason.CONSENT_PENDING, Fix.CONSENT_SCREEN),
        Requirement("os.listener", Kind.SERVICE, Reason.SERVICE_OFF, Fix.OPEN_LISTENER),
        Requirement("service.accessibility", Kind.SERVICE, Reason.ACCESSIBILITY_OFF, Fix.OPEN_ACCESSIBILITY),
        Requirement("power.battery", Kind.POWER, Reason.BATTERY_OPTIMISED, Fix.OPEN_BATTERY),
        Requirement("power.autostart", Kind.POWER, Reason.AUTOSTART_OFF, Fix.OPEN_AUTOSTART),
        part("portal.input_capture", Reason.PORTAL_DENIED, Fix.PORTAL_RESTART),
        part("portal.screencast", Reason.PORTAL_DENIED, Fix.PORTAL_RESTART),
        part("portal.missing", Reason.PORTAL_MISSING, Fix.INSTALL_PORTAL),
        part("media.gstreamer", Reason.PORTAL_MISSING, Fix.INSTALL_GSTREAMER),
        part("sound.capture", Reason.PORTAL_MISSING, Fix.INSTALL_SOUND),
        Requirement("extension.top_bar", Kind.EXTENSION, Reason.EXTENSION_OFF, Fix.EXTENSION_ENABLE),
        Requirement("password.session", Kind.PASSWORD, Reason.PASSWORD_NEEDED, Fix.PASSWORD_SET),
        Requirement("locked.device", Kind.LOCKED, Reason.LOCKED, null),
        Requirement("present.user", Kind.LOCKED, Reason.NEEDS_USER_PRESENT, null),
        Requirement("unknown.peer", Kind.UNKNOWN, Reason.CANT_TELL, null),
        Requirement("privacy.settings", Kind.SWITCH, Reason.SWITCH_OFF, Fix.OPEN_PRIVACY),
    )

    fun requirement(id: String): Requirement? = REQUIREMENTS.firstOrNull { it.id == id }

    /** One unmet requirement a device reports about itself (a `req` entry). [feature] null is the whole device (`"*"`). */
    data class Reported(val feature: String?, val id: String, val reason: Reason, val fix: Fix?) {
        fun toJson(): JSONObject = JSONObject().put("f", feature ?: "*").put("id", id).put("r", reason.wire).apply { fix?.let { put("fix", it.wire) } }

        companion object {
            fun of(req: Requirement, feature: String?) = Reported(feature, req.id, req.reason, req.fix)
        }
    }

    internal fun token(value: Any?): String? = (value as? String)?.takeIf { s ->
        s.isNotEmpty() && s.codePointCount(0, s.length) <= MAX_TOKEN && s.all { it in 'a'..'z' || it in 'A'..'Z' || it in '0'..'9' || it in "._:-" }
    }

    /**
     * Reads a peer's `req` array: at most [MAX_REQ] entries; an entry that is malformed (not an object, `f` not a key or `*`, `id`
     * missing or not a short token) is dropped; an unknown `r` reads `other`, an unknown or missing `fix` reads no fix. Anything but
     * an array reads as no entries.
     */
    fun parseReq(value: Any?): List<Reported> {
        val items = value as? JSONArray ?: return emptyList()
        val out = ArrayList<Reported>()
        for (i in 0 until minOf(items.length(), MAX_REQ)) {
            val entry = items.optJSONObject(i) ?: continue
            val f = entry.opt("f") as? String ?: continue
            val feature = if (f == "*") null else Neutral.KEYS.firstOrNull { it == f } ?: continue
            val id = token(entry.opt("id")) ?: continue
            out += Reported(feature, id, Reason.of(token(entry.opt("r"))), Fix.of(token(entry.opt("fix"))))
        }
        return out
    }

    fun reqToJson(reports: List<Reported>): JSONArray = JSONArray().also { a -> reports.take(MAX_REQ).forEach { a.put(it.toJson()) } }

    /** The handover state of step 1 (the desk's `Negotiated`). */
    enum class Negotiated { NO_HANDOVER, MISSING, NOT_ON_PEER, YES }

    /** What the receiver holds of a peer. [blocked] is the older `blocked` entry's reason word for the feature. */
    data class PeerState(val grant: Grant? = null, val blocked: String? = null, val req: List<Reported> = emptyList())

    /** The first unmet requirement of one feature. [action] is what the viewer's button does. */
    data class Blocker(val id: String, val side: Side, val kind: Kind, val reason: Reason, val fix: Fix?, val action: Action) {
        fun toJson(): JSONObject = JSONObject().put("id", id).put("side", side.wire).put("kind", kind.wire).put("reason", reason.wire)
            .put("fix", fix?.wire ?: JSONObject.NULL).put("action", action.wire)
    }

    private fun blocker(id: String, side: Side, kind: Kind, reason: Reason, fix: Fix?): Blocker {
        val action = when {
            fix == null -> Action.NONE
            side == Side.HERE -> if (fix.opensOs) Action.OPEN else Action.LOCAL
            // Asking a locked device cannot succeed: say so, no button.
            kind == Kind.LOCKED -> Action.NONE
            else -> Action.ASK
        }
        return Blocker(id, side, kind, reason, fix, action)
    }

    /**
     * The first unmet requirement for [key] (a neutral key), or null when it can work. Order, first unmet wins: a link requirement in
     * [here]; the handover ([negotiated]); the rest of [here] by [Kind] order; the peer's older `blocked` entry; the peer's reported
     * `req` (this feature's and device-wide) by kind order; the peer's grant (`off` is its switch, never reported is `unknown.peer`).
     * [here] is what is unmet on this device for the feature, built from its OS facts with [requirement]. A peer's report is never an
     * instruction: it only picks rows to show.
     */
    fun evaluate(key: String, negotiated: Negotiated, here: List<Requirement>, peer: PeerState): Blocker? {
        val own = here.sortedBy { it.kind }
        fun own(r: Requirement) = blocker(r.id, Side.HERE, r.kind, r.reason, r.fix)
        fun theirs(id: String) = requirement(id)?.let { blocker(id, Side.PEER, it.kind, it.reason, it.fix) }
        own.firstOrNull()?.takeIf { it.kind == Kind.LINK }?.let { return own(it) }
        when (negotiated) {
            Negotiated.NO_HANDOVER -> return theirs("link.connecting")
            Negotiated.MISSING -> return theirs("cap.negotiated")
            Negotiated.NOT_ON_PEER -> return theirs("cap.matrix")
            Negotiated.YES -> {}
        }
        own.firstOrNull()?.let { return own(it) }
        peer.blocked?.takeIf { it in Neutral.BLOCKED_REASONS }?.let { word ->
            val reason = Reason.of(word)
            val fix = if (reason == Reason.ACCESSIBILITY_OFF) Fix.OPEN_ACCESSIBILITY else null
            return blocker("blocked.${reason.wire}", Side.PEER, reason.kind(), reason, fix)
        }
        // A device-wide one (battery limits, the top bar) stops no feature: it is a step in the setup list, never a refusal.
        peer.req.filter { it.feature == key }
            .minByOrNull { r -> requirement(r.id)?.kind ?: r.reason.kind() }
            ?.let { r -> return blocker(r.id, Side.PEER, requirement(r.id)?.kind ?: r.reason.kind(), r.reason, r.fix) }
        return when (peer.grant) {
            Grant.ON, Grant.ASK -> null
            Grant.OFF -> theirs("switch.$key")
            null -> theirs("unknown.peer")
        }
    }
}
