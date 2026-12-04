/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.ui

import android.app.Application
import androidx.test.core.app.ApplicationProvider
import org.desklink.mobile.DeviceType
import org.desklink.mobile.R
import org.desklink.mobile.ui.compose.model.device.DeviceConnection
import org.desklink.mobile.ui.compose.screen.guide.Guide
import org.desklink.mobile.ui.compose.screen.home.ComputerRow
import org.desklink.mobile.ui.compose.screen.home.HomeDerive
import org.desklink.mobile.ui.compose.screen.home.HomeState
import org.desklink.mobile.ui.compose.screen.home.buildItems
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner

/** The Home/palette/guide words follow the connected device's kind: Computer, Tablet or Phone. */
@RunWith(RobolectricTestRunner::class)
class PeerKindWordsTest {
    private val app = ApplicationProvider.getApplicationContext<Application>()

    private fun state(kind: DeviceType) =
        HomeState("d", "Peer", DeviceConnection.LOCAL, listOf(ComputerRow("d", "Peer", DeviceConnection.LOCAL, kind = kind)))

    private fun titles(kind: DeviceType) = buildItems(app, state(kind), emptyList(), emptyList()).items.map { it.title }

    @Test fun desktopLaptopAndTvSayComputer() {
        for (k in listOf(DeviceType.DESKTOP, DeviceType.LAPTOP, DeviceType.TV)) {
            val t = titles(k)
            assertTrue("$k", "Computer screen" in t && "Lock computer" in t && "Ring computer" in t)
        }
    }

    @Test fun tabletAndPhonePeersSayWhatTheyAre() {
        val tab = titles(DeviceType.TABLET)
        assertTrue(tab.toString(), "Tablet screen" in tab && "Lock tablet" in tab && "Ring tablet" in tab)
        assertFalse(tab.any { it in listOf("Computer screen", "Lock computer", "Ring computer") })
        val ph = titles(DeviceType.PHONE)
        assertTrue(ph.toString(), "Phone screen" in ph && "Lock phone" in ph && "Ring phone" in ph)
    }

    @Test fun liveLinesAndGuideFollowTheKind() {
        val res = app.resources
        val tab = HomeDerive.peerArgs(res, state(DeviceType.TABLET))
        assertEquals("you're viewing your tablet's screen", app.getString(R.string.home_live_screen_of, tab[1]))
        assertEquals("That feature is turned off for Peer", app.getString(R.string.home_feature_off_for, "Peer"))
        val desk = Guide.cards.first { it.id == "desk_screen" }
        assertEquals("Open Tablet screen", app.getString(desk.button!!, *tab))
        assertEquals("See your tablet's screen on the phone", app.getString(desk.title, *tab))
        val unknown = HomeDerive.peerArgs(res, null, "x")
        assertEquals("Open Computer screen", app.getString(desk.button, *unknown))
    }
}
