/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.webrtc

import org.desklink.mobile.plugins.audio.AudioSessions
import org.desklink.mobile.plugins.permissions.Grant
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * Two controllers wired through their JSON, as a phone and a phone (and a tablet and a phone: the same code, both peers are
 * "neutral") would be: request, grant, screen-ready, decline, timeouts, stop, control grant and deny, one session per pair.
 */
class ScreenExchangeSessionsTest {
    private val attempt = "01234567-89ab-cdef-0123-456789abcdef"
    private val wireA = WebRtcWireBinding.fromAttempt("viewer", "holder", attempt)
    private val wireB = WebRtcWireBinding.fromAttempt("holder", "viewer", attempt)

    private class Pair2(neutral: Boolean) {
        val viewer = WebRtcRemoteSessionController(neutralPeer = { neutral }) { "viewer" }
        val holder = WebRtcRemoteSessionController(neutralPeer = { neutral }) { "holder" }
    }

    private val attemptId get() = attempt

    private fun viaWire(m: WebRtcRemoteSessionControlMessage) =
        WebRtcRemoteSessionControlMessage.fromJson(JSONObject(m.toJson().toString()))

    private fun toHolder(p: Pair2, kind: WebRtcRemoteSessionControlKind, id: String, reason: String? = null) =
        p.holder.accept(viaWire(p.viewer.makeMessage(kind, attemptId, wireA, remoteSessionId = id, reason = reason)), wireB, attemptId)

    private fun toViewer(p: Pair2, kind: WebRtcRemoteSessionControlKind, id: String, reason: String? = null, w: Int? = null, h: Int? = null) =
        p.viewer.accept(viaWire(p.holder.makeMessage(kind, attemptId, wireB, remoteSessionId = id, reason = reason, screenWidth = w, screenHeight = h)), wireA, attemptId)

    private fun requested(p: Pair2): String {
        val id = p.viewer.beginView(WebRtcScreenDirection.DESKTOP_TO_PHONE)
        assertEquals(ScreenViewerState.Requesting, p.viewer.snapshot().viewer)
        assertTrue(toHolder(p, WebRtcRemoteSessionControlKind.REQUEST_VIEW, id))
        // The holder reads the same request as "my screen is the video".
        assertEquals(WebRtcScreenDirection.PHONE_TO_DESKTOP, p.holder.snapshot().direction)
        return id
    }

    @Test
    fun `request, approval, screen-ready and stop reach Live then Stopped`() {
        val p = Pair2(true)
        val id = requested(p)
        toViewer(p, WebRtcRemoteSessionControlKind.VIEW_GRANTED, id)
        assertEquals(ScreenViewerState.WaitingForApproval, p.viewer.snapshot().viewer)
        toViewer(p, WebRtcRemoteSessionControlKind.SCREEN_READY, id, w = 1080, h = 2400)
        assertEquals(ScreenViewerState.Live, p.viewer.snapshot().viewer)
        assertEquals(1080, p.viewer.snapshot().screenWidth)
        toViewer(p, WebRtcRemoteSessionControlKind.SCREEN_STOPPED, id)
        assertEquals(ScreenViewerState.Stopped, p.viewer.snapshot().viewer)
        assertNull(p.viewer.snapshot().remoteSessionId)
    }

    @Test
    fun `a share the holder's Android ended is Stopped with the reason, and unknown reasons carry through`() {
        for (reason in listOf("device_locked", "system", "user", "brand_new_code", null)) {
            val p = Pair2(true)
            val id = requested(p)
            toViewer(p, WebRtcRemoteSessionControlKind.VIEW_GRANTED, id)
            toViewer(p, WebRtcRemoteSessionControlKind.SCREEN_READY, id, w = 1080, h = 2400)
            toViewer(p, WebRtcRemoteSessionControlKind.SCREEN_STOPPED, id, reason = reason)
            assertEquals(ScreenViewerState.Stopped, p.viewer.snapshot().viewer)
            assertEquals(reason, p.viewer.snapshot().viewerReason)
        }
    }

    @Test
    fun `the old pause-locked no longer leaves a viewer Live, and a new request starts clean`() {
        val p = Pair2(true)
        val id = requested(p)
        toViewer(p, WebRtcRemoteSessionControlKind.VIEW_GRANTED, id)
        toViewer(p, WebRtcRemoteSessionControlKind.SCREEN_READY, id, w = 1, h = 1)
        toViewer(p, WebRtcRemoteSessionControlKind.SCREEN_STOPPED, id, reason = "device_locked")
        p.viewer.beginView(WebRtcScreenDirection.DESKTOP_TO_PHONE)
        assertEquals(ScreenViewerState.Requesting, p.viewer.snapshot().viewer)
        assertNull(p.viewer.snapshot().viewerReason)
    }

