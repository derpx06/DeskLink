/*
 * SPDX-License-Identifier: GPL-3.0-or-later
 */
package org.desklink.mobile.plugins.telephony

/** What the phone can do to a call; the platform behind it is swapped for a fake in tests. */
interface CallControls {
    /** Whether this Android version lets an app answer or end a call at all (8.0+); false = say so, not "permission". */
    fun osCanAnswer(): Boolean = true
    fun canAnswer(): Boolean
    fun canDial(): Boolean
    fun acceptRingingCall(): Boolean
    /** TelecomManager.endCall (API 28+, ANSWER_PHONE_CALLS); false when it is not available. */
    fun endCall(): Boolean
    /** The dialer notification's own Decline / Hang up button, when the listener sees it. */
    fun notificationAction(hangUp: Boolean): Boolean
    fun muteRinger(): Boolean
    fun setMicrophoneMute(mute: Boolean): Boolean
    fun placeCall(number: String): Boolean
    /** A heads-up on the phone, "<desk> wants to call <number>" with Allow and Deny; the call is placed only on Allow. */
    fun askToPlaceCall(number: String): Boolean
    /** F5 K5: the messaging app's compose screen for [number] (or a heads-up to open it); false when none can. */
    fun openMessages(number: String): Boolean
}

/** Flags T1 reports besides the calls. */
class CallFlags {
    var muted = false
    var silenced = false
}

/** T2, `desklink.telephony.request {action, callId?, number?}`. */
object CallRequests {
    const val ERROR_PERMISSION = "permission"
    const val ERROR_NO_CALL = "no-call"
    const val ERROR_FAILED = "failed"
    /** The desk asked to dial an emergency number: refused, the phone's own dialer is the way (mirrors the desk's list). */
    const val ERROR_EMERGENCY = "emergency"
    /** This Android version has no way for an app to do it (answer below 8.0); no permission would help. */
    const val ERROR_UNSUPPORTED = "unsupported"

    /** The shared list (wire_values.json `telephony.emergency`, the desk's `calls::EMERGENCY`), in its order. */
    internal val EMERGENCY = listOf(
        "112", "911", "999", "000", "110", "119", "118", "122", "100", "101",
        "102", "108", "115", "117", "113", "144", "155", "190", "199", "933",
    )

    /**
     * An emergency number, bare, with a leading `+` or `00`, or behind a country code (`+44 999`, `0044 112`, `+1 911`);
     * separators ignored. Mirrors the desk's `dial_refusal`. Bare first: Australia's 000 starts like the prefix 00.
     */
    fun isEmergency(number: String): Boolean {
        val n = number.filter { it.isDigit() || it == '+' }
        if (n.removePrefix("+") in EMERGENCY) return true
        val international = when {
            n.startsWith("+") -> n.drop(1)
            n.startsWith("00") -> n.drop(2)
            else -> return false
        }
        // "+00…" carries a second prefix; but "00000" is 00 + Australia's 000, so both readings are tried.
        return listOf(international, international.removePrefix("00")).any { digits ->
            EMERGENCY.any { code -> digits.endsWith(code) && digits.length - code.length <= 3 }
        }
    }

    /** Runs [action]; null when done (the caller replies with a fresh snapshot), else the T2 error. */
    fun handle(action: String, number: String?, tracker: CallTracker, controls: CallControls, flags: CallFlags): String? = when (action) {
        "answer" -> when {
            tracker.ringing() == null -> ERROR_NO_CALL
            !controls.osCanAnswer() -> ERROR_UNSUPPORTED
            !controls.canAnswer() -> ERROR_PERMISSION
            controls.acceptRingingCall() -> null
            else -> ERROR_FAILED
        }
        "decline" -> if (tracker.ringing() == null) ERROR_NO_CALL else {
            tracker.markDeclined()
            hangUp(controls)
        }
        "end" -> if (!tracker.hasCall()) ERROR_NO_CALL else hangUp(controls)
        "silence" -> when {
            tracker.ringing() == null -> ERROR_NO_CALL
            controls.muteRinger() -> null.also { flags.silenced = true }
            else -> ERROR_FAILED
        }
        "mute", "unmute" -> when {
            !tracker.hasCall() -> ERROR_NO_CALL
            controls.setMicrophoneMute(action == "mute") -> null.also { flags.muted = action == "mute" }
            else -> ERROR_FAILED
        }
        "dial" -> {
            val dialable = CallTracker.dialable(number)
            when {
                dialable != null && isEmergency(dialable) -> ERROR_EMERGENCY
                !controls.canDial() -> ERROR_PERMISSION
                dialable == null -> ERROR_FAILED
                // The computer asks, the person on the phone decides: nothing is dialled from here.
                controls.askToPlaceCall(dialable) -> null
                else -> ERROR_FAILED
            }
        }
        "message" -> {
            val dialable = CallTracker.dialable(number)
            if (dialable != null && controls.openMessages(dialable)) null else ERROR_FAILED
        }
        else -> ERROR_FAILED
    }

    /** What the dialer's Decline and Hang up buttons are called (AOSP and the common OEM dialers), whole titles only. */
    private val DECLINE_TITLES = setOf("decline", "reject", "decline call", "reject call")
    private val HANG_UP_TITLES = setOf("hang up", "end call", "end", "hangup", "hang-up")

    /**
     * Which of a dialer notification's [titles] is the button that ends the call, or null. A title must be the whole
     * word(s), never a part of another ("Send message", "Friend" and "Attend" are not "end"), and an ambiguous
     * notification is not tapped at all.
     */
    fun endAction(titles: List<String?>, hangUp: Boolean): Int? {
        val wanted = if (hangUp) HANG_UP_TITLES + DECLINE_TITLES else DECLINE_TITLES + HANG_UP_TITLES
        val hits = titles.withIndex().filter { (_, title) -> title?.trim()?.lowercase() in wanted }
        return hits.singleOrNull()?.index
    }

    private fun hangUp(controls: CallControls): String? = when {
        controls.endCall() -> null
        controls.notificationAction(hangUp = true) -> null
        !controls.osCanAnswer() -> ERROR_UNSUPPORTED
        !controls.canAnswer() -> ERROR_PERMISSION
        else -> ERROR_FAILED
    }
}
