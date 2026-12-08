/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.backends.lan

import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * A10: a UDP beacon's restart claim (a new instanceId) is unauthenticated: one spoofed with the desk's address made the
 * phone replace a healthy bootstrap socket, once a second. It replaces the link only once that link has gone quiet.
 */
class SpoofedBeaconTest {
    @Test
    fun aRestartClaimLeavesALinkThatIsStillTalking() {
        assertFalse(LanLinkProvider.shouldDialBeacon(true, true, 2_000))
        assertFalse("no claim, no new link", LanLinkProvider.shouldDialBeacon(true, false, 60_000))
    }

    @Test
    fun aRestartClaimReplacesAQuietLinkAndNoLinkIsAlwaysDialed() {
        assertTrue(LanLinkProvider.shouldDialBeacon(true, true, LanLinkProvider.RESTART_BEACON_SILENCE_MILLIS + 1))
        assertTrue(LanLinkProvider.shouldDialBeacon(false, false, 0))
    }
}
