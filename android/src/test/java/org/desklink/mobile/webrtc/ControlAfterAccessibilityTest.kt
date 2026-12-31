/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.webrtc

import android.app.Application
import androidx.test.core.app.ApplicationProvider
import io.mockk.every
import io.mockk.mockk
import org.desklink.mobile.Device
import org.desklink.mobile.NetworkPacket
import org.desklink.mobile.plugins.Plugin
import org.desklink.mobile.plugins.mousereceiver.MouseReceiverService
import org.desklink.mobile.protocol.desklinkv9.DeskLinkProtocol
import org.desklink.mobile.session.DeviceManager
import org.desklink.mobile.session.PairingState
import org.desklink.mobile.session.SessionBinding
import org.desklink.mobile.transport.SessionTransport
import org.desklink.mobile.webrtc.terminal.TerminalClient
import org.json.JSONObject
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner

/**
 * A holder (the phone whose screen is shared) that denied the viewer's control for want of Accessibility answers it as soon as
 * the service connects, with no second ask: the viewer wanted control with the share and must not be left view-only
 * ("it should already have control rights"). Driven through the real coordinator, the way the two apps meet.
 */
@RunWith(RobolectricTestRunner::class)
class ControlAfterAccessibilityTest {
    private val app = ApplicationProvider.getApplicationContext<Application>()
    private val attempt = "01234567-89ab-cdef-0123-456789abcdef"

    @After
    fun tearDown() {
        MouseReceiverService.instance = null
        ScreenExchange.Consent.clear()
    }

    private fun field(target: Any, name: String) = target.javaClass.getDeclaredField(name).apply { isAccessible = true }

    @Test
    fun `a viewer denied for Accessibility is granted when the service connects, and its input then passes`() = denyThenConnect(consent = true)

    @Test
    fun `a viewer never asked about (Accessibility off, no prompt possible) is told what is missing, then granted when it is turned on`() =
        denyThenConnect(consent = false)

    /** A share older than the ten minutes a yes is remembered came back after a dropped link as view only, with nobody asked. */
    @Test
    fun `a share controlled when the link drops is still allowed control, and one only watched is not`() {
        for (controlled in listOf(true, false)) {
            ScreenExchange.Consent.clear() // the yes has run out
            val device = mockk<Device>(relaxed = true)
            every { device.deviceId } returns "viewer-1"
            every { device.getPlugin(any<Class<Plugin>>()) } returns null
            val sessions = DeviceManager()
            sessions.register("viewer-1", mockk<SessionTransport>(relaxed = true), PairingState.PAIRED)
            val coordinator = WebRtcSessionCoordinator(app, device, sessions, terminal = mockk<TerminalClient>(relaxed = true), onStateChanged = { _, _ -> })
            val remote = field(coordinator, "remoteSession").get(coordinator) as WebRtcRemoteSessionController
            val id = remote.beginView(WebRtcScreenDirection.PHONE_TO_DESKTOP)
            remote.markScreenReady(WebRtcScreenDirection.PHONE_TO_DESKTOP)
            if (controlled) remote.grantPeerControl(id, WebRtcWireBinding.fromAttempt("holder", "viewer-1", attempt))
            val close = coordinator.javaClass.getDeclaredMethod("closeLocked", Boolean::class.java).apply { isAccessible = true }
            synchronized(field(coordinator, "lock").get(coordinator)) { close.invoke(coordinator, false) }
            assertEquals(if (controlled) true else null, ScreenExchange.Consent.control("viewer-1"))
        }
    }

