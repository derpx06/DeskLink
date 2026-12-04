/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.webrtc

import android.app.Application
import androidx.test.core.app.ApplicationProvider
import io.mockk.every
import io.mockk.mockk
import org.desklink.mobile.Device
import org.desklink.mobile.DeviceType
import org.desklink.mobile.plugins.screen.ScreenControlPlugin
import org.desklink.mobile.session.DeviceManager
import org.desklink.mobile.session.PairingState
import org.desklink.mobile.session.SessionBinding
import org.desklink.mobile.transport.SessionTransport
import org.desklink.mobile.webrtc.terminal.TerminalClient
import org.json.JSONObject
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner

/**
 * The desk asks for this phone's screen again while the phone is still sharing it (its Try again, a second View phone):
 * the capture is live, so the new session is ready at once. The phone used to answer `view-granted` and then nothing:
 * the plugin saw the capture running and did not prompt, and nobody said `screen-ready` for the new id, so the desk
 * waited on a black window until it gave up.
 */
@RunWith(RobolectricTestRunner::class)
class AskWhileSharingTest {
    private val app = ApplicationProvider.getApplicationContext<Application>()
    private val attempt = "01234567-89ab-cdef-0123-456789abcdef"

    @After
    fun tearDown() = ScreenExchange.Consent.clear()

    private fun field(target: Any, name: String) = target.javaClass.getDeclaredField(name).apply { isAccessible = true }

    @Test
    fun `a new ask while the capture runs is answered with screen-ready for the new session`() {
        val device = mockk<Device>(relaxed = true)
        every { device.deviceId } returns "desk-1"
        every { device.deviceType } returns DeviceType.LAPTOP
        every { device.getPlugin(ScreenControlPlugin::class.java) } returns null
        val sessions = DeviceManager()
        val binding = sessions.register("desk-1", mockk<SessionTransport>(relaxed = true), PairingState.PAIRED).binding
        val coordinator = WebRtcSessionCoordinator(app, device, sessions, terminal = mockk<TerminalClient>(relaxed = true), onStateChanged = { _, _ -> })

        val sent = java.util.concurrent.CopyOnWriteArrayList<JSONObject>()
        val transport = mockk<WebRtcTransport>(relaxed = true)
        every { transport.isReadyForPackets() } returns true
        every { transport.isCapturingScreen() } returns true
        every { transport.sendEnvelope(any(), any(), any(), any(), any()) } answers {
            sent += JSONObject(String(thirdArg<ByteArray>(), Charsets.UTF_8))
        }
        val wire = WebRtcWireBinding.fromAttempt("phone", "desk-1", attempt)
        field(coordinator, "activeBinding").set(coordinator, binding)
        field(coordinator, "activeAttemptId").set(coordinator, attempt)
        field(coordinator, "activeWireBinding").set(coordinator, wire)
        field(coordinator, "transport").set(coordinator, transport)

        // The phone's screen is shared to the desk under a first session.
        val remote = field(coordinator, "remoteSession").get(coordinator) as WebRtcRemoteSessionController
        remote.beginView(WebRtcScreenDirection.PHONE_TO_DESKTOP)
        remote.markScreenReady(WebRtcScreenDirection.PHONE_TO_DESKTOP)

        // The desk asks again, under a new id, with no release in between.
        val desk = WebRtcRemoteSessionController(neutralPeer = { false }) { "desk-1" }
        val deskWire = WebRtcWireBinding.fromAttempt("desk-1", "phone", attempt)
        val again = desk.beginView(WebRtcScreenDirection.PHONE_TO_DESKTOP)
        val request = desk.makeMessage(WebRtcRemoteSessionControlKind.REQUEST_VIEW, attempt, deskWire, remoteSessionId = again)
        val envelope = WebRtcEnvelope.create(
            "desk-1", wire.sessionId, wire.generation, WebRtcChannel.CONTROL,
            WebRtcRemoteSessionControlMessage.MESSAGE_TYPE, request.toJson().toString().toByteArray(Charsets.UTF_8), System.currentTimeMillis(),
        )
        coordinator.javaClass.getDeclaredMethod("handleRemoteSessionMessage", SessionBinding::class.java, String::class.java, WebRtcEnvelope::class.java)
            .apply { isAccessible = true }
            .invoke(coordinator, binding, attempt, envelope)

        assertEquals(listOf("view-granted", "screen-ready"), sent.map { it.getString("kind") })
        assertEquals(again, sent.last().getString("remoteSessionId"))
        assertEquals(WebRtcRemoteSessionState.VIEWING, remote.snapshot().state)
    }
}
