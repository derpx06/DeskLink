/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.plugins.inputdevicesreceiver

import android.content.Context
import androidx.core.content.edit
import androidx.preference.PreferenceManager
import kotlin.math.roundToInt

/**
 * F4 glide: the desk's pointer and keyboard continue onto this phone across a screen edge.
 *
 * Consent is the per-desk switch "Let <desk> control this phone" (off by default); while a glide is
 * on, the desk's mousepad packets need no screen lease. One glide at a time: [activeDesk].
 */
object Glide {
    // The phone's edge the pointer entered by, from the desk's Qt exit edge (G1): the desk's bottom
    // (Qt 8) is this phone's top, and so on.
    const val TOP_EDGE = 0x8
    const val LEFT_EDGE = 0x4
    const val RIGHT_EDGE = 0x2
    const val BOTTOM_EDGE = 0x1
    const val NONE_EDGE = 0

    /** G7: at most this many G1 enters a second; a desk sends one per crossing. */
    const val MAX_ENTERS_PER_SECOND = 10

    /** A glide with no packet for this long is over: the desk went away without G4 (a pointer left idle is rarely this long). */
    const val IDLE_END_MS = 600_000L

    /** G7: the desk sends ≤ 125 motion packets a second (older desks 250); twice the old rate is a flood, dropped. */
    const val MAX_PACKETS_PER_SECOND = 500

    /** G7: key text per packet. */
    const val MAX_KEY_CHARS = 16

    /** Per desk, for the coordinator: mousepad packets while gliding. */
    val packets = org.desklink.mobile.helpers.RateLimiter(MAX_PACKETS_PER_SECOND, 1000, "DeskLink/Glide")

    /** A glide packet the phone takes: within the rate and the key bound. */
    fun accepts(deviceId: String, key: String?): Boolean =
        (key == null || key.length <= MAX_KEY_CHARS) && packets.allow(deviceId)

    /** Desk px are bounded so a junk delta cannot overflow the scaling. */
    const val MAX_DESK_PX = 100_000.0

    @Volatile var activeDesk: String? = null
        private set
    @Volatile var enterEdge = NONE_EDGE
        private set
    /** G1 `edgeLength`, or null for raw pixels (KDE peers). */
    @Volatile var edgeLength: Double? = null
        private set
    @Volatile var lastPacketAt = 0L

    /**
     * How far (px) the pointer goes in before the edge it came in by gives it back, or how far it is pushed
     * against that edge instead. It enters 1 px from that edge, and a hand's wobble at the crossing used to
     * hand it straight back (the owner's Glide bounced within a second, every time).
     */
    const val ARM_PX = 48

    @Volatile private var armed = false
    @Volatile private var pushed = 0.0

    fun isGliding(deviceId: String, now: Long = android.os.SystemClock.elapsedRealtime()): Boolean =
        activeDesk == deviceId && enterEdge != NONE_EDGE && now - lastPacketAt < IDLE_END_MS

    /** Desks Glide is armed for (switch on, link live): the accessibility service stays bound meanwhile (GL2). */
    private val armedDesks = java.util.concurrent.ConcurrentHashMap.newKeySet<String>()
    fun setArmed(deviceId: String, on: Boolean) { if (on) armedDesks.add(deviceId) else armedDesks.remove(deviceId) }
    fun anyArmed() = armedDesks.isNotEmpty()

    /** This desk's glide began and has had no packet for [IDLE_END_MS]: the pointer is still here and must go back (GL3). */
    fun expired(deviceId: String, now: Long = android.os.SystemClock.elapsedRealtime()): Boolean =
        activeDesk == deviceId && enterEdge != NONE_EDGE && now - lastPacketAt >= IDLE_END_MS

    fun begin(deviceId: String, edge: Int, length: Double?, now: Long = android.os.SystemClock.elapsedRealtime()) {
        activeDesk = deviceId
        enterEdge = edge
        edgeLength = length
        lastPacketAt = now
        armed = false
        pushed = 0.0
        clearNotices(deviceId)
    }

    fun end() {
        enterEdge = NONE_EDGE
        activeDesk = null
        edgeLength = null
    }

    private fun key(deviceId: String) = "glide_allowed_$deviceId"

    fun allowed(context: Context, deviceId: String): Boolean =
        PreferenceManager.getDefaultSharedPreferences(context).getBoolean(key(deviceId), false)

    fun setAllowed(context: Context, deviceId: String, on: Boolean) {
        PreferenceManager.getDefaultSharedPreferences(context).edit { putBoolean(key(deviceId), on) }
        // Turned on (from the prompt or the switch): any pending ask for it is answered.
        if (on) org.desklink.mobile.plugins.desksettings.Asks.forget(context, deviceId, SETTING_KEY)
        org.desklink.mobile.plugins.permissions.PermissionsReporter.changed(context, deviceId)
    }

