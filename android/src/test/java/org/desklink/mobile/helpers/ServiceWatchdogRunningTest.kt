/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.helpers

import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class ServiceWatchdogRunningTest {
    @Test
    fun aStartThatFindsRunningStillSetInTheSameBootFollowsAKill() {
        assertTrue(ServiceWatchdog.diedUncleanly(running = true, bootThen = 7, bootNow = 7))
        assertFalse("after a reboot the flag means nothing", ServiceWatchdog.diedUncleanly(true, 6, 7))
        assertFalse("an orderly onDestroy cleared it", ServiceWatchdog.diedUncleanly(false, 7, 7))
    }
}
