/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.plugins.inputdevicesreceiver

import android.app.Application
import androidx.test.core.app.ApplicationProvider
import io.mockk.every
import io.mockk.mockk
import org.desklink.mobile.Device
import org.desklink.mobile.NetworkPacket
import org.desklink.mobile.protocol.desklinkv9.DeskLinkProtocol
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner

/** The glide switch off (or no accessibility service): an enter is handed back at once, and the desk is told `allowed: false`. */
@RunWith(RobolectricTestRunner::class)
class GlideAllowedTest {
    private val app = ApplicationProvider.getApplicationContext<Application>()
    private val sent = mutableListOf<NetworkPacket>()

    private fun plugin(): InputDevicesReceiverPlugin {
        val device = mockk<Device>(relaxed = true)
        every { device.deviceId } returns "desk-1"
        every { device.sendPacket(any()) } answers { sent += firstArg<NetworkPacket>() }
        return InputDevicesReceiverPlugin().also { it.setContext(app, device); it.onCreate() }
    }

    private fun enter(edge: Int = Glide.LEFT_EDGE) = NetworkPacket(DeskLinkProtocol.PACKET_TYPE_SHARE_INPUT_DEVICES_REQUEST).apply {
        this["exitEdge"] = edge
        this["deltax"] = 0.0
        this["deltay"] = 120.0
        this["edgeLength"] = 1080.0
    }

    @After
    fun clear() {
        Glide.end()
        Glide.setAllowed(app, "desk-1", false)
    }

    @Test
    fun withTheSwitchOffAnEnterIsHandedBackAtOnceAndNothingStartsAGlide() {
        Glide.setAllowed(app, "desk-1", false)
        val p = plugin()
        p.onPacketReceived(enter())
        val release = sent.single { it.has("releaseDeltax") }
        assertEquals(0, release.getInt("releaseDeltax", -1))
        assertEquals(120, release.getInt("releaseDeltay", -1))
        assertFalse("never a glide", Glide.isGliding("desk-1"))
        assertNull(Glide.activeDesk)
        val state = sent.last { it.has("allowed") }
        assertEquals(false, state.getBoolean("allowed", true))
        assertFalse("the report is not a release", state.has("releaseDeltax"))
        assertEquals(DeskLinkProtocol.PACKET_TYPE_SHARE_INPUT_DEVICES, state.type)
    }

    @Test
    fun theStateIsReportedOnFeatureReadyAndIsFalseWithoutTheServiceEvenWithTheSwitchOn() {
        Glide.setAllowed(app, "desk-1", true)
        val p = plugin()
        p.onFeatureReady()
        assertEquals("the accessibility service is not running here", false, sent.single().getBoolean("allowed", true))
        assertFalse(p.glideAllowed())
        assertTrue(Glide.allowed(app, "desk-1"))
        // And it says why, so the desk does not offer Allow for a switch that is already on.
        assertEquals(InputDevicesReceiverPlugin.REASON_ACCESSIBILITY, sent.single().getString("reason"))
    }

    @Test
    fun theReportFollowsTheServiceComingUpAndAnAppRestartReportsOnFeatureReady() {
        Glide.setAllowed(app, "desk-1", true)
        val p = plugin()
        p.reportAllowed()
        assertEquals(false, sent.last().getBoolean("allowed", true))
        assertEquals(InputDevicesReceiverPlugin.REASON_ACCESSIBILITY, sent.last().getString("reason"))
        // The service binds: the next report (MouseReceiverService sends it on create and on connect) is allowed.
        val service = org.robolectric.Robolectric.setupService(org.desklink.mobile.plugins.mousereceiver.MouseReceiverService::class.java)
        try {
            sent.clear()
            p.onFeatureReady() // a restarted app reports as soon as its link is feature-ready
            assertEquals(true, sent.single().getBoolean("allowed", false))
            assertFalse(sent.single().has("reason"))
        } finally {
            service.onDestroy()
        }
    }

    @Test
    fun notNowWithTheServiceOffStillSaysAccessibilityNotDeclined() {
        Glide.setAllowed(app, "desk-1", true)
        val p = plugin()
        p.reportDeclined()
        assertEquals(InputDevicesReceiverPlugin.REASON_ACCESSIBILITY, sent.single().getString("reason"))
    }