    /** The key of `desklink.settings.request {set: {glide: true}}`: the desk asks this phone to turn Glide on (mirrored desk side). */
    const val SETTING_KEY = "glide"

    /** How long Home keeps saying "refused while locked" after it happened. */
    const val NOTICE_MS = 600_000L

    private val refusedLockedAt = java.util.concurrent.ConcurrentHashMap<String, Long>()

    /**
     * The desk asked this phone to turn Glide on and the person has not answered yet (Home's Glide row offers Allow).
     * Read from the one list of pending asks ([org.desklink.mobile.plugins.desksettings.Asks]), never a second flag.
     */
    fun asking(deviceId: String, now: Long = System.currentTimeMillis()): Boolean =
        org.desklink.mobile.plugins.desksettings.Asks.waiting(now).any { it.deskId == deviceId && it.feature.key == SETTING_KEY }

    /** A glide was handed back because this phone was locked; cleared by the next glide or a new answer. */
    fun markRefusedLocked(deviceId: String, now: Long = android.os.SystemClock.elapsedRealtime()) { refusedLockedAt[deviceId] = now }

    fun refusedLocked(deviceId: String, now: Long = android.os.SystemClock.elapsedRealtime()): Boolean =
        refusedLockedAt[deviceId]?.let { now - it < NOTICE_MS } == true

    /** The person answered (turned it on, or tried again): the locked notice goes. */
    fun clearNotices(deviceId: String) {
        refusedLockedAt.remove(deviceId)
    }

    /** A known Qt exit edge, read as the phone's entry edge; anything else is not one. */
    fun validEdge(edge: Int) = edge == TOP_EDGE || edge == LEFT_EDGE || edge == RIGHT_EDGE || edge == BOTTOM_EDGE

    /**
     * G1: where the pointer appears on a [width]×[height] screen. Along the edge the desk's delta is
     * scaled by [length] when the desk sent it (no jump), else taken as pixels.
     */
    fun entry(edge: Int, deltax: Double, deltay: Double, length: Double?, width: Int, height: Int): Pair<Int, Int> {
        fun along(delta: Double, size: Int): Int {
            val d = delta.coerceIn(-MAX_DESK_PX, MAX_DESK_PX)
            val px = if (length != null) d * size / length else d
            return px.roundToInt().coerceIn(0, size - 1)
        }
        return when (edge) {
            TOP_EDGE -> along(deltax, width) to 1
            BOTTOM_EDGE -> along(deltax, width) to height - 1
            LEFT_EDGE -> 1 to along(deltay, height)
            else -> width - 1 to along(deltay, height)
        }
    }

    /**
     * Whether the edge the pointer came in by may give it back, the pointer now at ([x], [y]) after a
     * move of ([dx], [dy]): once it has been [ARM_PX] inside, or pushed [ARM_PX] against that edge.
     */
    fun mayHandBack(edge: Int, x: Int, y: Int, dx: Double, dy: Double, width: Int, height: Int): Boolean {
        val depth = when (edge) {
            TOP_EDGE -> y
            BOTTOM_EDGE -> height - y
            LEFT_EDGE -> x
            RIGHT_EDGE -> width - x
            else -> return true
        }
        val toward = when (edge) {
            TOP_EDGE -> -dy
            BOTTOM_EDGE -> dy
            LEFT_EDGE -> -dx
            else -> dx
        }
        if (depth >= ARM_PX) armed = true
        pushed = if (depth <= 0) pushed + toward.coerceAtLeast(0.0) else 0.0
        return armed || pushed >= ARM_PX
    }

    /**
     * G3: the release deltas when the pointer at ([x], [y]) has reached the edge it entered by, in
     * the desk's units; null while it is still inside.
     */
    fun release(edge: Int, x: Int, y: Int, length: Double?, width: Int, height: Int): Pair<Int, Int>? {
        val atEdge = when (edge) {
            TOP_EDGE -> y <= 0
            BOTTOM_EDGE -> y >= height
            LEFT_EDGE -> x <= 0
            RIGHT_EDGE -> x >= width
            else -> false
        }
        return if (atEdge) handBack(edge, x, y, length, width, height) else null
    }

    /** G3 deltas for the pointer at ([x], [y]) wherever it is: along the entry edge, in the desk's units. */
    fun handBack(edge: Int, x: Int, y: Int, length: Double?, width: Int, height: Int): Pair<Int, Int> {
        fun back(px: Int, size: Int): Int = if (length != null && size > 0) (px.toDouble() * length / size).roundToInt() else px
        return when (edge) {
            TOP_EDGE, BOTTOM_EDGE -> back(x.coerceIn(0, width), width) to 0
            else -> 0 to back(y.coerceIn(0, height), height)
        }
    }
}
