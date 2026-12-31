package org.desklink.mobile.protocol.desklinkv9

/**
 * Active DeskLink Protocol v9 identifiers.
 *
 * The legacy KDE Connect-compatible values remain isolated in
 * legacykdeconnectv8 for historical fixtures only. They are not sent by the
 * active DeskLink application.
 */
object DeskLinkProtocol {
    const val PROTOCOL_VERSION = 9
    const val MDNS_SERVICE_TYPE = "_desklink._udp"

    const val PACKET_TYPE_IDENTITY = "desklink.identity"
    const val PACKET_TYPE_PAIR = "desklink.pair"
    /** QR pairing proof (phone → desktop), LAN bootstrap only. Must match `packet.rs`. */
    const val PACKET_TYPE_PAIR_QR = "desklink.pair.qr"

    /**
     * Liveness probe for the pinned-TLS bootstrap link.
     *
     * **The desktop initiates; this device answers.** Deliberately asymmetric.
     * If both ends probed only when their *inbound* side went quiet they would
     * deadlock into silence: each other's probe would refresh the listener, so
     * neither would ever send, and each would then declare the other dead.
     * One initiator and one responder removes that entirely, and the mains-
     * powered side is the right one to carry the timer.
     *
     * Answering also keeps `LanLink`'s 120s idle reaper from tearing down a
     * link the desktop still believes in — which is one half of the livelock
     * this exists to end.
     */
    const val PACKET_TYPE_HEARTBEAT = "desklink.heartbeat"
    const val PACKET_TYPE_PING = "desklink.ping"
    const val PACKET_TYPE_MOUSEPAD_REQUEST = "desklink.mousepad.request"
    const val PACKET_TYPE_SHARE_REQUEST = "desklink.share.request"
    const val PACKET_TYPE_CLIPBOARD = "desklink.clipboard"
    const val PACKET_TYPE_CLIPBOARD_CONNECT = "desklink.clipboard.connect"
    const val PACKET_TYPE_LOCK = "desklink.lock"
    const val PACKET_TYPE_LOCK_REQUEST = "desklink.lock.request"
    const val PACKET_TYPE_FINDMYPHONE_REQUEST = "desklink.findmyphone.request"
    const val PACKET_TYPE_MPRIS = "desklink.mpris"
    const val PACKET_TYPE_MPRIS_REQUEST = "desklink.mpris.request"
    const val PACKET_TYPE_BATTERY = "desklink.battery"
    const val PACKET_TYPE_NOTIFICATION = "desklink.notification"
    const val PACKET_TYPE_NOTIFICATION_REQUEST = "desklink.notification.request"
    const val PACKET_TYPE_NOTIFICATION_REPLY = "desklink.notification.reply"
    const val PACKET_TYPE_NOTIFICATION_ACTION = "desklink.notification.action"
    const val PACKET_TYPE_SCREEN_REQUEST = "desklink.screen.request"
    const val PACKET_TYPE_SCREEN_READY = "desklink.screen.ready"
    const val PACKET_TYPE_SCREEN_STOP = "desklink.screen.stop"
    const val PACKET_TYPE_SCREEN_ERROR = "desklink.screen.error"
    const val PACKET_TYPE_TELEPHONY_REQUEST = "desklink.telephony.request"
    /** Any-to-any: what a device allows this peer to do to it (grants, blocked reasons, a rev); a report, never a command. */
    const val PACKET_TYPE_PERMISSIONS = "desklink.permissions"
    /** Any-to-any: B offers A and C to each other (signed by B, forwarded copies are refused); a report that grants nothing. */
    const val PACKET_TYPE_INTRODUCE = "desklink.introduce"
    /** W2: what this side already holds of the peer's snapshots (revs), sent first on every feature-ready. */
    const val PACKET_TYPE_SYNC_HAVE = "desklink.sync.have"

    /** W18: a marker in the profile, never a packet: this build can carry a file over the pinned LAN fast lane. */
    const val PACKET_TYPE_FILELANE_V1 = "desklink.filelane.v1"

    /** notes-meta-v1: a marker, never a packet: notes carry `meta`/`mh` toward a peer that lists it both ways. */
    const val PACKET_TYPE_NOTES_META_V1 = "desklink.notes.meta.v1"

