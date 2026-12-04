/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.helpers

import org.junit.Assert.assertEquals
import org.junit.Test

class TimeWordsTest {
    @Test
    fun underAMinuteIsJustNowNotZeroMinutes() {
        val now = 1_700_000_000_000L
        assertEquals("just now", TimeWords.ago(now, now, "just now"))
        assertEquals("just now", TimeWords.ago(now - 59_000, now, "just now"))
        assertEquals("a clock a little ahead is still just now", "just now", TimeWords.ago(now + 5_000, now, "just now"))
    }
}