    @Test
    fun withTheSwitchOffThereIsNoAccessibilityReason() {
        Glide.setAllowed(app, "desk-1", false)
        val p = plugin()
        p.onFeatureReady()
        assertFalse(sent.single().has("reason"))
    }

    @Test
    fun anEnterRefusedAgainAndAgainIsRateLimited() {
        Glide.setAllowed(app, "desk-1", false)
        val p = plugin()
        repeat(200) { p.onPacketReceived(enter()) }
        assertTrue("one hand-back per allowed enter, not 200: ${sent.count { it.has("releaseDeltax") }}", sent.count { it.has("releaseDeltax") } <= Glide.MAX_ENTERS_PER_SECOND)
    }

    @Test
    fun anAcceptedEnterIsAnsweredOnceWithEnteredBeforeAnyHandBackAndARefusedOneNever() {
        Glide.setAllowed(app, "desk-1", true)
        // The accessibility service is what makes an enter acceptable; a stand-in instance for the test.
        val service = org.robolectric.Robolectric.setupService(org.desklink.mobile.plugins.mousereceiver.MouseReceiverService::class.java)
        try {
            val p = plugin()
            p.onPacketReceived(enter())
            val accepts = sent.filter { it.getBoolean("entered", false) }
            assertEquals(1, accepts.size)
            assertEquals(true, accepts.single().getBoolean("allowed", false))
            assertFalse("not a release", accepts.single().has("releaseDeltax"))
            assertEquals("the accept is the first thing sent", accepts.single(), sent.first())
            assertEquals("Glide is on", "desk-1", Glide.activeDesk)
            // A hand-back, when it comes, comes after.
            p.stop(release = true)
            assertTrue(sent.indexOf(accepts.single()) < sent.indexOfFirst { it.has("releaseDeltax") })
        } finally {
            service.onDestroy()
        }
    }

    @Test
    fun aRefusedEnterNeverSendsAnAccept() {
        Glide.setAllowed(app, "desk-1", false)
        val p = plugin()
        p.onPacketReceived(enter())
        assertTrue(sent.none { it.getBoolean("entered", false) })
    }

    private fun keyguard(locked: Boolean) =
        org.robolectric.Shadows.shadowOf(app.getSystemService(android.app.KeyguardManager::class.java)).setKeyguardLocked(locked)

    @Test
    fun aLockedPhoneRefusesAnEnterAndSaysItIsLocked() {
        Glide.setAllowed(app, "desk-1", true)
        val service = org.robolectric.Robolectric.setupService(org.desklink.mobile.plugins.mousereceiver.MouseReceiverService::class.java)
        try {
            keyguard(true)
            val p = plugin()
            p.onPacketReceived(enter())
            assertNull("no glide over the lock screen", Glide.activeDesk)
            assertTrue(sent.any { it.has("releaseDeltax") })
            val state = sent.last { it.has("allowed") }
            assertEquals(false, state.getBoolean("allowed", true))
            assertEquals("locked", state.getString("reason", ""))
            // Unlocked: allowed again, and no reason.
            keyguard(false)
            sent.clear()
            p.reportAllowed()
            assertEquals(true, sent.single().getBoolean("allowed", false))
            assertFalse(sent.single().has("reason"))
        } finally {
            keyguard(false)
            service.onDestroy()
        }
    }

    @Test
    fun aPhoneThatLocksMidGlideGivesThePointerBack() {
        Glide.setAllowed(app, "desk-1", true)
        val service = org.robolectric.Robolectric.setupService(org.desklink.mobile.plugins.mousereceiver.MouseReceiverService::class.java)
        try {
            val p = plugin()
            p.onPacketReceived(enter())
            assertEquals("desk-1", Glide.activeDesk)
            keyguard(true)
            sent.clear()
            p.onPacketReceived(NetworkPacket(DeskLinkProtocol.PACKET_TYPE_MOUSEPAD_REQUEST).apply { this["dx"] = 1.0; this["dy"] = 0.0 })
            assertNull("the glide ended", Glide.activeDesk)
            assertTrue("the desk got its pointer back", sent.any { it.has("releaseDeltax") })
            assertEquals("locked", sent.last { it.has("allowed") }.getString("reason", ""))
        } finally {
            keyguard(false)
            service.onDestroy()
        }
    }
}
