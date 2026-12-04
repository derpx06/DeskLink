/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.plugins.screen

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class PhoneScreenShareGuardTest {
    @Test fun aDifferentComputerWhileOneIsSharedIsASecondShare() {
        assertTrue(PhoneScreenCaptureService.isSecondShare("desk-a", "desk-b"))
    }

    @Test fun theSameComputerOrNoShareYetIsNot() {
        assertFalse(PhoneScreenCaptureService.isSecondShare("desk-a", "desk-a"))
        assertFalse(PhoneScreenCaptureService.isSecondShare(null, "desk-b"))
        assertFalse(PhoneScreenCaptureService.isSecondShare("", "desk-b"))
        assertFalse(PhoneScreenCaptureService.isSecondShare("desk-a", null))
    }

    @Test fun theReasonStringsTheDesktopMatchesOnAreStable() {
        // Wire values: the desktop maps these (remote_control.rs); changing one silently breaks its wording.
        assertEquals("busy", PhoneScreenCaptureService.REASON_BUSY)
        assertEquals("declined", ScreenControlPlugin.REASON_DECLINED)
        assertEquals("notifications_off", ScreenControlPlugin.REASON_NOTIFICATIONS_OFF)
    }
}
