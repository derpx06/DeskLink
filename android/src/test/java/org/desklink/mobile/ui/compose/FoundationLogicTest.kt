/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.ui.compose

import androidx.compose.ui.unit.LayoutDirection
import org.desklink.mobile.R
import org.desklink.mobile.ui.compose.components.greetingFor
import org.desklink.mobile.ui.compose.components.splitDeviceName
import org.desklink.mobile.ui.compose.model.device.DeviceConnection
import org.desklink.mobile.ui.compose.shell.atmosphereTone
import org.desklink.mobile.ui.compose.shell.visualSlot
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class FoundationLogicTest {
    @Test fun greetingFollowsTheHour() {
        assertEquals(R.string.greeting_night, greetingFor(3))
        assertEquals(R.string.greeting_morning, greetingFor(9))
        assertEquals(R.string.greeting_afternoon, greetingFor(14))
        assertEquals(R.string.greeting_evening, greetingFor(21))
    }

    @Test fun deviceNameSplitsOnItsShortSuffix() {
        assertEquals("manas-" to "82xf", splitDeviceName("manas-82xf"))
        assertEquals("arch desk" to "", splitDeviceName("arch desk"))
        assertEquals("my-computer-suffix1" to "", splitDeviceName("my-computer-suffix1"))
    }

    @Test fun pillTargetMirrorsInRtl() {
        assertEquals(0, visualSlot(0, 5, LayoutDirection.Ltr))
        assertEquals(4, visualSlot(0, 5, LayoutDirection.Rtl))
        assertEquals(2, visualSlot(2, 5, LayoutDirection.Rtl))
    }

    @Test fun glowToneFollowsTheLink() {
        assertEquals(AtmosphereTone.CALM, atmosphereTone(DeviceConnection.LOCAL))
        assertEquals(AtmosphereTone.CONNECTING, atmosphereTone(DeviceConnection.CONNECTING))
        assertEquals(AtmosphereTone.UNREACHABLE, atmosphereTone(DeviceConnection.UNAVAILABLE))
    }

    @Test fun staggerStopsAtSixSteps() {
        assertEquals(0, DeskLinkMotion.staggerDelay(0))
        assertEquals(200, DeskLinkMotion.staggerDelay(5))
        assertEquals(200, DeskLinkMotion.staggerDelay(40))
    }

    @Test fun everyAccentIsReadableInBothThemes() {
        for (a in AccentTheme.entries) for (base in listOf(LightTokens, DarkTokens)) {
            val t = base.withAccent(a)
            val n = "${a.key} ${if (t.isDark) "dark" else "light"}"
            assertTrue("$n onAccent on accent", contrastRatio(t.onAccent, t.accent) >= 4.5)
            assertTrue("$n accentText on bg", contrastRatio(t.accentText, t.bg) >= 4.5)
            assertTrue("$n accentText on surface", contrastRatio(t.accentText, t.surface) >= 4.5)
            assertTrue("$n onAccentContainer on accentContainer", contrastRatio(t.onAccentContainer, t.accentContainer) >= 4.5)
            assertTrue("$n onPrimaryContainer on primaryContainer", contrastRatio(t.onPrimaryContainer, t.primaryContainer) >= 4.5)
            assertTrue("$n text on accentContainer", contrastRatio(t.text, t.accentContainer) >= 4.5)
        }
    }

    @Test fun highContrastIgnoresTheAccentAndHasNoGlow() {
        for (t in listOf(HighContrastLightTokens, HighContrastDarkTokens)) {
            assertEquals(t, t.withAccent(AccentTheme.ROSE))
            assertTrue(t.isHighContrast)
            assertEquals(t.surface, t.glass)
        }
        assertTrue(!LightTokens.isHighContrast && !DarkTokens.isHighContrast)
    }

    @Test fun everyTileIsNeutralWithTheAccentGlyphWhateverItsHue() {
        val tint = DarkTokens.hueTint(IconHues.link)
        assertEquals(DarkTokens.fill, tint.tile)
        assertEquals(DarkTokens.accentText, tint.glyph)
        assertEquals(tint, DarkTokens.hueTint(IconHues.ring))
    }
}
