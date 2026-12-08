/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.webrtc

import android.app.Application
import android.preference.PreferenceManager
import androidx.test.core.app.ApplicationProvider
import io.mockk.every
import io.mockk.mockk
import io.mockk.verify
import org.desklink.mobile.Device
import org.desklink.mobile.session.DeviceManager
import org.desklink.mobile.session.PairingState
import org.desklink.mobile.transport.SessionTransport
import org.desklink.mobile.webrtc.WebRtcSessionCoordinator.Companion.negotiationInFlight
import org.desklink.mobile.webrtc.terminal.TerminalClient
import org.junit.Assert.assertFalse
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner

/**
 * A1: an answering phone whose peer failed released its recovery claim but left `recoveryInProgress` set, so
 * `negotiationInFlight` stayed true with no attempt and the heartbeat never asked the desk to offer again.
 */
@RunWith(RobolectricTestRunner::class)
class ResponderRecoveryTest {
    @Test
    fun `a responder clears the recovery flag once its failed attempt is gone`() {
        val app = ApplicationProvider.getApplicationContext<Application>()
        // The phone's id sorts above the desk's: the desk is the initiator, the phone answers.
        PreferenceManager.getDefaultSharedPreferences(app).edit().putString("device_id_preference", "zzzz-phone").commit()
        val device = mockk<Device>(relaxed = true)
        every { device.deviceId } returns "aaaa-desk"
        every { device.hasBootstrapLink } returns true
        every { device.getPlugin(org.desklink.mobile.plugins.screen.ScreenControlPlugin::class.java) } returns null
        val sessions = DeviceManager()
        val binding = sessions.register("aaaa-desk", mockk<SessionTransport>(relaxed = true), PairingState.PAIRED).binding
        val coordinator = WebRtcSessionCoordinator(app, device, sessions, terminal = mockk<TerminalClient>(relaxed = true), onStateChanged = { _, _ -> })
        val cls = WebRtcSessionCoordinator::class.java
        fun field(name: String) = cls.getDeclaredField(name).apply { isAccessible = true }
        val lock = field("lock").get(coordinator)!!
        synchronized(lock) {
            field("activeAttemptId").set(coordinator, "attempt-1")
            field("activeBinding").set(coordinator, binding)
        }
        cls.getDeclaredMethod("scheduleRecovery", binding.javaClass, String::class.java, String::class.java, Boolean::class.javaPrimitiveType)
            .apply { isAccessible = true }
            .invoke(coordinator, binding, "attempt-1", "ICE failed", false)

        val flag = field("recoveryInProgress")
        val deadline = System.currentTimeMillis() + 5_000
        while (System.currentTimeMillis() < deadline && synchronized(lock) { flag.getBoolean(coordinator) }) Thread.sleep(20)
        val inFlight = synchronized(lock) { negotiationInFlight(flag.getBoolean(coordinator), field("activeAttemptId").get(coordinator) != null, 0) }
        assertFalse("the heartbeat must be free to ask the desk to offer", inFlight)
        verify { device.setWebRtcRecoveryPending(false) }
    }
}
