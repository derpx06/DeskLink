/*
 * SPDX-License-Identifier: GPL-3.0-or-later
 */
package org.desklink.mobile.plugins.mousereceiver

import kotlin.math.hypot

/**
 * Android 7.0/7.1 have no continued strokes (API 26), so a drag cannot follow the pointer live there: the hold is
 * remembered and played back at release as one swipe from where it began to where it ended.
 */
object LegacyDrag {
    const val MIN_MS = 150L
    const val MAX_MS = 1500L

    /** The swipe's length in ms, as long as it was held (within bounds); null = it did not move, so a long press. */
    @JvmStatic
    fun swipeMillis(fromX: Int, fromY: Int, toX: Int, toY: Int, heldMs: Long, slop: Int): Long? =
        if (hypot((toX - fromX).toDouble(), (toY - fromY).toDouble()) <= slop) null
        else heldMs.coerceIn(MIN_MS, MAX_MS)
}
