/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.webrtc

import org.desklink.mobile.NetworkPacket
import org.desklink.mobile.plugins.permissions.Grant
import org.desklink.mobile.protocol.desklinkv9.DeskLinkProtocol
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** Control comes with the share: the shared `control` block of screen_exchange.json, `wantControl` on the wire, and the lease chain. */
class ScreenControlWithShareTest {
    private val fx = JSONObject(javaClass.getResourceAsStream("/shared/screen_exchange.json")!!.bufferedReader().readText()).getJSONObject("control")
    private val attempt = "01234567-89ab-cdef-0123-456789abcdef"
    private val wireA = WebRtcWireBinding.fromAttempt("viewer", "holder", attempt)
    private val wireB = WebRtcWireBinding.fromAttempt("holder", "viewer", attempt)

    private fun viaWire(m: WebRtcRemoteSessionControlMessage) =
        WebRtcRemoteSessionControlMessage.fromJson(JSONObject(m.toJson().toString()))

    @Test
    fun `the decision table matches the fixture`() {
        val rows = fx.getJSONArray("decisions")
        for (i in 0 until rows.length()) {
            val r = rows.getJSONObject(i)
            val got = when (val d = ScreenExchange.controlDecision(r.getBoolean("wanted"), Grant.of(r.getString("grant"))!!, r.getBoolean("allowed"), r.getBoolean("supported"), r.getBoolean("hostCapable"))) {
                ScreenExchange.ControlDecision.None -> "none"
                ScreenExchange.ControlDecision.Grant -> "grant"
                is ScreenExchange.ControlDecision.Deny -> "deny:${d.reason}"
            }
            assertEquals(r.toString(), r.getString("result"), got)
        }
        assertTrue(rows.length() > 10)
    }

    @Test
    fun `the prompt table matches the fixture`() {
        val rows = fx.getJSONArray("prompts")
        for (i in 0 until rows.length()) {
            val r = rows.getJSONObject(i)
            val memory = when (r.getString("memory")) { "allowed" -> true; "denied" -> false; else -> null }
            val got = when (ScreenExchange.holderPrompt(Grant.of(r.getString("screen"))!!, Grant.of(r.getString("control"))!!, r.getBoolean("wanted"), r.getBoolean("hostCapable"), memory)) {
                ScreenExchange.HolderPrompt.DENY -> "deny"
                ScreenExchange.HolderPrompt.NONE -> "none"
                ScreenExchange.HolderPrompt.VIEW -> "view"
                ScreenExchange.HolderPrompt.VIEW_AND_CONTROL -> "view-and-control"
            }
            assertEquals(r.toString(), r.getString("prompt"), got)
        }
    }

    @Test
    fun `constants and reasons match the fixture`() {
        assertEquals(ScreenExchange.CONSENT_WINDOW_MS / 1000, fx.getLong("memorySeconds"))
        assertEquals(ScreenExchange.VIEWER_GRACE_SECONDS, fx.getLong("viewerGraceSeconds"))
        val reasons = fx.getJSONArray("reasons")
        assertEquals(setOf(ScreenExchange.REASON_ACCESSIBILITY_OFF, ScreenExchange.REASON_NOT_ALLOWED, ScreenExchange.REASON_NOT_SUPPORTED), (0 until reasons.length()).map { reasons.getString(it) }.toSet())
    }

    @Test
    fun `wantControl rides request-view, is absent otherwise, and an old message reads as false`() {
        val viewer = WebRtcRemoteSessionController(neutralPeer = { true }) { "viewer" }
        val id = viewer.beginView(WebRtcScreenDirection.DESKTOP_TO_PHONE)
        val plain = viewer.makeMessage(WebRtcRemoteSessionControlKind.REQUEST_VIEW, attempt, wireA, remoteSessionId = id)
        assertFalse(plain.toJson().has("wantControl"))
        val wanted = plain.copy(wantControl = true)
        val json = wanted.toJson()
        assertEquals(fx.getJSONObject("requestView").getBoolean("wantControl"), json.getBoolean("wantControl"))
        assertEquals("you", json.getString("screenOf"))
        assertEquals(true, viaWire(wanted).wantControl)
        assertNull(viaWire(plain).wantControl)
    }