    /** notes-att-v1: a marker, never a packet: attachments are exchanged only with a peer that lists it both ways (phone: advertised since Phase 3). */
    const val PACKET_TYPE_NOTES_ATT_V1 = "desklink.notes.att.v1"
    const val PACKET_TYPE_WEBRTC_SIGNAL_V1 = "desklink.webrtc.signal.v1"
    const val PACKET_TYPE_SHARE_INPUT_DEVICES = "desklink.shareinputdevices"
    const val PACKET_TYPE_SHARE_INPUT_DEVICES_REQUEST = "desklink.shareinputdevices.request"

    /** Phone → desk (W13): a snapshot of up to 5 ongoing items (timers, progress, navigation, calls), `{rev, at, items}`. */
    const val PACKET_TYPE_ACTIVITY = "desklink.activity"

    /** Desk → phone: the desk's own settings, on feature-ready and on every change. */
    const val PACKET_TYPE_SETTINGS = "desklink.settings"

    /** Phone → desk: `{set: {key: bool}}` for the allow-listed desk settings. */
    const val PACKET_TYPE_SETTINGS_REQUEST = "desklink.settings.request"

    /** Both ways: ask the peer's person to fix one named requirement, `{f, id, fix, n}` (docs/HEALTH.md); a request, never an action. */
    const val PACKET_TYPE_FIX_REQUEST = "desklink.fix.request"

    /** Both ways: the desk's unlock nonce (`{nonce, reason}`), or the phone asking for one (`{ask: true}`). */
    const val PACKET_TYPE_UNLOCK_REQUEST = "desklink.unlock.request"

    /** Both ways: the handshake with a Windows computer's full-control helper (docs/FULL-CONTROL.md), `{k: "ready"|"h1"|"h2"|"fin"|"on"|"off", ...}`. */
    const val PACKET_TYPE_CONTROL = "desklink.control"

    /** Desk → phone: continue this terminal (`{sessionId, title, path}`) after Lock & Hand Off. */
    const val PACKET_TYPE_HANDOFF = "desklink.handoff"

    /** Both ways (F6): synced snippets, `{op: "index"|"fetch"|"items", ...}`. */
    const val PACKET_TYPE_SNIPPETS = "desklink.snippets"

    /** Both ways (F6): synced notes, `{op: "index"|"fetch"|"items", ...}`. */
    const val PACKET_TYPE_NOTES = "desklink.notes"

    /** Both ways (F8): synced folder pairs and manifests, `{op: "offer"|"accept"|"decline"|"remove"|"pairs"|"manifest"|"request", ...}`. */
    const val PACKET_TYPE_FOLDERS = "desklink.folders"
    const val PACKET_TYPE_CONTACTS_REQUEST_ALL_UIDS_TIMESTAMPS =
        "desklink.contacts.request_all_uids_timestamps"
    const val PACKET_TYPE_CONTACTS_REQUEST_VCARDS_BY_UIDS =
        "desklink.contacts.request_vcards_by_uid"
    const val PACKET_TYPE_CONTACTS_RESPONSE_UIDS_TIMESTAMPS =
        "desklink.contacts.response_uids_timestamps"
    const val PACKET_TYPE_CONTACTS_RESPONSE_VCARDS = "desklink.contacts.response_vcards"
    const val PACKET_TYPE_TELEPHONY = "desklink.telephony"

    /**
     * Why keys typed in the desk's Phone Screen window reached no text field here: the `reason` of this phone's
     * `input-focus {editable: false}` remote-session report (`editable: true` clears it). Pinned by wire_values.json.
     */
    const val TYPING_ACCESSIBILITY_OFF = "accessibility-off"
    const val TYPING_NO_TEXT_FIELD = "no-text-field"
    const val TYPING_NOT_EDITABLE = "not-editable"
    const val TYPING_TEXT_REFUSED = "text-refused"
    /** The phone is locked: nothing is typed into its lock screen. */
    const val TYPING_LOCKED = "locked"

    /**
     * The `reason` of a remote-session `control-denied` when DeskLink's accessibility service is not running: never
     * turned on, or stopped by Android after it ran (some phones do on a force stop or an update). Worded apart by the
     * desk; pinned by wire_values.json.
     */
    const val CONTROL_DENIED_ACCESSIBILITY_OFF = "Enable DeskLink accessibility control on this Android device"
    const val CONTROL_DENIED_STOPPED_BY_ANDROID =
        "Android turned off DeskLink accessibility control on this Android device (after an update or a force stop)"
}