    private fun denyThenConnect(consent: Boolean) {
        val device = mockk<Device>(relaxed = true)
        every { device.deviceId } returns "viewer-1"
        val sessions = DeviceManager()
        val binding = sessions.register("viewer-1", mockk<SessionTransport>(relaxed = true), PairingState.PAIRED).binding
        val coordinator = WebRtcSessionCoordinator(app, device, sessions, terminal = mockk<TerminalClient>(relaxed = true), onStateChanged = { _, _ -> })

        // Appended by the coordinator's thread while this one reads: a plain list threw ConcurrentModificationException on CI.
        val sent = java.util.concurrent.CopyOnWriteArrayList<JSONObject>()
        val transport = mockk<WebRtcTransport>(relaxed = true)
        every { transport.isReadyForPackets() } returns true
        every { transport.isCapturingScreen() } returns true
        every { transport.sendEnvelope(any(), any(), any(), any(), any()) } answers {
            sent += JSONObject(String(thirdArg<ByteArray>(), Charsets.UTF_8))
        }
        val wire = WebRtcWireBinding.fromAttempt("holder", "viewer-1", attempt)
        field(coordinator, "activeBinding").set(coordinator, binding)
        field(coordinator, "activeAttemptId").set(coordinator, attempt)
        field(coordinator, "activeWireBinding").set(coordinator, wire)
        field(coordinator, "transport").set(coordinator, transport)

        // The holder is sharing its screen to a viewer that asked for control with it, and the person said yes in the combined prompt.
        val remote = field(coordinator, "remoteSession").get(coordinator) as WebRtcRemoteSessionController
        val id = remote.beginView(WebRtcScreenDirection.PHONE_TO_DESKTOP)
        remote.markScreenReady(WebRtcScreenDirection.PHONE_TO_DESKTOP)
        if (consent) ScreenExchange.Consent.markControl("viewer-1", true)
        field(coordinator, "wantControlSession").set(coordinator, id)
        val push = coordinator.javaClass.getDeclaredMethod(
            "pushControlAnswerLocked", SessionBinding::class.java, String::class.java, WebRtcWireBinding::class.java, String::class.java,
        ).apply { isAccessible = true }
        MouseReceiverService.instance = null // Accessibility is off: the gate cannot switch it on either
        synchronized(field(coordinator, "lock").get(coordinator)) { push.invoke(coordinator, binding, attempt, wire, id) }

        assertEquals("view only for now", listOf("control-denied"), sent.map { it.getString("kind") })
        assertEquals("accessibility_off", sent.single().getString("reason"))
        assertEquals(WebRtcRemoteSessionState.VIEWING, remote.snapshot().state)

        // The service connects (the person turned it on, or it bound after the gate's wait): control is granted, unasked.
        MouseReceiverService.instance = mockk<MouseReceiverService>(relaxed = true)
        coordinator.onAccessibilityConnected()
        val deadline = System.currentTimeMillis() + 3_000
        // The state flips just before the granted envelope is sent, so wait for both.
        while ((remote.snapshot().state != WebRtcRemoteSessionState.CONTROLLING || sent.size < 2) && System.currentTimeMillis() < deadline) Thread.sleep(20)

        assertEquals(WebRtcRemoteSessionState.CONTROLLING, remote.snapshot().state)
        assertEquals(listOf("control-denied", "control-granted"), sent.map { it.getString("kind") })
        val leaseId = sent.last().getString("leaseId")
        val tap = NetworkPacket(DeskLinkProtocol.PACKET_TYPE_MOUSEPAD_REQUEST).apply {
            set("singleclick", true)
            set("x", 10)
            set("y", 10)
            set(WebRtcRemoteSessionController.REMOTE_SESSION_ID_FIELD, id)
            set(WebRtcRemoteSessionController.LEASE_ID_FIELD, leaseId)
            set(WebRtcRemoteSessionController.INPUT_SEQUENCE_FIELD, 1L)
        }
        remote.verifyInboundInput(tap, wire) // throws InboundNotAllowed when the holder would drop it
        assertTrue(remote.snapshot().hasControlLease)
    }

    @Test
    fun `a repeated request-control while control is held keeps the lease and the state`() {
        val viewerWire = WebRtcWireBinding.fromAttempt("viewer", "holder", attempt)
        val holderWire = WebRtcWireBinding.fromAttempt("holder", "viewer", attempt)
        val holder = WebRtcRemoteSessionController(neutralPeer = { true }) { "holder" }
        val viewer = WebRtcRemoteSessionController(neutralPeer = { true }) { "viewer" }
        val id = viewer.beginView(WebRtcScreenDirection.DESKTOP_TO_PHONE)
        holder.accept(WebRtcRemoteSessionControlMessage.fromJson(JSONObject(viewer.makeMessage(WebRtcRemoteSessionControlKind.REQUEST_VIEW, attempt, viewerWire, remoteSessionId = id).toJson().toString())), holderWire, attempt)
        holder.markScreenReady(WebRtcScreenDirection.PHONE_TO_DESKTOP)
        holder.grantPeerControl(id, holderWire)
        val first = holder.makeMessage(WebRtcRemoteSessionControlKind.CONTROL_GRANTED, attempt, holderWire, remoteSessionId = id).leaseId
        val again = viewer.makeMessage(WebRtcRemoteSessionControlKind.REQUEST_CONTROL, attempt, viewerWire, remoteSessionId = id)
        holder.accept(WebRtcRemoteSessionControlMessage.fromJson(JSONObject(again.toJson().toString())), holderWire, attempt)
        assertEquals(WebRtcRemoteSessionState.CONTROLLING, holder.snapshot().state)
        holder.grantPeerControl(id, holderWire)
        assertEquals(first, holder.makeMessage(WebRtcRemoteSessionControlKind.CONTROL_GRANTED, attempt, holderWire, remoteSessionId = id).leaseId)
    }
}
