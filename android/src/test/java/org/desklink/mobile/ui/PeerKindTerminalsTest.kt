/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.ui

import org.desklink.mobile.ui.compose.model.device.DeviceConnection
import org.desklink.mobile.ui.compose.screen.home.Blocker
import org.desklink.mobile.ui.compose.screen.home.HomeDerive
import org.desklink.mobile.ui.compose.screen.home.HomeOffers
import org.desklink.mobile.ui.compose.screen.home.HomeState
import org.desklink.mobile.ui.compose.screen.home.PaletteModel.Action
import org.desklink.mobile.ui.compose.screen.tabs.TerminalsGate
import org.desklink.mobile.ui.compose.screen.tabs.TerminalsPanel
import org.desklink.mobile.ui.compose.screen.tabs.terminalsPanel
import org.desklink.mobile.webrtc.terminal.TerminalClientState
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

/** Terminals with a phone peer are greyed with the standard reason (compat_matrix.json: phone->phone disabled), whatever the link says. */
class PeerKindTerminalsTest {
    private fun state(terminals: Boolean, c: DeviceConnection = DeviceConnection.LOCAL) =
        HomeState("d", "realme 14 5G", c, emptyList(), offers = HomeOffers(terminals = terminals))

    @Test fun phonePeerGreysTerminalEntryPoints() {
        for (c in listOf(DeviceConnection.LOCAL, DeviceConnection.OFFLINE)) {
            assertEquals(Blocker.DESK_OFF, HomeDerive.blocker(state(false, c), Action.OPEN_TERMINALS))
            assertEquals(Blocker.DESK_OFF, HomeDerive.blocker(state(false, c), Action.NEW_TERMINAL))
        }
    }

    @Test fun desktopPeerKeepsTerminalsOpenable() {
        assertNull(HomeDerive.blocker(state(true, DeviceConnection.OFFLINE), Action.OPEN_TERMINALS))
        assertNull(HomeDerive.blocker(state(true), Action.NEW_TERMINAL))
    }

    @Test fun unsupportedPanelWinsOverEveryState() {
        assertEquals(TerminalsPanel.NOT_SUPPORTED, terminalsPanel(true, TerminalsGate.PENDING, TerminalClientState(), supported = false))
        assertEquals(TerminalsPanel.NOT_SUPPORTED, terminalsPanel(false, TerminalsGate.OPEN, TerminalClientState(), loadTimedOut = true, supported = false))
        assertEquals(TerminalsPanel.UNAVAILABLE, terminalsPanel(false, TerminalsGate.OPEN, TerminalClientState()))
    }
}
