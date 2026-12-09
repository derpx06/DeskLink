/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.plugins.mousepad

import org.desklink.mobile.NetworkPacket
import org.junit.Assert.assertEquals
import org.junit.Test

class StickyModifiersTest {
    private val m = StickyModifiers()

    @Test fun aTapIsOneShotAndAQuickSecondTapLocks() {
        m.tap(Mod.CTRL, 0)
        assertEquals(Latch.ONCE, m[Mod.CTRL])
        m.tap(Mod.CTRL, 200)
        assertEquals(Latch.LOCKED, m[Mod.CTRL])
        m.tap(Mod.CTRL, 5_000)
        assertEquals(Latch.OFF, m[Mod.CTRL])
    }

    @Test fun aSlowSecondTapReleasesAndAHoldLocksThenReleases() {
        m.tap(Mod.ALT, 0)
        m.tap(Mod.ALT, 2_000)
        assertEquals(Latch.OFF, m[Mod.ALT])
        m.hold(Mod.ALT)
        assertEquals(Latch.LOCKED, m[Mod.ALT])
        m.hold(Mod.ALT)
        assertEquals(Latch.OFF, m[Mod.ALT])
    }

    @Test fun applyReleasesOneShotsButKeepsLocks() {
        m.tap(Mod.CTRL, 0)
        m.hold(Mod.SHIFT)
        val np = NetworkPacket("t")
        m.applyTo(np)
        assertEquals(true, np.getBoolean("ctrl", false))
        assertEquals(true, np.getBoolean("shift", false))
        assertEquals(Latch.OFF, m[Mod.CTRL])
        assertEquals(Latch.LOCKED, m[Mod.SHIFT])
    }
}
