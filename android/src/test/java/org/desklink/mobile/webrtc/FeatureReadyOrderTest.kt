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
import org.desklink.mobile.session.SessionBinding
import org.desklink.mobile.transport.SessionTransport
import org.desklink.mobile.webrtc.terminal.TerminalClient
import org.junit.Assert.assertFalse
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner

/**
 * A13: the handover finished only when the desk's feature-ready arrived after ours; ours held back for the channels and
 * sent later left it unfinished. And a message that failed the wire check still refreshed the peer's silence clock.
 */
@RunWith(RobolectricTestRunner::class)
class FeatureReadyOrderTest {
    private val app = ApplicationProvider.getApplicationContext<Application>()
    private val cls = WebRtcSessionCoordinator::class.java
    private fun field(name: String) = cls.getDeclaredField(name).apply { isAccessible = true }

    private companion object {
        const val ATTEMPT = "6f1c2a3b-4d5e-4f60-8a7b-9c0d1e2f3a4b"
    }

    private class Setup(val coordinator: WebRtcSessionCoordinator, val device: Device, val binding: SessionBinding, val lock: Any, val peer: WebRtcTransport)

    private fun setup(): Setup {
        PreferenceManager.getDefaultSharedPreferences(app).edit().putString("device_id_preference", "0000-phone").commit()
        val device = mockk<Device>(relaxed = true)
        every { device.deviceId } returns "zzzz-desk"
        val sessions = DeviceManager()
        val binding = sessions.register("zzzz-desk", mockk<SessionTransport>(relaxed = true), PairingState.PAIRED).binding
        val coordinator = WebRtcSessionCoordinator(app, device, sessions, terminal = mockk<TerminalClient>(relaxed = true), onStateChanged = { _, _ -> })
        val lock = field("lock").get(coordinator)!!
        val peer = mockk<WebRtcTransport>(relaxed = true)
        every { peer.requiredChannelsOpen() } returns true
        every { peer.isReadyForPackets() } returns false
        synchronized(lock) {
            field("activeAttemptId").set(coordinator, ATTEMPT)
            field("activeBinding").set(coordinator, binding)
            field("activeWireBinding").set(coordinator, WebRtcWireBinding.fromAttempt("0000-phone", "zzzz-desk", ATTEMPT))
            field("transport").set(coordinator, peer)
        }
        return Setup(coordinator, device, binding, lock, peer)
    }

    @Test
    fun `the desk's feature-ready first, ours after the channels open, finishes the handover`() {
        val s = setup()
        synchronized(s.lock) {
            val handover = field("handover").get(s.coordinator)!!
            handover.javaClass.getDeclaredField("remoteFeatureReadyReceived").apply { isAccessible = true }.setBoolean(handover, true)
            cls.getDeclaredMethod("sendFeatureReady", SessionBinding::class.java, String::class.java).apply { isAccessible = true }
                .invoke(s.coordinator, s.binding, ATTEMPT)
        }
        verify { s.device.setWebRtcTransport(s.peer) }
    }

    @Test
    fun `a message refused by the wire check is no sign of life`() {
        val s = setup()
        val stranger = WebRtcEnvelope.create(
            "someone-else", 1L, 1L, WebRtcChannel.LIVENESS, "desklink.raw.v1", ByteArray(1), System.currentTimeMillis(),
        )
        s.coordinator.onLivenessEnvelope(s.binding, stranger)
        val liveness = field("peerLiveness").get(s.coordinator) as PeerLiveness
        assertFalse(liveness.heardSince(1))
    }
}
