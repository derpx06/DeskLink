/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.webrtc

import android.app.Application
import android.os.SystemClock
import android.preference.PreferenceManager
import androidx.test.core.app.ApplicationProvider
import io.mockk.every
import io.mockk.mockk
import org.desklink.mobile.Device
import org.desklink.mobile.session.DeviceManager
import org.desklink.mobile.session.PairingState
import org.desklink.mobile.session.SessionBinding
import org.desklink.mobile.transport.SessionTransport
import org.desklink.mobile.webrtc.terminal.TerminalClient
import org.junit.Assert.assertEquals
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner

/**
 * A2: a stalled attempt was replaced by the heartbeat outside the ladder (no rung claimed), so "unavailable" never showed;
 * and nothing rebuilt a negotiation that was answered but never reached feature-ready.
 */
@RunWith(RobolectricTestRunner::class)
class StallLadderTest {
    private val app = ApplicationProvider.getApplicationContext<Application>()
    private val cls = WebRtcSessionCoordinator::class.java
    private fun field(name: String) = cls.getDeclaredField(name).apply { isAccessible = true }

    private fun initiator(): Triple<WebRtcSessionCoordinator, SessionBinding, Any> {
        // The phone's id sorts below the desk's: the phone is the initiator.
        PreferenceManager.getDefaultSharedPreferences(app).edit().putString("device_id_preference", "0000-phone").commit()
        val device = mockk<Device>(relaxed = true)
        every { device.deviceId } returns "zzzz-desk"
        every { device.isPaired } returns true
        every { device.hasBootstrapLink } returns true
        every { device.relayLink } returns null
        val sessions = DeviceManager()
        val binding = sessions.register("zzzz-desk", mockk<SessionTransport>(relaxed = true), PairingState.PAIRED).binding
        val coordinator = WebRtcSessionCoordinator(app, device, sessions, terminal = mockk<TerminalClient>(relaxed = true), onStateChanged = { _, _ -> })
        val lock = field("lock").get(coordinator)!!
        synchronized(lock) {
            field("activeAttemptId").set(coordinator, "attempt-1")
            field("activeBinding").set(coordinator, binding)
            field("attemptStartedAt").setLong(coordinator, SystemClock.elapsedRealtime() - WebRtcSessionCoordinator.ATTEMPT_STALL_MS - 1)
        }
        return Triple(coordinator, binding, lock)
    }

    private fun rungs(coordinator: WebRtcSessionCoordinator) = (field("recovery").get(coordinator) as WebRtcRecoveryPolicy).attempts()

    @Test
    fun `a stalled attempt is replaced through the ladder`() {
        val (coordinator, _, _) = initiator()
        coordinator.onBootstrapReconnected(newLink = false)
        assertEquals("the stall claimed a rung", 1, rungs(coordinator))
    }

    @Test
    fun `an answered negotiation not feature-ready in time is rebuilt through the ladder`() {
        val (coordinator, binding, lock) = initiator()
        val arm = cls.getDeclaredMethod("armFeatureReadyWatchdogLocked", SessionBinding::class.java, String::class.java).apply { isAccessible = true }
        synchronized(lock) { arm.invoke(coordinator, binding, "attempt-1") }
        val deadline = System.currentTimeMillis() + 10_000 + 3_000
        while (System.currentTimeMillis() < deadline && rungs(coordinator) == 0) Thread.sleep(100)
        assertEquals(1, rungs(coordinator))
    }
}
