/*
 * SPDX-License-Identifier: GPL-3.0-or-later
 */
package org.desklink.mobile.plugins.terminal

/**
 * Pixel-smooth history scrolling, as arithmetic. The view keeps a whole row ([topRow], 0 = live screen, negative =
 * scrollback) plus [remainder] pixels the content is shifted down by, so it can show the bottom of the row above.
 */
object TerminalScroll {
    /** Pixels scrolled back from the live screen. */
    fun offset(topRow: Int, remainder: Int, cell: Int): Int = -topRow * cell + remainder

    /** (topRow, remainder) for [offsetPx] pixels back, clamped to [historyRows] rows of history. */
    fun split(offsetPx: Int, cell: Int, historyRows: Int): Pair<Int, Int> {
        val clamped = offsetPx.coerceIn(0, historyRows * cell)
        return -(clamped / cell) to clamped % cell
    }
}
