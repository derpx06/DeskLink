/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.ui

import android.app.Application
import androidx.test.core.app.ApplicationProvider
import org.desklink.mobile.DeviceType
import org.desklink.mobile.plugins.permissions.Effective
import org.desklink.mobile.plugins.permissions.Neutral
import org.desklink.mobile.protocol.desklinkv9.DeskLinkProtocol
import org.desklink.mobile.ui.compose.model.device.DeviceConnection
import org.desklink.mobile.ui.compose.screen.home.Blocker
import org.desklink.mobile.ui.compose.screen.home.ComputerRow
import org.desklink.mobile.ui.compose.screen.home.Fix
import org.desklink.mobile.ui.compose.screen.home.HomeDerive
import org.desklink.mobile.ui.compose.screen.home.HomeModel
import org.desklink.mobile.ui.compose.screen.home.HomeOffers
import org.desklink.mobile.ui.compose.screen.home.HomeState
import org.desklink.mobile.ui.compose.screen.home.PaletteModel.Action
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner

/** Home reads the per-peer effective view: enabled, disabled with a reason, or "Ask <name> to allow". */
@RunWith(RobolectricTestRunner::class)
class PeerEffectiveHomeTest {
    private val app = ApplicationProvider.getApplicationContext<Application>()

    private fun state(offers: HomeOffers = HomeOffers(), connection: DeviceConnection = DeviceConnection.LOCAL) =
        HomeState("d1", "Pixel", connection, emptyList(), offers = offers)

    @Test
    fun theEffectiveViewBecomesHomesReasons() {
        assertNull(HomeModel.blockerOf(Effective.Enabled))
        assertEquals(Blocker.ASK_PEER, HomeModel.blockerOf(Effective.AskPeer(Neutral.FILES)))
        assertEquals(Blocker.CONNECTING, HomeModel.blockerOf(Effective.Disabled(Effective.CONNECTING)))
        assertEquals(Blocker.DESK_OFF, HomeModel.blockerOf(Effective.Disabled(Neutral.NOT_SUPPORTED)))
        for (reason in listOf(Neutral.ACCESSIBILITY_OFF, Neutral.OS_PERMISSION_MISSING, Neutral.LOCKED, Neutral.NEEDS_USER_PRESENT)) {
            assertEquals(reason, Blocker.PEER_BLOCKED, HomeModel.blockerOf(Effective.Disabled(reason)))
        }
    }

    @Test
    fun anActionTheLinkAllowsIsDimmedByThePeersGrantAndWorksOtherwise() {
        val s = state(HomeOffers(peer = mapOf(Action.SEND_FILES to Blocker.ASK_PEER, Action.DESK_SCREEN to Blocker.PEER_BLOCKED)))
        assertEquals(Blocker.ASK_PEER, HomeDerive.blocker(s, Action.SEND_FILES))
        assertEquals(Blocker.PEER_BLOCKED, HomeDerive.blocker(s, Action.DESK_SCREEN))
        assertNull("not in the map: usable", HomeDerive.blocker(s, Action.RING))
        // The link's own state still comes first, then the plugin being offered at all.
        assertEquals(Blocker.OFFLINE, HomeDerive.blocker(state(s.offers, DeviceConnection.OFFLINE), Action.SEND_FILES))
        assertEquals(Blocker.DESK_OFF, HomeDerive.blocker(state(HomeOffers(files = false, peer = s.offers.peer)), Action.SEND_FILES))
    }

    @Test
    fun askingIsItsOwnFixAndTheWordsNameTheDevice() {
        assertEquals(Fix.ASK_PEER, HomeDerive.fix(Blocker.ASK_PEER))
        assertEquals(Fix.NONE, HomeDerive.fix(Blocker.PEER_BLOCKED))
        assertEquals("the caller names the device on the button", null, HomeDerive.fixLabel(Fix.ASK_PEER))
        assertEquals("Ask Pixel to allow", app.getString(org.desklink.mobile.R.string.ask_peer_to_allow, "Pixel"))
        assertTrue("Send files" in app.getString(HomeDerive.message(Blocker.ASK_PEER), "Send files", "Pixel"))
        assertTrue("Pixel" in app.getString(HomeDerive.message(Blocker.ASK_PEER), "Send files", "Pixel"))
        assertTrue(app.getString(HomeDerive.needs(Blocker.ASK_PEER), "Pixel").startsWith("Needs"))
        assertTrue(app.getString(HomeDerive.needs(Blocker.PEER_BLOCKED), "Pixel").startsWith("Needs"))
    }

