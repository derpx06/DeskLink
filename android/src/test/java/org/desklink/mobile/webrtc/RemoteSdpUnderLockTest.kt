/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.webrtc

import android.app.Application
import android.preference.PreferenceManager
import androidx.test.core.app.ApplicationProvider
import io.mockk.every
import io.mockk.mockk
import org.desklink.mobile.Device
import org.desklink.mobile.session.DeviceManager
import org.desklink.mobile.session.PairingState
import org.desklink.mobile.transport.SessionTransport
import org.desklink.mobile.webrtc.terminal.TerminalClient
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import java.security.KeyPairGenerator
import java.security.cert.X509Certificate
import java.util.UUID

/**
 * A8: the desk's answer and ICE candidates were applied to the peer after the coordinator lock was let go, so a
 * concurrent close could dispose the peer first (a native use-after-free). Both are now applied under the lock, where a
 * closed peer is never the current one.
 */
@RunWith(RobolectricTestRunner::class)
class RemoteSdpUnderLockTest {
    @Test
    fun `the answer and ICE candidates reach the peer under the coordinator lock`() {
        val app = ApplicationProvider.getApplicationContext<Application>()
        PreferenceManager.getDefaultSharedPreferences(app).edit().putString("device_id_preference", "0000-phone").commit()
        val keys = KeyPairGenerator.getInstance("RSA").apply { initialize(2048) }.generateKeyPair()
        val certificate = mockk<X509Certificate>()
        every { certificate.publicKey } returns keys.public
        val device = mockk<Device>(relaxed = true)
        every { device.deviceId } returns "zzzz-desk"
        every { device.isPaired } returns true
        every { device.certificate } returns certificate
        val sessions = DeviceManager()
        val binding = sessions.register("zzzz-desk", mockk<SessionTransport>(relaxed = true), PairingState.PAIRED).binding
        val coordinator = WebRtcSessionCoordinator(app, device, sessions, terminal = mockk<TerminalClient>(relaxed = true), onStateChanged = { _, _ -> })
        val cls = WebRtcSessionCoordinator::class.java
        fun field(name: String) = cls.getDeclaredField(name).apply { isAccessible = true }
        val lock = field("lock").get(coordinator)!!
        val held = mutableListOf<Boolean>()
        val peer = mockk<WebRtcTransport>(relaxed = true)
        every { peer.setRemoteDescription(any(), any(), any()) } answers { held += Thread.holdsLock(lock) }
        every { peer.addIceCandidate(any()) } answers { held += Thread.holdsLock(lock) }
        synchronized(lock) {
            field("activeAttemptId").set(coordinator, "attempt-1")
            field("activeBinding").set(coordinator, binding)
            field("transport").set(coordinator, peer)
        }

        fun signed(type: SignalingMessageType, payload: JSONObject) = WebRtcSignalingMessage(
            signalingVersion = 1,
            requestId = UUID.randomUUID().toString(),
            sessionAttemptId = "attempt-1",
            fromDeviceId = "zzzz-desk",
            toDeviceId = "0000-phone",
            timestamp = System.currentTimeMillis(),
            messageType = type,
            payload = payload,
            signature = "",
        ).sign(keys.private).toNetworkPacket()

        coordinator.onControlPacket(signed(SignalingMessageType.ANSWER, JSONObject().put("sdp", "v=0")))
        coordinator.onControlPacket(signed(SignalingMessageType.ICE_CANDIDATE, JSONObject().put("candidate", "candidate:1").put("sdpMLineIndex", 0).put("sdpMid", "0")))
        assertEquals(listOf(true, true), held)
    }
}
