package org.desklink.mobile.webrtc

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class ScreenLinkMonitorTest {
    private fun ScreenLinkMonitor.feed(rtt: Double, seconds: Int) = repeat(seconds) { onRoundTrip(rtt) }

    @Test
    fun aCleanLinkChangesNothing() {
        val monitor = ScreenLinkMonitor(4_000_000, 60)
        monitor.feed(6.0, 60)
        assertEquals(4_000_000, monitor.floor)
        assertEquals(60, monitor.fps)
    }

    @Test
    fun aQueueHalvesTheFloorThenTheFrameRateAndNeverGoesBelowTheirLimits() {
        val monitor = ScreenLinkMonitor(4_000_000, 30)
        monitor.feed(6.0, 5)
        val floors = mutableListOf<Int>()
        repeat(40) { monitor.onRoundTrip(400.0); floors += monitor.floor }
        assertEquals(300_000, monitor.floor)
        assertEquals(15, monitor.fps)
        assertTrue("steps, not a cliff", floors.zipWithNext().all { (a, b) -> b == a || b >= a / 2 })
    }

    @Test
    fun oneSpikeIsNotAQueue() {
        val monitor = ScreenLinkMonitor(4_000_000, 60)
        monitor.feed(6.0, 5)
        assertFalse(monitor.onRoundTrip(300.0))
        monitor.feed(6.0, 1)
        assertFalse(monitor.onRoundTrip(300.0))
        assertEquals(4_000_000, monitor.floor)
    }

    @Test
    fun aRecoveredLinkGetsTheFrameRateThenTheFloorBack() {
        val monitor = ScreenLinkMonitor(4_000_000, 30)
        monitor.feed(6.0, 5)
        monitor.feed(400.0, 40)
        assertEquals(15, monitor.fps)
        monitor.feed(8.0, 200)
        assertEquals(30, monitor.fps)
        assertEquals(4_000_000, monitor.floor)
    }

    @Test
    fun aLanQueueCostsFrameRateOnlyOnceTheLinkIsShownToBeWeak() {
        val monitor = ScreenLinkMonitor(4_000_000, 60)
        monitor.feed(6.0, 5)
        monitor.feed(400.0, 4)
        assertEquals(4_000_000, monitor.floor)
        monitor.feed(400.0, 3)
        assertEquals(1_000_000, monitor.floor)
        assertEquals(60, monitor.fps)
        monitor.feed(400.0, 100)
        assertEquals("never below 30 there", 30, monitor.fps)
        monitor.feed(8.0, 200)
        assertEquals(60, monitor.fps)
        assertEquals(4_000_000, monitor.floor)
    }

    @Test
    fun aNewPathStartsAgainFromItsOwnLimits() {
        val monitor = ScreenLinkMonitor(4_000_000, 60)
        monitor.feed(6.0, 5)
        monitor.feed(400.0, 10)
        monitor.reset(300_000, 30)
        assertEquals(300_000, monitor.floor)
        assertEquals(30, monitor.fps)
    }

    /** Tablet -> phone, 2026-12-09: the round trip read 8-17 ms while the pacer held packets 0.6-1.4 s. */
    @Test
    fun aPacerQueueOnAQuickNetworkIsStillAQueue() {
        val monitor = ScreenLinkMonitor(1_000_000, 30)
        val pacer = listOf(52L, 630L, 1127L, 1428L, 944L, 630L)
        val changed = pacer.map { monitor.onRoundTrip(14.0, it) }
        assertTrue(changed.any { it })
        assertEquals(500_000, monitor.floor)
        // A scroll on a good link (pacer ~100 ms) never steps anything down, and a drained pacer gives it back.
        val good = ScreenLinkMonitor(4_000_000, 60)
        repeat(30) { assertFalse(good.onRoundTrip(6.0, 100L)) }
        assertEquals(4_000_000, good.floor)
        repeat(ScreenLinkMonitor.CLEAN_SECONDS) { monitor.onRoundTrip(14.0, 5L) }
        assertEquals(1_000_000, monitor.floor)
    }
}
