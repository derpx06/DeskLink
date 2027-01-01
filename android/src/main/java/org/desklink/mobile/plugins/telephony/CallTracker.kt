/*
 * SPDX-License-Identifier: GPL-3.0-or-later
 */
package org.desklink.mobile.plugins.telephony

import org.desklink.mobile.NetworkPacket
import org.desklink.mobile.protocol.desklinkv9.DeskLinkProtocol
import org.json.JSONArray
import org.json.JSONObject

/** One call as T1 describes it. */
data class TrackedCall(
    val callId: String,
    val state: String,
    val incoming: Boolean,
    /** Unix ms when it was answered (talking) or placed. */
    val startedAt: Long?,
    val contactName: String? = null,
    val number: String? = null,
    /** F5 K4: the shared contact's uid, sent even with "Show caller" off when contacts are shared. */
    val contactUid: String? = null,
)

/** What the phone's own telephony reports: no call, ringing, or off the hook (TelephonyManager). */
enum class LineState { IDLE, RINGING, OFFHOOK }

/**
 * The calls, from the platform's coarse line state (all an app without call-log access gets):
 * IDLE → RINGING is a new incoming call; RINGING → OFFHOOK answers it (a call already talking is
 * then held); IDLE → OFFHOOK is an outgoing call; OFFHOOK → RINGING is a call waiting; RINGING →
 * IDLE with nothing else is missed (unless the phone declined it on request); OFFHOOK → IDLE ends
 * everything. Pure and clock-injected, for tests.
 */