    @Test
    fun `the holder saying no is Declined, from asking and from waiting`() {
        val p = Pair2(true)
        val id = requested(p)
        toViewer(p, WebRtcRemoteSessionControlKind.VIEW_DENIED, id, reason = "not_allowed")
        assertEquals(ScreenViewerState.Declined, p.viewer.snapshot().viewer)

        val q = Pair2(true)
        val id2 = requested(q)
        toViewer(q, WebRtcRemoteSessionControlKind.VIEW_GRANTED, id2)
        toViewer(q, WebRtcRemoteSessionControlKind.VIEW_DENIED, id2, reason = "declined")
        assertEquals(ScreenViewerState.Declined, q.viewer.snapshot().viewer)
    }

    @Test
    fun `silence times out in Requesting and in WaitingForApproval, and only for that session`() {
        val p = Pair2(true)
        val id = requested(p)
        assertFalse("a stale timer for another id", p.viewer.viewRequestTimedOut("other"))
        assertTrue(p.viewer.viewRequestTimedOut(id))
        assertEquals(ScreenViewerState.TimedOut, p.viewer.snapshot().viewer)

        val q = Pair2(true)
        val id2 = requested(q)
        assertFalse("not waiting yet", q.viewer.grantedTimedOut(id2))
        toViewer(q, WebRtcRemoteSessionControlKind.VIEW_GRANTED, id2)
        assertFalse("the request timer has no business once approved", q.viewer.viewRequestTimedOut(id2))
    }

    @Test
    fun `approved but no screen-ready within the window ends TimedOut`() {
        val p = Pair2(true)
        val id = requested(p)
        toViewer(p, WebRtcRemoteSessionControlKind.VIEW_GRANTED, id)
        assertTrue(p.viewer.grantedTimedOut(id))
        assertEquals(ScreenViewerState.TimedOut, p.viewer.snapshot().viewer)
        // A late screen-ready for the ended session changes nothing.
        assertFalse(runCatching { toViewer(p, WebRtcRemoteSessionControlKind.SCREEN_READY, id) }.getOrDefault(false))
        assertEquals(ScreenViewerState.TimedOut, p.viewer.snapshot().viewer)
    }

    @Test
    fun `the viewer stopping ends it and the holder hears the release`() {
        val p = Pair2(true)
        val id = requested(p)
        toViewer(p, WebRtcRemoteSessionControlKind.VIEW_GRANTED, id)
        toViewer(p, WebRtcRemoteSessionControlKind.SCREEN_READY, id)
        p.viewer.stop()
        assertEquals(ScreenViewerState.Stopped, p.viewer.snapshot().viewer)
        assertNotNull(p.holder.snapshot().remoteSessionId)
        toHolder(p, WebRtcRemoteSessionControlKind.RELEASE, id)
        assertNull(p.holder.snapshot().remoteSessionId)
    }

    @Test
    fun `control is granted over the live view and a denial keeps the view`() {
        val p = Pair2(true)
        val id = requested(p)
        toViewer(p, WebRtcRemoteSessionControlKind.VIEW_GRANTED, id)
        toViewer(p, WebRtcRemoteSessionControlKind.SCREEN_READY, id)
        assertNotNull(p.viewer.requestControl())
        toHolder(p, WebRtcRemoteSessionControlKind.REQUEST_CONTROL, id)
        // Deny: the holder's accessibility is off (the neutral blocked reason).
        toViewer(p, WebRtcRemoteSessionControlKind.CONTROL_DENIED, id, reason = "accessibility_off")
        assertEquals(WebRtcRemoteSessionState.VIEWING, p.viewer.snapshot().state)
        assertEquals(ScreenViewerState.Live, p.viewer.snapshot().viewer)
        // Grant.
        p.viewer.requestControl()
        toHolder(p, WebRtcRemoteSessionControlKind.REQUEST_CONTROL, id)
        p.holder.grantPeerControl(id, wireB)
        val granted = viaWire(p.holder.makeMessage(WebRtcRemoteSessionControlKind.CONTROL_GRANTED, attemptId, wireB, remoteSessionId = id))
        assertTrue(p.viewer.accept(granted, wireA, attemptId))
        assertEquals(WebRtcRemoteSessionState.CONTROLLING, p.viewer.snapshot().state)
    }

    @Test
    fun `an offer from a phone changes nothing, from a desktop it is still refused`() {
        val p = Pair2(true)
        val offer = viaWire(p.holder.apply { beginOffer() }.makeMessage(WebRtcRemoteSessionControlKind.OFFER_VIEW, attemptId, wireB))
        assertTrue(offer.neutral)
        assertEquals(WebRtcScreenDirection.DESKTOP_TO_PHONE, offer.direction) // seen from the receiver: the sender's screen
        assertTrue(p.viewer.accept(offer, wireA, attemptId))
        assertNull(p.viewer.snapshot().remoteSessionId)

        val d = Pair2(false)
        val old = viaWire(d.holder.apply { beginOffer() }.makeMessage(WebRtcRemoteSessionControlKind.OFFER_VIEW, attemptId, wireB))
        assertFalse(old.neutral)
        assertTrue(runCatching { d.viewer.accept(old, wireA, attemptId) }.isFailure)
    }

