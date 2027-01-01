/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.plugins.mousereceiver

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class ScrollFingerTest {
    private val finger = ScrollFinger()
    private fun next(atY: Int = 1000) = finger.step(500, atY, 1080, 2400, 100, 24)
    private fun all(atY: Int = 1000) = buildList { var n = 0; while (finger.busy && n++ < 2000) next(atY)?.let(::add) }

    @Test
    fun aLongScrollIsOneTouchThatLosesNothing() {
        val moves = buildList {
            repeat(10) { finger.add(0f, -60f); repeat(3) { next(1500)?.let(::add) } }
            addAll(all(1500))
        }
        assertEquals("one touch", 1, moves.count { it.down })
        assertEquals(1, moves.count { it.lift })
        assertTrue("it begins with the first frame", moves.first().down && !moves.first().lift)
        assertEquals("all of it, and what the app ignores first", -624, moves.sumOf { it.y - it.fromY })
        moves.zipWithNext { a, b -> assertEquals("each goes on where the last one ended", a.x to a.y, b.fromX to b.fromY) }
        assertFalse(finger.busy)
    }

    @Test
    fun itRestsBeforeItLifts() {
        finger.add(0f, 90f)
        var rest = 0
        while (true) {
            val m = next()
            if (m == null) rest++ else { if (m.lift) break; rest = 0 }
        }
        assertTrue("$rest frames", rest in 5..10)
    }

    @Test
    fun atTheEdgeItGoesOnFromThePointer() {
        finger.add(0f, 4000f)
        val moves = all(2000)
        assertTrue(moves.count { it.down } > 1)
        assertEquals(moves.count { it.down }, moves.count { it.lift })
        assertTrue(moves.all { it.y in 1..2398 })
        assertFalse(finger.busy)
    }

    @Test
    fun itNeverStartsInTheSystemsEdge() {
        finger.add(0f, -90f)
        assertEquals(2300, next(2399)!!.fromY)
    }

    @Test
    fun aTapEndsItAtOnce() {
        assertNull(finger.end())
        finger.add(0f, 90f)
        next()
        assertTrue(finger.end()!!.lift)
        assertFalse(finger.busy)
    }

    @Test
    fun aTinyScreenNeverKeepsItGoing() {
        finger.add(0f, 500f)
        var n = 0
        while (finger.busy && n < 500) { finger.step(1, 1, 3, 3, 100, 24); n++ }
        assertTrue(n < 500)
    }
}
