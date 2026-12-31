/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.ui.compose

import android.content.Context
import androidx.compose.ui.graphics.Color
import androidx.preference.PreferenceManager
import androidx.test.core.app.ApplicationProvider
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner

/** A custom accent: hex in and out, the derived palette reads in every theme for any colour, and the choice survives a restart. */
@RunWith(RobolectricTestRunner::class)
class AccentCustomTest {
    private val odd = listOf(
        0xFF000000, 0xFFFFFFFF, 0xFF808080, 0xFF0A0A0A, 0xFFF5F5F5, 0xFFFFFF00, 0xFF0000FF, 0xFFFF0000, 0xFF00FF00, 0xFF00FFFF, 0xFFFF00FF, 0xFF010103, 0xFFFEFEFD, 0x00123456,
    ).map { it.toInt() }
    private val grid = odd + (0 until 360 step 15).flatMap { h -> listOf(0.2f to 0.3f, 0.5f to 0.5f, 1f to 1f, 1f to 0.25f, 0.15f to 0.95f).map { (s, v) -> accentFromHsv(h.toFloat(), s, v) } }

    @Test fun hexParsesAndValidates() {
        assertEquals(0xFF3A7BFF.toInt(), parseAccentHex("#3A7BFF"))
        assertEquals(0xFF3A7BFF.toInt(), parseAccentHex(" 3a7bff "))
        assertEquals(0xFFAABBCC.toInt(), parseAccentHex("#abc"))
        for (bad in listOf("", "#", "#12345", "#1234567", "#GGGGGG", "12 34 56", "#3A7BFF80", "red")) assertNull(bad, parseAccentHex(bad))
        assertEquals("#3A7BFF", accentHex(0xFF3A7BFF.toInt()))
        assertEquals("#000000", accentHex(0))
        assertEquals(0xFF123456.toInt(), parseAccentHex(accentHex(0x00123456)))
    }

    @Test fun hsvRoundTrips() {
        for (c in odd.map { it or 0xFF000000.toInt() }) {
            val (h, s, v) = accentToHsv(c).let { Triple(it[0], it[1], it[2]) }
            assertEquals(accentHex(c), accentHex(accentFromHsv(h, s, v)))
        }
    }

    @Test fun everyDerivedAccentIsReadableInBothThemes() {
        for (c in grid) for (base in listOf(LightTokens, DarkTokens)) {
            val t = base.withAccent(deriveAccent(c))
            val n = "${accentHex(c)} ${if (t.isDark) "dark" else "light"}"
            assertTrue("$n onAccent on accent", contrastRatio(t.onAccent, t.accent) >= 4.5)
            assertTrue("$n accentText on bg", contrastRatio(t.accentText, t.bg) >= 4.5)
            assertTrue("$n accentText on surface", contrastRatio(t.accentText, t.surface) >= 4.5)
            assertTrue("$n accent on bg", contrastRatio(t.accent, t.bg) >= 3.0)
            assertTrue("$n onAccentContainer on accentContainer", contrastRatio(t.onAccentContainer, t.accentContainer) >= 4.5)
            assertTrue("$n onPrimaryContainer on primaryContainer", contrastRatio(t.onPrimaryContainer, t.primaryContainer) >= 4.5)
            assertTrue("$n text on accentContainer", contrastRatio(t.text, t.accentContainer) >= 4.5)
            if (t.isDark) assertTrue("$n textDim on accentContainer", contrastRatio(t.textDim, t.accentContainer) >= 4.5)
            if (!t.isDark) assertTrue("$n light accent on white", contrastRatio(t.accent, Color.White) >= 4.5)
        }
    }

    @Test fun theDerivedColoursKeepTheHueAndStayOpaque() {
        val p = deriveAccent(0xFF0000FF.toInt())
        assertTrue(p.dark.alpha == 1f && p.light.alpha == 1f)
        assertTrue(p.dark.blue > p.dark.red && p.dark.blue > p.dark.green) // still blue
        val grey = deriveAccent(0xFF777777.toInt()).dark
        assertTrue(kotlin.math.abs(grey.red - grey.blue) < 0.02f) // a grey stays grey
    }

    @Test fun highContrastIgnoresACustomAccent() {
        val p = deriveAccent(0xFFFF00FF.toInt())
        for (t in listOf(HighContrastLightTokens, HighContrastDarkTokens)) assertEquals(t, t.withAccent(p))
    }

    @Test fun theChoiceRoundTripsThroughPreferences() {
        val ctx = ApplicationProvider.getApplicationContext<Context>()
        PreferenceManager.getDefaultSharedPreferences(ctx).edit().clear().commit()
        assertEquals(AccentChoice(AccentTheme.BLUE), AccentChoice.get(ctx).copy(custom = AccentChoice.DEFAULT_CUSTOM))
        AccentChoice.set(ctx, AccentChoice(null, 0xFF3A7BFF.toInt()))
        assertEquals(AccentChoice(null, 0xFF3A7BFF.toInt()), AccentChoice.get(ctx))
        // A preset afterwards keeps the custom colour for next time.
        AccentChoice.set(ctx, AccentChoice(AccentTheme.TEAL, 0xFF3A7BFF.toInt()))
        assertEquals(AccentChoice(AccentTheme.TEAL, 0xFF3A7BFF.toInt()), AccentChoice.get(ctx))
        assertEquals(AccentTheme.TEAL, AccentTheme.get(ctx))
    }
}
