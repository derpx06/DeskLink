/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.ui.compose.screen.home

import org.desklink.mobile.plugins.permissions.Health
import org.desklink.mobile.plugins.share.TransferRecord
import org.desklink.mobile.ui.compose.model.device.DeviceConnection

/** Why the computer's actions cannot be used right now; null from [HomeDerive.whyNot] when they can. */
enum class NotReady { UPDATE, CONNECTING, CANT_REACH, OFFLINE }

/**
 * Why one action cannot be used, checked in this order: the link ([NotReady]), then the action itself. An action is never hidden for
 * it: it shows dimmed, says this in one line, and offers the [Fix].
 */
enum class Blocker {
    UPDATE, CONNECTING, CANT_REACH, OFFLINE, PHONE_OFF, PERMISSION, DESK_OFF, NOT_SAME_WIFI, UNLOCK_OFF,

    /** The other device's person has it off: "Ask <name> to allow" (any-to-any effective view). */
    ASK_PEER,

    /** The other device's own system blocks it now (accessibility off, locked, a missing permission). */
    PEER_BLOCKED,

    /** The other device reports a requirement only its person can fix (an OS page, a service): "Ask <name>" sends `desklink.fix.request`. */
    ASK_FIX,

    /** An older peer, or one that has not reported: what it needs cannot be seen yet. */
    CANT_TELL,

    /** The computer says it can never do this ([org.desklink.mobile.protocol.desklinkv9.Caps.lacks]): there is nothing to ask or turn on. */
    CANT_EXTEND, CANT_UNLOCK,
}

/** What a tap on a blocked action does besides saying why: nothing from it ever reaches the computer. */
enum class Fix {
    /** Look for the computer again. */
    RETRY,
    /** Off at the other device by a requirement only its person can fix: "Ask <name>" (a fix request). */
    ASK_FIX,
    /** The feature is off on this phone: a button turns it on. */
    TURN_ON_HERE,
    /** Android has not granted it: the request (or the system page) opens at once. */
    ALLOW,
    /** Off at the computer: "Ask on computer" sends it a request its person answers there (asks.json). */
    ASK_COMPUTER,
    /** Off at the other device, which can be asked for it: "Ask <name> to allow" (the peer's person answers there). */
    ASK_PEER,
    /** Only the computer (or an update) can change it: the line says where. */
    NONE,
}

/** What Home shows for a given state: pure, so a test can say what appears without drawing anything. */
object HomeDerive {
    const val RECENT_FILES = 3
    const val RECENT_NOTES = 2
    const val PREVIEW_CHARS = 48

    /**
     * The newest [RECENT_FILES] files sent or received, newest first (the store already lists them that way). The same file
     * sent or received again (same name, size and direction) is one card here; the Files tab still lists every transfer.
     */
    fun recentFiles(history: List<TransferRecord>): List<TransferRecord> =
        history.distinctBy { Triple(it.name, it.size, it.sent) }.take(RECENT_FILES)

    /** One line of the copied text, or null when there is nothing worth showing. */
    fun clipboardPreview(raw: String?, max: Int = PREVIEW_CHARS): String? {
        val line = raw?.let { Regex("\\s+").replace(it, " ").trim() }?.takeIf { it.isNotEmpty() } ?: return null
        return if (line.length <= max) line else line.take(max - 1).trimEnd() + "…"
    }

    /** The computer's actions can be used: connected and not waiting for an update. Everything that sends something asks this, never `ready`. */
    fun usable(s: HomeState): Boolean = whyNot(s) == null

    fun whyNot(s: HomeState): NotReady? = whyNot(s.updateNeeded, s.ready, s.connection)

    /** The same rule from its three inputs, for the widgets and tiles that have no [HomeState]. */
    fun whyNot(updateNeeded: Boolean, ready: Boolean, connection: DeviceConnection): NotReady? = when {
        updateNeeded -> NotReady.UPDATE
        ready -> null
        connection == DeviceConnection.CONNECTING -> NotReady.CONNECTING
        connection == DeviceConnection.UNAVAILABLE -> NotReady.CANT_REACH
        else -> NotReady.OFFLINE
    }

