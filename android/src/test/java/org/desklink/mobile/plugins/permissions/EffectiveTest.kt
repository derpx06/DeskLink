/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.plugins.permissions

import org.desklink.mobile.protocol.desklinkv9.DeskLinkProtocol
import org.desklink.mobile.webrtc.WebRtcFeatureProfile
import org.json.JSONObject
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner

@RunWith(RobolectricTestRunner::class)
class EffectiveTest {
    private val peer = "peer-0001-aaaa-bbbb"

    @After
    fun tearDown() {
        WebRtcFeatureProfile.forgetPeer(peer)
        PeerPermissions.clear()
    }

    private fun show(e: Effective) = when (e) {
        Effective.Enabled -> "enabled"
        is Effective.AskPeer -> "ask-peer"
        is Effective.Disabled -> "disabled:${e.reason}"
    }

    private fun rows(): List<JSONObject> = PermissionsFixture.json.getJSONArray("effective").let { a -> (0 until a.length()).map { a.getJSONObject(it) } }

    private fun negotiation(row: JSONObject) = when {
        row.getBoolean("negotiated") -> Negotiation.OK
        row.optBoolean("handover", false) -> Negotiation.UNSUPPORTED
        else -> Negotiation.CONNECTING
    }

    @Test
    fun theFunctionMatchesEveryRowOfTheSharedFixture() {
        val all = rows()
        assertEquals("the fixture's table is not empty", 8, all.size)
        for (row in all) {
            val grant = if (row.isNull("peerGrant")) null else Grant.of(row.getString("peerGrant"))
            val blocked = row.optString("peerBlocked").ifEmpty { null }
            val local = row.getString("local").takeIf { it != "ok" }
            val got = effective(negotiation(row), "control", grant, blocked, local)
            assertEquals(row.getString("case"), row.getString("result"), show(got))
        }
    }

    @Test
    fun theReportFormGivesTheSameAnswersAsTheGrantForm() {
        for (row in rows()) {
            val grant = if (row.isNull("peerGrant")) null else Grant.of(row.getString("peerGrant"))
            val blocked = row.optString("peerBlocked").ifEmpty { null }
            val report = grant?.let {
                PermissionReport.of(mapOf(Neutral.CONTROL to it), blocked?.let { r -> mapOf(Neutral.CONTROL to r) }.orEmpty())
            }
            val local = row.getString("local").takeIf { it != "ok" }
            assertEquals(row.getString("case"), row.getString("result"), show(effective(negotiation(row), Neutral.CONTROL, report, local)))
        }
    }

    @Test
    fun theAskNamesTheKeyToAskFor() {
        assertEquals(Effective.AskPeer(Neutral.TERMINALS), effective(Negotiation.OK, Neutral.TERMINALS, Grant.OFF, null, null))
    }

    @Test
    fun negotiatedComesFromTheHandoverIntersectionNotTheIdentityList() {
        val types = listOf(DeskLinkProtocol.PACKET_TYPE_SHARE_REQUEST)
        assertEquals("no handover yet", Negotiation.CONNECTING, PeerFeatures.negotiation(peer, types))
        // The peer's handover lists no share.request as incoming: unsupported, whatever its identity said.
        WebRtcFeatureProfile.recordPeer(peer, incoming = listOf(DeskLinkProtocol.PACKET_TYPE_PING), outgoing = emptyList())
        assertEquals(Negotiation.UNSUPPORTED, PeerFeatures.negotiation(peer, types))
        assertEquals(Negotiation.OK, PeerFeatures.negotiation(peer, listOf(DeskLinkProtocol.PACKET_TYPE_PING)))
        assertEquals("no types: the handover alone", Negotiation.OK, PeerFeatures.negotiation(peer, emptyList()))
        WebRtcFeatureProfile.recordPeer(peer, incoming = types, outgoing = emptyList())
        assertEquals(Negotiation.OK, PeerFeatures.negotiation(peer, types))
    }

    @Test
    fun aFeatureWithoutAGrantKeyNeedsOnlyTheHandover() {
        val types = listOf(DeskLinkProtocol.PACKET_TYPE_PING)
        assertEquals(Effective.Disabled(Effective.CONNECTING), PeerFeatures.effective(peer, null, types))
        WebRtcFeatureProfile.recordPeer(peer, types, emptyList())
        assertEquals(Effective.Enabled, PeerFeatures.effective(peer, null, types))
        assertEquals(Effective.Disabled(Neutral.NOT_SUPPORTED), PeerFeatures.effective(peer, null, listOf(DeskLinkProtocol.PACKET_TYPE_LOCK_REQUEST)))
    }

    @Test
    fun theLiveViewReadsThePeersStoredReport() {
        val types = listOf(DeskLinkProtocol.PACKET_TYPE_SHARE_REQUEST)
        WebRtcFeatureProfile.recordPeer(peer, types, emptyList())
        assertEquals("never reported", Effective.AskPeer(Neutral.FILES), PeerFeatures.effective(peer, Neutral.FILES, types))
        PeerPermissions.put(peer, PermissionReport.of(mapOf(Neutral.FILES to Grant.ON)))
        assertEquals(Effective.Enabled, PeerFeatures.effective(peer, Neutral.FILES, types))
        PeerPermissions.put(peer, PermissionReport.of(mapOf(Neutral.FILES to Grant.ON), mapOf(Neutral.FILES to Neutral.LOCKED)))
        assertEquals(Effective.Disabled(Neutral.LOCKED), PeerFeatures.effective(peer, Neutral.FILES, types))
        assertEquals("a local lack comes after the peer's grant", Effective.Disabled(Neutral.OS_PERMISSION_MISSING),
            run {
                PeerPermissions.put(peer, PermissionReport.of(mapOf(Neutral.FILES to Grant.ASK)))
                PeerFeatures.effective(peer, Neutral.FILES, types, localBlocked = Neutral.OS_PERMISSION_MISSING)
            })
    }
}