    @Test
    fun everyReasonOfTheClosedSetHasAWordedLineNamingTheActionAndTheDevice() {
        val seen = Neutral.BLOCKED_REASONS.map { reason ->
            val line = app.getString(HomeDerive.peerReason(reason), "Computer screen", "Pixel")
            assertTrue("$reason: $line", "Pixel" in line)
            line
        }
        assertEquals("one distinct line each", Neutral.BLOCKED_REASONS.size, seen.toSet().size)
        assertEquals(app.getString(HomeDerive.peerReason(Neutral.NOT_SUPPORTED), "a", "b"), app.getString(HomeDerive.peerReason("unknown"), "a", "b"))
    }

    @Test
    fun theUnlockReasonFollowsTheEffectiveView() {
        assertEquals(Blocker.DESK_OFF, HomeModel.unlockBlocker(Effective.Enabled, plugin = false))
        assertEquals(Blocker.UNLOCK_OFF, HomeModel.unlockBlocker(Effective.AskPeer(Neutral.UNLOCK), plugin = true))
        assertEquals(Blocker.DESK_OFF, HomeModel.unlockBlocker(Effective.Disabled(Neutral.NOT_SUPPORTED), plugin = true))
        assertEquals(Blocker.CONNECTING, HomeModel.unlockBlocker(Effective.Disabled(Effective.CONNECTING), plugin = true))
        assertEquals(Blocker.PEER_BLOCKED, HomeModel.unlockBlocker(Effective.Disabled(Neutral.LOCKED), plugin = true))
        assertEquals("only the network is missing", Blocker.NOT_SAME_WIFI, HomeModel.unlockBlocker(Effective.Enabled, plugin = true))
    }

    @Test
    fun theActionsThatReadTheViewNameTheirGrantAndTheTypesTheyNeed() {
        val f = HomeModel.PEER_FEATURES
        assertEquals(Neutral.FILES, f.getValue(Action.SEND_FILES).key)
        assertEquals(Neutral.FILES, f.getValue(Action.SEND_LINK).key)
        assertEquals(Neutral.SCREEN, f.getValue(Action.DESK_SCREEN).key)
        assertEquals(Neutral.UNLOCK, f.getValue(Action.UNLOCK).key)
        assertEquals(listOf(DeskLinkProtocol.PACKET_TYPE_FINDMYPHONE_REQUEST), f.getValue(Action.RING).types)
        assertNull("ring has no grant", f.getValue(Action.RING).key)
        assertEquals(listOf(DeskLinkProtocol.PACKET_TYPE_LOCK_REQUEST), f.getValue(Action.LOCK).types)
        assertEquals(listOf(DeskLinkProtocol.PACKET_TYPE_UNLOCK_REQUEST), f.getValue(Action.UNLOCK).types)
    }

    @Test
    fun theComputersSheetNamesTheKindAndIsStableBetweenBuilds() {
        val a = ComputerRow("id", "Pixel", DeviceConnection.LOCAL, kind = DeviceType.PHONE, allows = 3)
        assertEquals(a, ComputerRow("id", "Pixel", DeviceConnection.LOCAL, kind = DeviceType.PHONE, allows = 3))
        assertNotEquals(a, a.copy(allows = 4))
        val words = DeviceType.entries.map { app.getString(HomeDerive.kindWord(it)) }
        assertEquals(DeviceType.entries.size, words.toSet().size)
        assertEquals("Phone", app.getString(HomeDerive.kindWord(DeviceType.PHONE)))
    }
}