    @Test
    fun `a holder's push after screen-ready makes the viewer Controlling with no request-control, and its input is accepted`() {
        val viewer = WebRtcRemoteSessionController(neutralPeer = { true }) { "viewer" }
        val holder = WebRtcRemoteSessionController(neutralPeer = { true }) { "holder" }
        val id = viewer.beginView(WebRtcScreenDirection.DESKTOP_TO_PHONE)
        viewer.wantControlWithView()
        assertTrue(holder.accept(viaWire(viewer.makeMessage(WebRtcRemoteSessionControlKind.REQUEST_VIEW, attempt, wireA, remoteSessionId = id).copy(wantControl = true)), wireB, attempt))
        assertTrue(viewer.accept(viaWire(holder.makeMessage(WebRtcRemoteSessionControlKind.VIEW_GRANTED, attempt, wireB, remoteSessionId = id)), wireA, attempt))
        assertTrue(viewer.accept(viaWire(holder.makeMessage(WebRtcRemoteSessionControlKind.SCREEN_READY, attempt, wireB, remoteSessionId = id, screenWidth = 1080, screenHeight = 2400)), wireA, attempt))
        // Meanwhile the viewer asks for nothing of its own.
        assertTrue(viewer.controlPendingPush())
        holder.markScreenReady(WebRtcScreenDirection.PHONE_TO_DESKTOP)
        holder.grantPeerControl(id, wireB)
        assertTrue(viewer.accept(viaWire(holder.makeMessage(WebRtcRemoteSessionControlKind.CONTROL_GRANTED, attempt, wireB, remoteSessionId = id)), wireA, attempt))
        assertEquals(WebRtcRemoteSessionState.CONTROLLING, viewer.snapshot().state)
        assertFalse(viewer.controlPendingPush())
        // The viewer's tap, as the transport prepares it, passes the holder's gate with the viewer's logical coordinates intact.
        val tap = NetworkPacket(DeskLinkProtocol.PACKET_TYPE_MOUSEPAD_REQUEST).apply { set("singleclick", true); set("x", 540); set("y", 1200) }
        val sent = viewer.prepareOutboundInput(tap, wireA.generation)
        holder.verifyInboundInput(sent, wireB)
        assertEquals(540, sent.getInt("x")); assertEquals(1200, sent.getInt("y"))
    }

    @Test
    fun `a denial ends the wait, and the grace ends it for an old holder that never answers`() {
        val viewer = WebRtcRemoteSessionController(neutralPeer = { true }) { "viewer" }
        val holder = WebRtcRemoteSessionController(neutralPeer = { true }) { "holder" }
        val id = viewer.beginView(WebRtcScreenDirection.DESKTOP_TO_PHONE)
        viewer.wantControlWithView()
        holder.accept(viaWire(viewer.makeMessage(WebRtcRemoteSessionControlKind.REQUEST_VIEW, attempt, wireA, remoteSessionId = id).copy(wantControl = true)), wireB, attempt)
        viewer.accept(viaWire(holder.makeMessage(WebRtcRemoteSessionControlKind.SCREEN_READY, attempt, wireB, remoteSessionId = id)), wireA, attempt)
        val now = System.currentTimeMillis()
        assertTrue(viewer.controlPendingPush(now))
        assertFalse("an old holder never answers", viewer.controlPendingPush(now + (ScreenExchange.VIEWER_GRACE_SECONDS + 1) * 1000))
        viewer.accept(viaWire(holder.makeMessage(WebRtcRemoteSessionControlKind.CONTROL_DENIED, attempt, wireB, remoteSessionId = id, reason = "not_allowed")), wireA, attempt)
        assertFalse(viewer.controlPendingPush(now))
        assertEquals(WebRtcRemoteSessionState.VIEWING, viewer.snapshot().state)
    }

    @Test
    fun `consent remembers the control answer for ten minutes and a denial wins until it ages out`() {
        ScreenExchange.Consent.clear()
        assertNull(ScreenExchange.Consent.control("p", 0))
        ScreenExchange.Consent.markControl("p", false, 0)
        assertEquals(false, ScreenExchange.Consent.control("p", 1000))
        assertNull(ScreenExchange.Consent.control("p", ScreenExchange.CONSENT_WINDOW_MS + 1))
        ScreenExchange.Consent.markControl("p", true, 0)
        assertEquals(true, ScreenExchange.Consent.control("p", 1000))
        ScreenExchange.Consent.clear()
    }
}