class CallTracker(
    private val now: () -> Long,
    /** The call that was up when the app last stopped: kept if the line is still off the hook. */
    private var restored: TrackedCall? = null,
    private val newId: () -> String,
) {
    var calls: List<TrackedCall> = emptyList()
        private set
    private var line = LineState.IDLE
    /** Declined from here (or the desk): its ringing → idle is not a missed call. */
    private var declined: String? = null

    /** The line changed. Returns a missed call when one just went unanswered. */
    fun onLine(next: LineState): TrackedCall? {
        val previous = line
        line = next
        // Only the first report after start-up may resume the saved call.
        val saved = restored
        restored = null
        if (previous == next) return null
        var missed: TrackedCall? = null
        calls = when (next) {
            LineState.RINGING -> calls + TrackedCall(newId(), STATE_RINGING, incoming = true, startedAt = null)
            LineState.OFFHOOK -> when (previous) {
                // A waiting call that was declined is gone; the one that was up goes on, not held.
                LineState.RINGING -> calls.filter { it.callId != declined }.takeIf { it.size in 1 until calls.size } ?: calls.map { call ->
                    when (call.state) {
                        STATE_RINGING -> call.copy(state = STATE_TALKING, startedAt = now())
                        STATE_TALKING -> call.copy(state = STATE_HELD)
                        else -> call
                    }
                }
                // Off the hook at start-up with a call saved: the same call, its timer intact.
                else -> listOf(saved ?: TrackedCall(newId(), STATE_TALKING, incoming = false, startedAt = now()))
            }
            LineState.IDLE -> {
                if (previous == LineState.RINGING) {
                    missed = calls.lastOrNull { it.state == STATE_RINGING }?.takeIf { it.callId != declined }
                }
                emptyList()
            }
        }
        if (next == LineState.IDLE) declined = null
        // A waiting call that stopped ringing while another stays up (OFFHOOK → OFFHOOK is not
        // reported by the platform; the ringing one disappears on the next change).
        return missed
    }

    /** The phone ended a ringing call on request: it is not "missed". */
    fun markDeclined() {
        declined = calls.lastOrNull { it.state == STATE_RINGING }?.callId
    }

    fun ringing(): TrackedCall? = calls.lastOrNull { it.state == STATE_RINGING }

    fun hasCall(): Boolean = calls.isNotEmpty()

    /** Names the current calls from the dialer notification (or contacts), when the person allows it. */
    fun annotate(contactName: String?, number: String?, contactUid: String? = null, forCallId: String? = null): Boolean {
        if (contactName == null && number == null && contactUid == null) return false
        // A lookup that began for one call is never written onto another: if that call is gone, the answer is dropped.
        if (forCallId != null && calls.none { it.callId == forCallId }) return false
        calls = calls.map {
            if (forCallId != null) {
                if (it.callId != forCallId) return@map it
                it.copy(contactName = contactName ?: it.contactName, number = number ?: it.number, contactUid = contactUid ?: it.contactUid)
            } else if (it.state == STATE_RINGING || calls.size == 1) {
                it.copy(contactName = contactName ?: it.contactName, number = number ?: it.number, contactUid = contactUid ?: it.contactUid)
            } else {
                it
            }
        }
        return true
    }

    companion object {
        /**
         * How long the phone stays awake to get a line change to the desk: a ring is the one that
         * matters (the desk shows it while the phone is dozing), a missed call as long, everything
         * else a moment. The event is already on the interactive lane; this only stops the CPU
         * sleeping between the telephony callback and the data channel's send.
         */
        fun wakeLeaseMs(line: LineState, missed: Boolean): Long = when {
            line == LineState.RINGING || missed -> 15_000L
            else -> 5_000L
        }

        const val STATE_RINGING = "ringing"
        const val STATE_DIALING = "dialing"
        const val STATE_TALKING = "talking"
        const val STATE_HELD = "held"

        /** T1: the full snapshot. Names and numbers only when [showCaller] (T3). */
        fun snapshotPacket(calls: List<TrackedCall>, muted: Boolean, silenced: Boolean, showCaller: Boolean) =
            NetworkPacket(DeskLinkProtocol.PACKET_TYPE_TELEPHONY).apply {
                this["calls"] = JSONArray(calls.map { call ->
                    JSONObject().apply {
                        put("callId", call.callId)
                        put("state", call.state)
                        put("incoming", call.incoming)
                        call.startedAt?.let { put("startedAt", it) }
                        call.contactUid?.let { put("contactUid", it) }
                        if (showCaller) {
                            call.contactName?.let { put("contactName", it) }
                            call.number?.let { put("number", it) }
                        }
                    }
                })
                this["muted"] = muted
                this["silenced"] = silenced
            }

        /** `calls: []`: off, or no permission (Phase 1 empty form). */
        fun emptySnapshot() = snapshotPacket(emptyList(), muted = false, silenced = false, showCaller = false)

        /** T1 one-shot `{missed: {callId, contactName?, number?, contactUid?, at}}`. */
        fun missedPacket(call: TrackedCall, at: Long, showCaller: Boolean) = NetworkPacket(DeskLinkProtocol.PACKET_TYPE_TELEPHONY).apply {
            this["missed"] = JSONObject().apply {
                put("callId", call.callId)
                put("at", at)
                call.contactUid?.let { put("contactUid", it) }
                if (showCaller) {
                    call.contactName?.let { put("contactName", it) }
                    call.number?.let { put("number", it) }
                }
            }
        }

        /** T2's `{error, action}` reply, inside `desklink.telephony`. */
        fun errorPacket(error: String, action: String) = NetworkPacket(DeskLinkProtocol.PACKET_TYPE_TELEPHONY).apply {
            this["error"] = error
            this["action"] = action
        }

        /**
         * Without the invisible direction and isolate marks dialers wrap numbers in
         * (U+200E/F, U+202A–E, U+2066–9), which made "\u2066+1 555…\u2069" not a number.
         */
        fun plain(text: String): String = text.filterNot { it == '\u200E' || it == '\u200F' || it in '\u202A'..'\u202E' || it in '\u2066'..'\u2069' }

        /** The call worth keeping across an app restart: the one talking while off the hook. */
        fun toSave(calls: List<TrackedCall>): TrackedCall? = calls.firstOrNull { it.state == STATE_TALKING }

        fun encode(call: TrackedCall): String = JSONObject().put("callId", call.callId).put("incoming", call.incoming)
            .apply { call.startedAt?.let { put("startedAt", it) } }.toString()

        fun decode(saved: String?): TrackedCall? = runCatching {
            val json = JSONObject(requireNotNull(saved))
            TrackedCall(json.getString("callId"), STATE_TALKING, json.getBoolean("incoming"), json.optLong("startedAt").takeIf { json.has("startedAt") })
        }.getOrNull()

        /**
         * A number the desk may dial: digits, a leading `+`, and the separators space - . ( ), at most 32 characters. Never
         * `*` or `#` anywhere: those make an MMI/USSD code (`**21*number#` forwards every call, `**04*…#` changes the SIM
         * PIN) that the telephony stack runs as if it were a call.
         */
        fun dialable(number: String?): String? =
            number?.let(::plain)?.trim()?.takeIf { text ->
                text.length in 1..32 && text.any(Char::isDigit) &&
                    text.withIndex().all { (i, c) -> c.isDigit() || c in "() -." || (c == '+' && i == 0) }
            }
    }
}