    fun blocker(n: NotReady): Blocker = when (n) {
        NotReady.UPDATE -> Blocker.UPDATE
        NotReady.CONNECTING -> Blocker.CONNECTING
        NotReady.CANT_REACH -> Blocker.CANT_REACH
        NotReady.OFFLINE -> Blocker.OFFLINE
    }

    /** Why [action] (a [PaletteModel.Action] id) cannot be used now; null when it can. Actions that do not need the computer never are. */
    fun blocker(s: HomeState, action: String): Blocker? {
        val o = s.offers
        // A kind that cannot host terminals: greyed whatever the link says (never enabled then refused).
        if (!o.terminals && (action == PaletteModel.Action.OPEN_TERMINALS || action == PaletteModel.Action.NEW_TERMINAL)) return Blocker.DESK_OFF
        val offered = when (action) {
            PaletteModel.Action.SEND_FILES -> o.files
            PaletteModel.Action.SEND_CLIPBOARD -> o.clipboard
            PaletteModel.Action.SEND_LINK -> o.link
            PaletteModel.Action.DESK_SCREEN, PaletteModel.Action.SHARE_SCREEN -> o.screen
            PaletteModel.Action.RING -> o.ring
            PaletteModel.Action.PING -> o.ping
            PaletteModel.Action.LOCK -> o.lock
            PaletteModel.Action.UNLOCK -> s.canUnlock
            PaletteModel.Action.NEW_TERMINAL -> true
            else -> return null
        }
        // Stopping this phone's own screen share is local (it ends the capture here): it works with the link down too.
        if (action == PaletteModel.Action.SHARE_SCREEN && s.live.phoneScreen) return null
        whyNot(s)?.let { return blocker(it) }
        if (offered) return o.peer[action]
        return if (action == PaletteModel.Action.UNLOCK) s.unlockBlocker else o.why[action] ?: Blocker.DESK_OFF
    }

    /** Home's reason for a requirement of the health model ([Health.Blocker]) that sits on the other device. */
    fun fromHealth(b: org.desklink.mobile.plugins.permissions.Health.Blocker): Blocker {
        return when {
            b.id == "link.connecting" -> Blocker.CONNECTING
            b.kind == Health.Kind.CAPABILITY || b.reason == Health.Reason.NOT_SUPPORTED -> Blocker.DESK_OFF
            b.id == "unknown.peer" -> Blocker.CANT_TELL
            b.action == Health.Action.ASK && b.id.startsWith("switch.") -> Blocker.ASK_PEER
            b.action == Health.Action.ASK -> Blocker.ASK_FIX
            else -> Blocker.PEER_BLOCKED
        }
    }

    fun fix(b: Blocker): Fix = when (b) {
        Blocker.ASK_FIX -> Fix.ASK_FIX
        Blocker.CONNECTING, Blocker.CANT_REACH, Blocker.OFFLINE -> Fix.RETRY
        Blocker.PHONE_OFF -> Fix.TURN_ON_HERE
        Blocker.PERMISSION -> Fix.ALLOW
        Blocker.UNLOCK_OFF -> Fix.ASK_COMPUTER
        Blocker.ASK_PEER -> Fix.ASK_PEER
        Blocker.UPDATE, Blocker.DESK_OFF, Blocker.NOT_SAME_WIFI, Blocker.PEER_BLOCKED, Blocker.CANT_TELL, Blocker.CANT_EXTEND, Blocker.CANT_UNLOCK -> Fix.NONE
    }

    /** The one line a tap says, formatted with the action's name and then the computer's. */
    @androidx.annotation.StringRes
    fun message(b: Blocker): Int = when (b) {
        Blocker.UPDATE -> org.desklink.mobile.R.string.home_blocked_update
        Blocker.CONNECTING -> org.desklink.mobile.R.string.home_blocked_connecting
        Blocker.CANT_REACH -> org.desklink.mobile.R.string.home_blocked_unreachable
        Blocker.OFFLINE -> org.desklink.mobile.R.string.home_blocked_offline
        Blocker.PHONE_OFF -> org.desklink.mobile.R.string.home_blocked_phone_off
        Blocker.PERMISSION -> org.desklink.mobile.R.string.home_blocked_permission
        Blocker.DESK_OFF -> org.desklink.mobile.R.string.home_blocked_desk_off
        Blocker.NOT_SAME_WIFI -> org.desklink.mobile.R.string.home_blocked_same_wifi
        Blocker.UNLOCK_OFF -> org.desklink.mobile.R.string.home_blocked_unlock_off
        Blocker.ASK_PEER -> org.desklink.mobile.R.string.home_blocked_ask_peer
        Blocker.PEER_BLOCKED -> org.desklink.mobile.R.string.home_blocked_peer
        Blocker.ASK_FIX -> org.desklink.mobile.R.string.home_blocked_ask_fix
        Blocker.CANT_TELL -> org.desklink.mobile.R.string.health_blocked_cant_tell
        Blocker.CANT_EXTEND -> org.desklink.mobile.R.string.cant_extend
        Blocker.CANT_UNLOCK -> org.desklink.mobile.R.string.cant_unlock
    }

