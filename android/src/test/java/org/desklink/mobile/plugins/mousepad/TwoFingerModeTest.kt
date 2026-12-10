package org.desklink.mobile.plugins.mousepad

import org.junit.Assert.assertEquals
import org.junit.Test

class TwoFingerModeTest {
    private val slop = 24f

    @Test
    fun `fingers moving together scroll even though they spread a little`() {
        assertEquals(TwoFingerMode.Scroll, twoFingerMode(travel = 60f, spread = 30f, slop = slop))
    }

    @Test
    fun `fingers moving apart zoom`() {
        assertEquals(TwoFingerMode.Zoom, twoFingerMode(travel = 10f, spread = 80f, slop = slop))
    }

    @Test
    fun `small movements decide nothing yet`() {
        assertEquals(TwoFingerMode.Undecided, twoFingerMode(travel = 10f, spread = 30f, slop = slop))
    }
}

class ScrollToSendTest {
    @org.junit.Test
    fun aPhoneGetsUnitsAndItsFingerFollowsTheFingers() {
        // 30 remote pixels down is one unit down on a phone (its finger moves down too).
        org.junit.Assert.assertEquals(0.0 to 1.0, scrollToSend(0.0, 30.0, peerIsPhone = true))
        // A computer keeps pixels, wheel-signed.
        org.junit.Assert.assertEquals(-0.0 to -30.0, scrollToSend(0.0, 30.0, peerIsPhone = false))
    }
}
