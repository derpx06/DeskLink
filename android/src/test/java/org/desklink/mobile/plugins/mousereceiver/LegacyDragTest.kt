package org.desklink.mobile.plugins.mousereceiver

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

/** Android 7.0/7.1 play a drag back at release: a still hold is a long press, a moved one a swipe as long as the hold. */
class LegacyDragTest {
    @Test
    fun aHoldThatStaysWithinTheSlopIsALongPress() {
        assertNull(LegacyDrag.swipeMillis(100, 100, 105, 103, heldMs = 900, slop = 8))
    }

    @Test
    fun aMovedHoldIsASwipeLastingTheHoldWithinBounds() {
        assertEquals(600L, LegacyDrag.swipeMillis(100, 100, 100, 400, heldMs = 600, slop = 8))
        assertEquals(LegacyDrag.MIN_MS, LegacyDrag.swipeMillis(100, 100, 400, 100, heldMs = 20, slop = 8))
        assertEquals(LegacyDrag.MAX_MS, LegacyDrag.swipeMillis(100, 100, 400, 100, heldMs = 9000, slop = 8))
    }
}
