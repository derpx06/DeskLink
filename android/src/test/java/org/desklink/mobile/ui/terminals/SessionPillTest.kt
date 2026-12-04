/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.ui.terminals

import org.desklink.mobile.ui.compose.screen.tabs.SessionPill
import org.desklink.mobile.ui.compose.screen.tabs.sessionPill
import org.desklink.mobile.webrtc.terminal.TerminalSessionState
import org.junit.Assert.assertEquals
import org.junit.Test

class SessionPillTest {
    private fun s(attached: Boolean = false, elsewhere: Boolean = false, exit: Long? = null, gone: Boolean = false) =
        TerminalSessionState("id", "", 24, 80, exit, attached, attached, gone, attachedElsewhere = elsewhere)

    @Test fun aSessionNobodyHasOpenIsOnlyOnTheComputer() = assertEquals(SessionPill.COMPUTER_ONLY, sessionPill(s(), waiting = false))
    @Test fun aSessionThisPhoneReceivesIsOpenOnThisPhone() = assertEquals(SessionPill.THIS_PHONE, sessionPill(s(attached = true), waiting = false))
    @Test fun aSessionAnotherPhoneHasIsSaidSo() = assertEquals(SessionPill.ANOTHER_PHONE, sessionPill(s(elsewhere = true), waiting = false))
    @Test fun aPromptOnTheScreenWins() = assertEquals(SessionPill.WAITING, sessionPill(s(attached = true), waiting = true))
    @Test fun anEndedSessionNeverWaits() {
        assertEquals(SessionPill.ENDED, sessionPill(s(gone = true, attached = true), waiting = true))
        assertEquals(SessionPill.EXITED, sessionPill(s(exit = 1, attached = true), waiting = true))
    }
}