    /** The word for a device's kind: for names and icons only, never behaviour. */
    @androidx.annotation.StringRes
    fun kindWord(kind: org.desklink.mobile.DeviceType): Int = when (kind) {
        org.desklink.mobile.DeviceType.PHONE -> org.desklink.mobile.R.string.device_kind_phone
        org.desklink.mobile.DeviceType.TABLET -> org.desklink.mobile.R.string.device_kind_tablet
        org.desklink.mobile.DeviceType.LAPTOP -> org.desklink.mobile.R.string.device_kind_laptop
        org.desklink.mobile.DeviceType.TV -> org.desklink.mobile.R.string.device_kind_tv
        org.desklink.mobile.DeviceType.DESKTOP -> org.desklink.mobile.R.string.device_kind_desktop
    }

    /** The word the actions use for the peer: "Phone", "Tablet", else "Computer" (also the fallback). */
    @androidx.annotation.StringRes
    fun peerWord(kind: org.desklink.mobile.DeviceType?): Int = when (kind) {
        org.desklink.mobile.DeviceType.PHONE -> org.desklink.mobile.R.string.peer_word_phone
        org.desklink.mobile.DeviceType.TABLET -> org.desklink.mobile.R.string.peer_word_tablet
        else -> org.desklink.mobile.R.string.peer_word_computer
    }

    /** What a list of paired devices is called: "Computers" only when every one is a computer, "Phones"/"Tablets" likewise, else "Devices". */
    enum class DeviceGroup(@androidx.annotation.StringRes val chip: Int, @androidx.annotation.StringRes val title: Int) {
        COMPUTERS(org.desklink.mobile.R.string.home_computers_chip, org.desklink.mobile.R.string.home_your_computers),
        PHONES(org.desklink.mobile.R.string.home_phones_chip, org.desklink.mobile.R.string.home_your_phones),
        TABLETS(org.desklink.mobile.R.string.home_tablets_chip, org.desklink.mobile.R.string.home_your_tablets),
        DEVICES(org.desklink.mobile.R.string.home_devices_chip, org.desklink.mobile.R.string.home_your_devices_title),
    }

    fun deviceGroup(kinds: List<org.desklink.mobile.DeviceType>): DeviceGroup = when {
        kinds.isEmpty() -> DeviceGroup.DEVICES
        kinds.all { it == org.desklink.mobile.DeviceType.DESKTOP || it == org.desklink.mobile.DeviceType.LAPTOP } -> DeviceGroup.COMPUTERS
        kinds.all { it == org.desklink.mobile.DeviceType.PHONE } -> DeviceGroup.PHONES
        kinds.all { it == org.desklink.mobile.DeviceType.TABLET } -> DeviceGroup.TABLETS
        else -> DeviceGroup.DEVICES
    }

    fun deviceGroup(state: HomeState): DeviceGroup = deviceGroup(state.computers.map { it.kind })

    /** The connected device's kind (the switcher row it comes from); a computer until known. */
    fun kindOf(state: HomeState): org.desklink.mobile.DeviceType =
        state.computers.firstOrNull { it.id == state.deviceId }?.kind ?: org.desklink.mobile.DeviceType.DESKTOP

    /** Format args for a string about the peer: its name (%1$s), the lower-case kind word (%2$s) and the capitalised one (%3$s). */
    fun peerArgs(res: android.content.res.Resources, kind: org.desklink.mobile.DeviceType?, name: String): Array<Any> {
        val cap = res.getString(peerWord(kind))
        return arrayOf(name, cap.lowercase(), cap)
    }

