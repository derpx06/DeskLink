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
    fun aLanQueueNeverCostsFrameRateOrHitsTheFloorBeforeFiveSeconds() {
        val monitor = ScreenLinkMonitor(4_000_000, 60)
        monitor.feed(6.0, 5)
        monitor.feed(400.0, 4)
        assertEquals(4_000_000, monitor.floor)
        monitor.feed(400.0, 100)
        assertEquals(60, monitor.fps)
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
}