    @Test
    fun `a desktop peer keeps the old direction names on the wire`() {
        val d = Pair2(false)
        val id = d.viewer.beginView(WebRtcScreenDirection.DESKTOP_TO_PHONE)
        val json = d.viewer.makeMessage(WebRtcRemoteSessionControlKind.REQUEST_VIEW, attemptId, wireA, remoteSessionId = id).toJson()
        assertEquals("desktop-to-phone", json.getString("direction"))
        assertFalse(json.has("screenOf"))
        val n = Pair2(true)
        val nid = n.viewer.beginView(WebRtcScreenDirection.DESKTOP_TO_PHONE)
        val nj = n.viewer.makeMessage(WebRtcRemoteSessionControlKind.REQUEST_VIEW, attemptId, wireA, remoteSessionId = nid).toJson()
        assertEquals("you", nj.getString("screenOf"))
        assertFalse(nj.has("direction"))
    }

    @Test
    fun `one video session per pair either way, a repeat the same way replaces`() {
        val p = Pair2(true)
        val id = requested(p)
        val snap = p.holder.snapshot() // holder is being viewed
        // The holder's own request to view the viewer, in the other direction, is busy.
        assertTrue(ScreenExchange.busy(true, snap, "other", WebRtcScreenDirection.DESKTOP_TO_PHONE))
        // A repeat of the same request, or the same direction, is not.
        assertFalse(ScreenExchange.busy(true, snap, id, WebRtcScreenDirection.PHONE_TO_DESKTOP))
        assertFalse(ScreenExchange.busy(true, snap, "other", WebRtcScreenDirection.PHONE_TO_DESKTOP))
        // A desktop peer keeps its old behaviour.
        assertFalse(ScreenExchange.busy(false, snap, "other", WebRtcScreenDirection.DESKTOP_TO_PHONE))
    }

    @Test
    fun `the holder's screen grant decides who is asked`() {
        assertEquals(ScreenExchange.HolderAnswer.DENY, ScreenExchange.holderAnswer(Grant.OFF))
        assertEquals(ScreenExchange.HolderAnswer.ASK_PERSON, ScreenExchange.holderAnswer(Grant.ASK))
        assertEquals(ScreenExchange.HolderAnswer.SKIP_OWN_PROMPT, ScreenExchange.holderAnswer(Grant.ON))
    }

    // ---- sound travels with the share, once ------------------------------------------------------------

    @Test
    fun `sound directions map both ways and the old names pass through`() {
        // The viewer hears: its request says "you" (the recipient's sound); the holder reads it as "I send".
        assertEquals("you", ScreenExchange.audioWire(WebRtcRemoteSessionControlMessage.DESK_TO_PHONE))
        assertEquals(WebRtcRemoteSessionControlMessage.PHONE_TO_DESK, ScreenExchange.audioLocal("you"))
        // The holder's audio-ready says "me"; the viewer reads it as "I hear".
        assertEquals("me", ScreenExchange.audioWire(WebRtcRemoteSessionControlMessage.PHONE_TO_DESK))
        assertEquals(WebRtcRemoteSessionControlMessage.DESK_TO_PHONE, ScreenExchange.audioLocal("me"))
        assertEquals("phone-to-desk", ScreenExchange.audioLocal("phone-to-desk"))
    }

    @Test
    fun `a viewer plays one sound path, a new one replaces it, and it ends with the share`() {
        val hear = WebRtcRemoteSessionControlMessage.DESK_TO_PHONE
        val s = AudioSessions()
        assertNull(s.open(AudioSessions.Session("a", hear, "system")))
        val replaced = s.open(AudioSessions.Session("b", hear, "system"))
        assertEquals("a", replaced?.remoteSessionId)
        assertEquals("b", s.hearing?.remoteSessionId)
        assertNull("the one path is the only one", s.sending)
        assertNotNull(s.ready("b"))
        // The share ends: the viewer ends its hearing session; nothing plays on.
        assertEquals("b", s.end("b")?.remoteSessionId)
        assertNull(s.hearing)
    }

    @Test
    fun `sound is served only while the screen is the video`() {
        assertFalse(ScreenExchange.audioMayStart(neutral = true, shareLive = false))
        assertTrue(ScreenExchange.audioMayStart(neutral = true, shareLive = true))
        assertTrue("a desk may still ask for the phone's sound alone", ScreenExchange.audioMayStart(neutral = false, shareLive = false))
    }
}

class HeldAudioAnswerTest {
    @org.junit.Test fun aHeldPhoneSoundRequestIsAnsweredWhenTheShareIsReady() {
        org.junit.Assert.assertNull(ScreenExchange.heldAudioAnswer(shareLive = true, micPermission = true))
        org.junit.Assert.assertEquals("no_share", ScreenExchange.heldAudioAnswer(shareLive = false, micPermission = true))
        org.junit.Assert.assertEquals("permission", ScreenExchange.heldAudioAnswer(shareLive = true, micPermission = false))
    }
}
