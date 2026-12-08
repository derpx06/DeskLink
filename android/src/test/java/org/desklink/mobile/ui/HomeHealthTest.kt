/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.ui

import org.desklink.mobile.plugins.permissions.Grant
import org.desklink.mobile.plugins.permissions.Health
import org.desklink.mobile.plugins.permissions.Neutral
import org.desklink.mobile.plugins.permissions.PeerFeatures
import org.desklink.mobile.plugins.permissions.PeerPermissions
import org.desklink.mobile.plugins.permissions.PermissionReport
import org.desklink.mobile.protocol.desklinkv9.DeskLinkProtocol
import org.desklink.mobile.ui.compose.screen.home.Blocker
import org.desklink.mobile.ui.compose.screen.home.Fix
import org.desklink.mobile.ui.compose.screen.home.HomeDerive
import org.desklink.mobile.webrtc.WebRtcFeatureProfile
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner

/** Home reads the health model for what the other device lacks (docs/HEALTH.md section 3). */
@RunWith(RobolectricTestRunner::class)
class HomeHealthTest {
    private val id = "peer-health"
    private val types = listOf(DeskLinkProtocol.PACKET_TYPE_SHARE_REQUEST)

    @Before
    fun setUp() {
        WebRtcFeatureProfile.recordPeer(id, types, types)
        PeerPermissions.clear()
    }

    @After
    fun tearDown() {
        WebRtcFeatureProfile.forgetPeer(id)
        PeerPermissions.clear()
    }

    private fun blocker(key: String = Neutral.FILES) = PeerFeatures.health(id, key, types)?.let(HomeDerive::fromHealth)

    @Test
    fun aPeerThatNeverReportedIsCantTellYetNotFine() {
        assertEquals(Blocker.CANT_TELL, blocker())
        assertEquals(Fix.NONE, HomeDerive.fix(Blocker.CANT_TELL))
    }

    @Test
    fun anOlderPeerWithOnlyGrantsIsSeenThroughThem() {
        PeerPermissions.put(id, PermissionReport.of(mapOf(Neutral.FILES to Grant.ON)))
        assertNull(blocker())
        PeerPermissions.put(id, PermissionReport.of(mapOf(Neutral.FILES to Grant.OFF)))
        assertEquals("a switch off keeps the settings ask", Blocker.ASK_PEER, blocker())
    }

    @Test
    fun aRequirementOnlyThePeersPersonCanFixIsAnAskForAFix() {
        val req = listOf(Health.Reported(Neutral.FILES, "os.listener", Health.Reason.SERVICE_OFF, Health.Fix.OPEN_LISTENER))
        PeerPermissions.put(id, PermissionReport.of(mapOf(Neutral.FILES to Grant.ON), req = req, health = 1))
        assertEquals(Blocker.ASK_FIX, blocker())
        assertEquals(Fix.ASK_FIX, HomeDerive.fix(Blocker.ASK_FIX))
    }

    @Test
    fun aLockedPeerIsWordsOnlyAndNoHandoverIsConnecting() {
        PeerPermissions.put(id, PermissionReport.of(mapOf(Neutral.FILES to Grant.ON), mapOf(Neutral.FILES to Neutral.LOCKED)))
        assertEquals(Blocker.PEER_BLOCKED, blocker())
        WebRtcFeatureProfile.forgetPeer(id)
        assertEquals(Blocker.CONNECTING, blocker())
    }
}
