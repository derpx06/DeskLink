/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.webrtc

import org.desklink.mobile.plugins.permissions.Grant
import org.desklink.mobile.webrtc.ScreenExchange.HolderPlan
import org.desklink.mobile.webrtc.ScreenExchange.holderPlan
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/** The holder's prompts for a request for its screen (docs/ANY-TO-ANY.md section 4, "Prompts"): the least that is still honest. */
class ScreenHolderPlanTest {
    private fun plan(grant: Grant, offered: Boolean = false, capturing: Boolean = false, allow: Boolean = false, deny: Boolean = false, neutral: Boolean = true) =
        holderPlan(neutral, grant, offered, capturing, allow, deny)

    @Test fun grantOffDeniesWithoutUiEvenWhenOtherwiseConsented() {
        assertEquals(HolderPlan.DENY, plan(Grant.OFF))
        assertEquals(HolderPlan.DENY, plan(Grant.OFF, allow = true, offered = true, capturing = true))
    }

    @Test fun grantOnGoesStraightToTheSystemDialog() {
        assertEquals(HolderPlan.SYSTEM_DIALOG, plan(Grant.ON))
        assertEquals(HolderPlan.SYSTEM_DIALOG, plan(Grant.ON, deny = true))
    }

    @Test fun grantAskPromptsOnceThenRemembersTheYes() {
        assertEquals(HolderPlan.ASK_THEN_SYSTEM, plan(Grant.ASK))
        assertEquals("a repeat after a stop or reconnect", HolderPlan.SYSTEM_DIALOG, plan(Grant.ASK, allow = true))
    }

    @Test fun aDenialOfThisSessionIsNotAskedAgain() {
        assertEquals(HolderPlan.DENY, plan(Grant.ASK, deny = true))
    }

    @Test fun aLiveShareAndAnOfferFromHereNeedNoPrompt() {
        assertEquals(HolderPlan.NOTHING, plan(Grant.ASK, capturing = true))
        assertEquals(HolderPlan.SYSTEM_DIALOG, plan(Grant.ASK, offered = true))
    }

    @Test fun aDesktopPeerHasNoGrantAndAlwaysAsksUnlessConsentIsRecent() {
        assertEquals(HolderPlan.ASK_THEN_SYSTEM, plan(Grant.OFF, neutral = false))
        assertEquals(HolderPlan.ASK_THEN_SYSTEM, plan(Grant.ASK, deny = true, neutral = false))
        assertEquals(HolderPlan.SYSTEM_DIALOG, plan(Grant.ON, allow = true, neutral = false))
    }

    @Test fun consentIsRememberedForTenMinutesAndADenialReplacesIt() {
        val c = ScreenExchange.Consent
        c.clear()
        c.markAllowed("p", now = 1_000)
        assertTrue(c.allowed("p", now = 1_000 + ScreenExchange.CONSENT_WINDOW_MS - 1))
        assertFalse(c.allowed("p", now = 1_000 + ScreenExchange.CONSENT_WINDOW_MS))
        c.markDenied("p", now = 5_000)
        assertFalse(c.allowed("p", now = 5_001))
        assertTrue(c.denied("p", now = 5_001))
        c.clear()
    }
}
