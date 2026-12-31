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

    /** An update ends the process too: counted, two updates in a week told the person Android keeps stopping DeskLink. */
    @Test
    fun anUpdateOrAStopByThePersonIsNotTheSystemsDoing() {
        assertTrue(ServiceWatchdog.deliberate(android.app.ApplicationExitInfo.REASON_PACKAGE_UPDATED))
        assertTrue(ServiceWatchdog.deliberate(android.app.ApplicationExitInfo.REASON_PACKAGE_STATE_CHANGE))
        assertTrue(ServiceWatchdog.deliberate(android.app.ApplicationExitInfo.REASON_USER_REQUESTED))
        assertFalse(ServiceWatchdog.deliberate(android.app.ApplicationExitInfo.REASON_OTHER))
        assertFalse(ServiceWatchdog.deliberate(android.app.ApplicationExitInfo.REASON_LOW_MEMORY))
        assertFalse(ServiceWatchdog.deliberate(null))
    }

    @Test
    fun anUpdateFromBeforeTheServiceStartedDoesNotHideAKill() {
        val update = android.app.ApplicationExitInfo.REASON_PACKAGE_UPDATED
        assertTrue(ServiceWatchdog.onPurpose(update, exitAt = 20, since = 10))
        assertFalse(ServiceWatchdog.onPurpose(update, exitAt = 10, since = 20))
        assertFalse(ServiceWatchdog.onPurpose(android.app.ApplicationExitInfo.REASON_LOW_MEMORY, exitAt = 20, since = 10))
    }
}
