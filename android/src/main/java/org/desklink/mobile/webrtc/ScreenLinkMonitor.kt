package org.desklink.mobile.webrtc

/**
 * A weak link must not be held above what it carries. The LAN floor (4 Mbps) and the panel's frame rate are
 * right for a good Wi-Fi, but a crowded one, a hotspot or a 3G/4G-class path carries a fraction of it, and
 * libwebrtc clamps its own estimate to the floor, so the queue (and every frame's lag) only grows. The one
 * signals that survive the clamp are the round trip and the pacer's wait: fed once a second during a share, it halves the floor
 * (down to [MIN_FLOOR]) and then the frame rate (down to [MIN_FPS]) after 5 s of a queue and every 2 s while it lasts, and gives both back,
 * one step at a time, after 10 s of a clean link. A 60 fps LAN goes to 30 only once its floor is down to [WEAK_FLOOR]. No device or network is named anywhere.
 */
internal class ScreenLinkMonitor(private var baseFloor: Int, private var baseFps: Int) {
    var floor = baseFloor
        private set
    var fps = baseFps
        private set
    private var baselineMs = Double.POSITIVE_INFINITY
    private var bad = 0
    private var good = 0

    /** A new path (LAN or not) or panel rate: start again from its own limits. */
    fun reset(floor: Int, fps: Int) {
        baseFloor = floor
        baseFps = fps
        this.floor = floor
        this.fps = fps
        bad = 0
        good = 0
    }

    /**
     * One round-trip sample a second, with the mean pacer wait of the packets sent since the last one ([pacerMs], null when
     * none went or it is unknown); true when [floor] or [fps] changed. The pacer counts as a queue on its own: the round trip
     * times only the network, so a sender held at the floor above what the link carries queued in its pacer for seconds while
     * the round trip read 14 ms (tablet -> phone, 2026-12-09: pacer 0.6-1.4 s, rtt 8-17 ms).
     */
    fun onRoundTrip(rttMs: Double, pacerMs: Long? = null): Boolean {
        // The baseline is the lowest lately, and follows a link that got slower for good.
        baselineMs = minOf(baselineMs * 1.01, rttMs)
        val pacerQueued = (pacerMs ?: 0) >= PACER_QUEUE_MS
        when {
            rttMs > baselineMs * 2 + 40 || pacerQueued -> { bad++; good = 0 }
            rttMs < baselineMs * 1.3 + 15 && (pacerMs ?: 0) < PACER_QUEUE_MS / 2 -> { good++; bad = 0 }
            else -> bad = 0
        }
        if (bad >= QUEUE_SECONDS) {
            // The link is known to be weak by now: the next step comes sooner.
            bad = QUEUE_SECONDS - NEXT_STEP_SECONDS
            return when {
                // Half the frames at one size each beat twice as many blurred ones.
                fps > WEAK_LINK_FPS && floor <= WEAK_FLOOR -> { fps = WEAK_LINK_FPS; true }
                floor > MIN_FLOOR -> { floor = maxOf(MIN_FLOOR, floor / 2); true }
                baseFps <= WEAK_LINK_FPS && fps > MIN_FPS -> { fps = maxOf(MIN_FPS, fps / 2); true }
                else -> false
            }
        }
        if (good >= CLEAN_SECONDS) {
            good = 0
            return when {
                fps < baseFps -> { fps = minOf(baseFps, fps * 2); true }
                floor < baseFloor -> { floor = minOf(baseFloor, floor * 2); true }
                else -> false
            }
        }
        return false
    }

    companion object {
        const val MIN_FLOOR = 300_000
        const val MIN_FPS = 15
        /** A frame rate above this is a fast link's (the LAN's 60): a queue there costs floor first. */
        const val WEAK_LINK_FPS = 30
        const val WEAK_FLOOR = 1_000_000
        /** A scroll burst alone queues Wi-Fi for 1-3 s; only a longer queue is a weak link. */
        const val QUEUE_SECONDS = 5
        const val NEXT_STEP_SECONDS = 2
        const val CLEAN_SECONDS = 10
        /** A pacer wait this long is a queue (a scroll on a good LAN stays under ~100 ms; the pacer's own limit is 250). */
        const val PACER_QUEUE_MS = 250L
    }
}
