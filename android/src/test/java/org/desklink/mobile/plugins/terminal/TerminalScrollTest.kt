/*
 * SPDX-License-Identifier: GPL-3.0-or-later
 */
package org.desklink.mobile.plugins.terminal

import org.junit.Assert.assertEquals
import org.junit.Test

class TerminalScrollTest {
    @Test
    fun offsetAndSplitAreInverse() {
        for (offset in 0..400 step 7) {
            val (row, rem) = TerminalScroll.split(offset, 20, 100)
            assertEquals(offset, TerminalScroll.offset(row, rem, 20))
        }
    }

    @Test
    fun halfARowIsHalfARowNotARoundedRow() {
        assertEquals(-1 to 10, TerminalScroll.split(30, 20, 100))
    }

    @Test
    fun itNeverScrollsPastTheLiveScreenOrTheOldestHistory() {
        assertEquals(0 to 0, TerminalScroll.split(-50, 20, 100))
        assertEquals(-5 to 0, TerminalScroll.split(10_000, 20, 5))
    }

    @Test
    fun theLiveScreenHasNoRemainder() {
        assertEquals(0 to 0, TerminalScroll.split(0, 20, 100))
    }
}
