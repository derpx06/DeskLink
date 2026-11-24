/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.plugins.terminal

import org.junit.Assert.assertEquals
import org.junit.Test

/** Output arriving while the reader is up in the history must not drag the view back to the bottom. */
class TerminalScrollbackTest {
    private fun next(top: Int, shift: Int, history: Int, keep: Boolean) = TerminalView.nextTopRow(top, shift, history, keep)

    @Test fun atTheBottomTheViewStaysLive() {
        assertEquals(0, next(top = 0, shift = 5, history = 100, keep = false))
    }

    @Test fun scrolledBackStaysOnTheSameTextAsLinesArrive() {
        // Reading 20 rows up; 3 new lines scroll in: the same text is now 23 rows up.
        assertEquals(-23, next(top = -20, shift = 3, history = 100, keep = true))
    }

    @Test fun aRedrawWithNoNewLinesLeavesTheViewWhereItIs() {
        assertEquals(-20, next(top = -20, shift = 0, history = 100, keep = true))
    }

    @Test fun neverPastTheOldestHistory() {
        assertEquals(-100, next(top = -98, shift = 10, history = 100, keep = true))
    }

    @Test fun neverBelowTheLiveScreen() {
        assertEquals(0, next(top = -2, shift = -5, history = 100, keep = true))
    }
}

/** Two open terminals with the same name are told apart. */
class TerminalTabNamesTest {
    @Test fun repeatedNamesAreNumberedAndUniqueOnesLeftAlone() {
        assertEquals(listOf("Shell", "Shell 2", "build", "Shell 3"), numberedNames(listOf("Shell", "Shell", "build", "Shell")))
        assertEquals(listOf("~", "build"), numberedNames(listOf("~", "build")))
        assertEquals(emptyList<String>(), numberedNames(emptyList()))
    }
}