    fun peerArgs(res: android.content.res.Resources, state: HomeState): Array<Any> = peerArgs(res, kindOf(state), state.name)

    /** Why the other device's own system blocks something ([Blocker.PEER_BLOCKED]): a line for each reason of the closed set. */
    @androidx.annotation.StringRes
    fun peerReason(reason: String?): Int = when (reason) {
        org.desklink.mobile.plugins.permissions.Neutral.ACCESSIBILITY_OFF -> org.desklink.mobile.R.string.peer_blocked_accessibility_off
        org.desklink.mobile.plugins.permissions.Neutral.OS_PERMISSION_MISSING -> org.desklink.mobile.R.string.peer_blocked_os_permission_missing
        org.desklink.mobile.plugins.permissions.Neutral.LOCKED -> org.desklink.mobile.R.string.peer_blocked_locked
        org.desklink.mobile.plugins.permissions.Neutral.NEEDS_USER_PRESENT -> org.desklink.mobile.R.string.peer_blocked_needs_user_present
        else -> org.desklink.mobile.R.string.peer_blocked_not_supported
    }

    /** The short "Needs …" under a dimmed action (the palette, a tile), formatted with the computer's name. */
    @androidx.annotation.StringRes
    fun needs(b: Blocker): Int = when (b) {
        Blocker.UPDATE -> org.desklink.mobile.R.string.home_needs_update
        Blocker.CONNECTING, Blocker.CANT_REACH, Blocker.OFFLINE -> org.desklink.mobile.R.string.home_needs_link
        Blocker.PHONE_OFF -> org.desklink.mobile.R.string.home_needs_turning_on
        Blocker.PERMISSION -> org.desklink.mobile.R.string.home_needs_permission
        Blocker.DESK_OFF, Blocker.UNLOCK_OFF -> org.desklink.mobile.R.string.home_needs_desk
        Blocker.ASK_PEER -> org.desklink.mobile.R.string.home_needs_ask_peer
        Blocker.PEER_BLOCKED -> org.desklink.mobile.R.string.home_needs_peer_fix
        Blocker.ASK_FIX -> org.desklink.mobile.R.string.home_needs_ask_fix
        Blocker.CANT_TELL -> org.desklink.mobile.R.string.health_needs_cant_tell
        Blocker.CANT_EXTEND -> org.desklink.mobile.R.string.cant_extend
        Blocker.CANT_UNLOCK -> org.desklink.mobile.R.string.cant_unlock
        Blocker.NOT_SAME_WIFI -> org.desklink.mobile.R.string.home_needs_same_wifi
    }

    /** The fix button's words, or null when the line alone says what to do ([Fix.ALLOW] acts at once). */
    @androidx.annotation.StringRes
    fun fixLabel(f: Fix): Int? = when (f) {
        Fix.RETRY -> org.desklink.mobile.R.string.terminal_retry
        Fix.TURN_ON_HERE -> org.desklink.mobile.R.string.home_turn_on
        Fix.ASK_COMPUTER -> org.desklink.mobile.R.string.ask_on_computer
        // The button names the device ("Ask <name> to allow"): the caller formats it.
        Fix.ALLOW, Fix.NONE, Fix.ASK_PEER, Fix.ASK_FIX -> null
    }

    /** The "Happening now" area exists only while something is happening. */
    fun happeningNow(s: HomeState): Boolean = s.live.any || s.transfer != null || s.media != null

    /** Cancel is offered only for a transfer that is still going. */
    fun canCancel(t: HomeTransfer?): Boolean = t != null && t.active

    /** Android 13+ asks for notifications; until it is granted Home says so, once, with a button (never an automatic prompt). */
    fun notificationsOff(sdk: Int, granted: Boolean): Boolean = sdk >= 33 && !granted

    /** The Recent area: files, then notes (always, they are local), then the mirrored-notifications line. */
    fun showRecentFiles(s: HomeState): Boolean = s.recent.isNotEmpty()

    fun showMirrored(s: HomeState): Boolean = s.deskNotifications > 0

    /** Whether the "Show all" link to the Files tab is worth showing: there is more than the rows shown. */
    fun moreFiles(s: HomeState): Boolean = s.historyCount > s.recent.size
}
