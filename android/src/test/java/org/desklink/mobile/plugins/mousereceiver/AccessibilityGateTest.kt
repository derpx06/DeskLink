/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.plugins.mousereceiver

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner

/** The accessibility service sits in Android's enabled list only while something uses it. */
@RunWith(RobolectricTestRunner::class)
class AccessibilityGateTest {
    private val ours = "org.desklink.mobile/org.desklink.mobile.plugins.mousereceiver.MouseReceiverService"
    private val other = "com.example.reader/com.example.reader.Svc"

    @Test fun addingKeepsOthersAndNeverDuplicates() {
        assertEquals(ours, AccessibilityGate.withService(null, ours))
        assertEquals(ours, AccessibilityGate.withService("", ours))
        assertEquals("$other:$ours", AccessibilityGate.withService(other, ours))
        assertEquals("$other:$ours", AccessibilityGate.withService("$other:$ours", ours))
    }

    @Test fun removingTakesOnlyOurEntry() {
        assertEquals(other, AccessibilityGate.withoutService("$ours:$other", ours))
        assertEquals("", AccessibilityGate.withoutService(ours, ours))
        assertEquals(other, AccessibilityGate.withoutService(other, ours))
        // the short form of the same component goes too
        assertEquals(other, AccessibilityGate.withoutService("org.desklink.mobile/.plugins.mousereceiver.MouseReceiverService:$other", ours))
    }

    @Test fun theEnabledFlagStaysOnWhileOthersRemain() {
        assertEquals(1, AccessibilityGate.enabledFlag(other))
        assertEquals(0, AccessibilityGate.enabledFlag(""))
    }

    @Test fun managedNeedsPermissionConsentAndTheSetting() {
        assertTrue(AccessibilityGate.managed(true, true, true))
        assertFalse(AccessibilityGate.managed(false, true, true))
        assertFalse(AccessibilityGate.managed(true, false, true))
        assertFalse(AccessibilityGate.managed(true, true, false))
    }

    @Test fun idleTurnsOffAfterSixtySecondsAndNeverWhileBusy() {
        var now = 0L
        val idle = AccessibilityGate.Idle({ now })
        now = 59_999; assertFalse(idle.shouldTurnOff(busy = false))
        now = 60_000; assertTrue(idle.shouldTurnOff(busy = false))
        // a control session or Glide in use restarts the clock and is never cut off
        now = 500_000; assertFalse(idle.shouldTurnOff(busy = true))
        now = 559_999; assertFalse(idle.shouldTurnOff(busy = false))
        now = 560_000; assertTrue(idle.shouldTurnOff(busy = false))
        idle.touch(); assertFalse(idle.shouldTurnOff(busy = false))
    }

    private class Fake(var list: String?) {
        val log = mutableListOf<String>()
        var refuse = false
        val toggler = AccessibilityGate.Toggler(
            "org.desklink.mobile/org.desklink.mobile.plugins.mousereceiver.MouseReceiverService",
            read = { list },
            write = { l, e -> if (refuse) throw SecurityException("no"); log += "write:$l:$e"; list = l },
            beforeOff = { log += "markSwitchedOff" },
        )
    }

    @Test fun switchingOffMarksItOursBeforeTheSettingChanges() {
        val f = Fake("$ours:$other")
        assertTrue(f.toggler.off())
        assertEquals(listOf("markSwitchedOff", "write:$other:1"), f.log)
        val g = Fake(ours)
        g.toggler.off()
        assertEquals(listOf("markSwitchedOff", "write::0"), g.log)
    }

    @Test fun switchingOnAddsOursAndSetsTheFlagAndIsIdempotent() {
        val f = Fake(other)
        assertTrue(f.toggler.on())
        assertTrue(f.toggler.on())
        assertEquals(listOf("write:$other:$ours:1"), f.log)
    }

    @Test fun aListedServiceThatDoesNotRunIsTakenOutAndPutBack() {
        val f = Fake("$ours:$other")
        assertTrue(f.toggler.rebind { f.log += "pause:${f.list}" })
        // Both writes are real changes (one unchanged list is no reason for Android to bind), others stay, and it is not a switch-off.
        assertEquals(listOf("write:$other:1", "pause:$other", "write:$other:$ours:1"), f.log)
    }

    @Test fun offWhenNotListedChangesNothingAndMarksNothing() {
        val f = Fake(other)
        assertTrue(f.toggler.off())
        assertTrue(f.log.isEmpty())
    }

    @Test fun aRefusedWriteIsReportedNotThrown() {
        val f = Fake(null).also { it.refuse = true }
        assertFalse(f.toggler.on())
        val g = Fake(ours).also { it.refuse = true }
        assertFalse(g.toggler.off())
    }
}
