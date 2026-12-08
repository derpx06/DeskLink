package org.desklink.mobile.webrtc

/**
 * A weak link must not be held above what it carries. The LAN floor (4 Mbps) and the panel's frame rate are
 * right for a good Wi-Fi, but a crowded one, a hotspot or a 3G/4G-class path carries a fraction of it, and
 * libwebrtc clamps its own estimate to the floor, so the queue (and every frame's lag) only grows. The one
 * signal that survives the clamp is the round trip: fed once a second during a share, it halves the floor
 * (down to [MIN_FLOOR]) and then the frame rate (down to [MIN_FPS]) after 5 s of a queue (on a 60 fps LAN the frame rate is never stepped), and gives both back,
 * one step at a time, after 10 s of a clean link. No device or network is named anywhere.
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

    /** One round-trip sample a second; true when [floor] or [fps] changed. */
    fun onRoundTrip(rttMs: Double): Boolean {
        // The baseline is the lowest lately, and follows a link that got slower for good.
        baselineMs = minOf(baselineMs * 1.01, rttMs)
        when {
            rttMs > baselineMs * 2 + 40 -> { bad++; good = 0 }
            rttMs < baselineMs * 1.3 + 15 -> { good++; bad = 0 }
            else -> bad = 0
        }
        if (bad >= QUEUE_SECONDS) {
            bad = 0
            return when {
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
        /** A frame rate above this is a fast link's (the LAN's 60): a queue there never costs frame rate, only floor. */
        const val WEAK_LINK_FPS = 30
        /** A scroll burst alone queues Wi-Fi for 1-3 s; only a longer queue is a weak link. */
        const val QUEUE_SECONDS = 5
        const val CLEAN_SECONDS = 10
    }
}
