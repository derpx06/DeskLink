package org.desklink.mobile.ui.compose

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotEquals
import org.junit.Test

class BackgroundChoiceTest {
    @Test fun paperIsTheDefaultAndChangesNothing() {
        assertEquals(BackgroundChoice.PAPER, BackgroundChoice.fromKey(null))
        assertEquals(DarkTokens, DarkTokens.withBackground(BackgroundChoice.PAPER))
    }

    @Test fun midnightIsDarkOnly() {
        assertNotEquals(DarkTokens.bg, DarkTokens.withBackground(BackgroundChoice.MIDNIGHT).bg)
        assertEquals(LightTokens, LightTokens.withBackground(BackgroundChoice.MIDNIGHT))
    }

    @Test fun tintedLeansTowardsTheAccentButKeepsText() {
        for (t in listOf(LightTokens, DarkTokens)) {
            val tinted = t.withBackground(BackgroundChoice.TINTED)
            assertNotEquals(t.bg, tinted.bg)
            assertEquals(t.text, tinted.text)
        }
    }
}
