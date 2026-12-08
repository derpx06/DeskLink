/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.webrtc

import android.app.Application
import android.preference.PreferenceManager
import androidx.test.core.app.ApplicationProvider
import io.mockk.every
import io.mockk.mockk
import io.mockk.verify
import org.desklink.mobile.Device
import org.desklink.mobile.helpers.security.RsaHelper
import org.desklink.mobile.session.DeviceManager
import org.desklink.mobile.session.PairingState
import org.desklink.mobile.session.SessionBinding
import org.desklink.mobile.transport.SessionTransport
import org.desklink.mobile.webrtc.terminal.TerminalClient
import org.json.JSONObject
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner

/** A5: an offer, answer or ICE candidate from a replaced attempt is never sent to the desk. */
@RunWith(RobolectricTestRunner::class)
class StaleSignalTest {
    @Test
    fun `a callback from a replaced attempt sends nothing`() {
        val app = ApplicationProvider.getApplicationContext<Application>()
        PreferenceManager.getDefaultSharedPreferences(app).edit().putString("device_id_preference", "0000-phone").commit()
        RsaHelper.initialiseRsaKeys(app)
        val device = mockk<Device>(relaxed = true)
        every { device.deviceId } returns "zzzz-desk"
        every { device.hasBootstrapLink } returns true
        val sessions = DeviceManager()
        val binding = sessions.register("zzzz-desk", mockk<SessionTransport>(relaxed = true), PairingState.PAIRED).binding
        val coordinator = WebRtcSessionCoordinator(app, device, sessions, terminal = mockk<TerminalClient>(relaxed = true), onStateChanged = { _, _ -> })
        val cls = WebRtcSessionCoordinator::class.java
        fun field(name: String) = cls.getDeclaredField(name).apply { isAccessible = true }
        val lock = field("lock").get(coordinator)!!
        synchronized(lock) {
            field("activeAttemptId").set(coordinator, "attempt-new")
            field("activeBinding").set(coordinator, binding)
        }
        val signal = cls.getDeclaredMethod("onLocalSignal", SessionBinding::class.java, String::class.java, SignalingMessageType::class.java, JSONObject::class.java)
            .apply { isAccessible = true }

        signal.invoke(coordinator, binding, "attempt-old", SignalingMessageType.OFFER, JSONObject().put("sdp", "v=0"))
        signal.invoke(coordinator, binding, "attempt-old", SignalingMessageType.ANSWER, JSONObject().put("sdp", "v=0"))
        signal.invoke(coordinator, binding, "attempt-old", SignalingMessageType.ICE_CANDIDATE, JSONObject().put("candidate", "c"))
        verify(exactly = 0) { device.sendBootstrapPacket(any(), any()) }

        signal.invoke(coordinator, binding, "attempt-new", SignalingMessageType.ICE_CANDIDATE, JSONObject().put("candidate", "c").put("sdpMLineIndex", 0).put("sdpMid", "0"))
        verify(exactly = 1) { device.sendBootstrapPacket(any(), any()) }
    }
}
