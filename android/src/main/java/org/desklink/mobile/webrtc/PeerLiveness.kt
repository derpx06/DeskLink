/*
 * SPDX-License-Identifier: GPL-3.0-or-later
 */
package org.desklink.mobile.webrtc

/**
 * Data-channel liveness (mirrors the desktop's PEER_PROBE_AFTER / PEER_DEAD_AFTER), ticked once a
 * second. Times are monotonic milliseconds.
 *
 * A frozen process (ColorOS freezes DeskLink with the screen off) resumes with the tick firing
 * before the data that arrived meanwhile is delivered; measured from before the freeze, that
 * silence would declare a healthy desk dead. So a tick that comes [FROZEN_GAP_MS] after the last
 * one restarts the silence clock instead.
 */
class PeerLiveness(private val probeAfterMs: Long, private val deadAfterMs: Long) {
    enum class Verdict { OK, PROBE, DEAD }

    private var lastInboundAt = 0L
    private var lastProbeAt = 0L
    private var lastTickAt = 0L
    /** Only real inbound data; the freeze reset never moves it. */
    private var lastHeardAt = 0L

    /** A probe went out and nothing has come back since: the link may be dead; "Connected" is not said meanwhile. */
    @Volatile var quiet = false
        private set

    @Synchronized
    fun start(now: Long) {
        quiet = false
        lastInboundAt = now
        lastProbeAt = now
        lastTickAt = now
    }

    @Synchronized
    fun onInbound(now: Long) {
        quiet = false
        lastInboundAt = now
        lastHeardAt = now
    }

    /**
     * Restarts the silence clocks without touching what was really heard: the screen went off (a
     * freeze may begin) or on (it just ended). The accumulated silence of a frozen process says
     * nothing about the peer, so it is never judged; [heardSince] still sees only real data.
     */
    @Synchronized
    fun restart(now: Long) {
        quiet = false
        lastInboundAt = now
        lastProbeAt = now
        lastTickAt = now
    }

    /** Silence since anything arrived (or the clock was restarted), in ms. */
    @Synchronized
    fun silentFor(now: Long): Long = now - lastInboundAt

    /** Whether anything really arrived at or after [since] (the screen-on probe's answer). */
    @Synchronized
    fun heardSince(since: Long): Boolean = lastHeardAt >= since

    @Synchronized
    fun tick(now: Long): Verdict {
        if (now - lastTickAt > FROZEN_GAP_MS) {
            quiet = false
            lastInboundAt = now
            lastProbeAt = now
        }
        lastTickAt = now
        val silence = now - lastInboundAt
        return when {
            silence >= deadAfterMs -> Verdict.DEAD
            silence >= probeAfterMs && now - lastProbeAt >= probeAfterMs -> {
                lastProbeAt = now
                quiet = true
                Verdict.PROBE
            }
            else -> Verdict.OK
        }
    }

    companion object {
        const val FROZEN_GAP_MS = 3_000L
    }
}
