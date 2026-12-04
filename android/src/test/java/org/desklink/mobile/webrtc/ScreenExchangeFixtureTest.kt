/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.webrtc

import org.desklink.mobile.DeviceType
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** Pins `protocol/testdata/desklink_v9/screen_exchange.json` (copy in src/test/resources/shared): states, transitions, timeouts, aliases. */
class ScreenExchangeFixtureTest {
    private val fx = JSONObject(javaClass.getResourceAsStream("/shared/screen_exchange.json")!!.bufferedReader().readText())

    @Test
    fun `states and timeouts match`() {
        val states = fx.getJSONArray("viewerStates")
        assertEquals(ScreenViewerState.entries.map { it.name }, (0 until states.length()).map { states.getString(it) })
        assertEquals(ScreenExchange.REQUEST_TIMEOUT_SECONDS, fx.getJSONObject("timeoutsSeconds").getLong("requesting"))
        assertEquals(ScreenExchange.GRANTED_TIMEOUT_SECONDS, fx.getJSONObject("timeoutsSeconds").getLong("grantedWithoutScreenReady"))
    }

    @Test
    fun `every listed transition holds and no other does`() {
        val table = fx.getJSONArray("transitions")
        val listed = mutableSetOf<Pair<String, String>>()
        for (i in 0 until table.length()) {
            val t = table.getJSONObject(i)
            val event = ScreenViewerEvent.entries.single { it.wire == t.getString("on") }
            val from = ScreenViewerState.valueOf(t.getString("from"))
            assertEquals(t.toString(), ScreenViewerState.valueOf(t.getString("to")), ScreenExchange.next(from, event))
            listed += from.name to event.wire
        }
        for (from in ScreenViewerState.entries) for (event in ScreenViewerEvent.entries) {
            if (from.name to event.wire !in listed) assertNull("$from on ${event.wire}", ScreenExchange.next(from, event))
        }
    }

    @Test
    fun `old direction names are aliases of me and you`() {
        val legacy = fx.getJSONObject("legacyDirections")
        // From a phone (this app's sender view): the legacy name is the absolute one, so the sender's own screen is "me" for phone-to-desktop.
        val fromPhone = legacy.getJSONObject("fromPhone")
        for (name in fromPhone.keys()) {
            assertEquals(name, fromPhone.getString(name), ScreenExchange.screenOf(WebRtcScreenDirection.fromWireName(name)))
        }
        // From a desktop, the same name read by this device keeps meaning the same local direction as neutral "you"/"me" seen from the desktop.
        val fromDesktop = legacy.getJSONObject("fromDesktop")
        for (name in fromDesktop.keys()) {
            assertEquals(name, WebRtcScreenDirection.fromWireName(name), ScreenExchange.localDirection(fromDesktop.getString(name)))
        }
        assertEquals(setOf("me", "you"), legacy.getJSONArray("sameKindPairsUseOnly").let { a -> (0 until a.length()).map { a.getString(it) }.toSet() })
    }

    @Test
    fun `phones and tablets speak screenOf and desktops keep the old names`() {
        assertTrue(ScreenExchange.neutralPeer(DeviceType.PHONE))
        assertTrue(ScreenExchange.neutralPeer(DeviceType.TABLET))
        assertFalse(ScreenExchange.neutralPeer(DeviceType.DESKTOP))
        assertFalse(ScreenExchange.neutralPeer(DeviceType.LAPTOP))
        val pairs = fx.getJSONArray("pairs")
        assertEquals(6, pairs.length())
    }

    @Test
    fun `request-view says you and offer-view says me`() {
        val messages = fx.getJSONObject("messages")
        assertEquals("you", messages.getJSONObject("request-view").getString("screenOf"))
        assertEquals("me", messages.getJSONObject("offer-view").getString("screenOf"))
        assertEquals("you", ScreenExchange.screenOf(WebRtcScreenDirection.DESKTOP_TO_PHONE))
        assertEquals("me", ScreenExchange.screenOf(WebRtcScreenDirection.PHONE_TO_DESKTOP))
    }
}

/** A holder's capture ends for any reason: the viewer goes Live -> Stopped carrying the reason; frames that stall are noticed. */
class ScreenStoppedReasonTest {
    private val fx = JSONObject(javaClass.getResourceAsStream("/shared/screen_exchange.json")!!.bufferedReader().readText()).getJSONObject("screenStopped")

    @Test
    fun `reason codes and stall time match the fixture`() {
        val reasons = fx.getJSONArray("reasons").let { a -> (0 until a.length()).map { a.getString(it) } }
        assertEquals(reasons, listOf(ScreenExchange.STOP_DEVICE_LOCKED, ScreenExchange.STOP_SYSTEM, ScreenExchange.STOP_USER))
        assertEquals(fx.getLong("viewerFrameStallMs"), ScreenExchange.FRAME_STALL_MS)
        assertEquals("device_locked", ScreenExchange.stopReason(true))
        assertEquals("system", ScreenExchange.stopReason(false))
    }

    @Test
    fun `a stall is noticed after five seconds without a frame, never before the first`() {
        assertFalse(ScreenExchange.frameStalled(0, 60_000))
        assertFalse(ScreenExchange.frameStalled(1_000, 5_999))
        assertTrue(ScreenExchange.frameStalled(1_000, 6_000))
    }
}
