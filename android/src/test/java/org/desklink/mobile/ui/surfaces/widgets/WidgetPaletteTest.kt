/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.ui.surfaces.widgets

import android.content.Context
import android.content.res.Configuration
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.toArgb
import androidx.test.core.app.ApplicationProvider
import org.desklink.mobile.R
import org.desklink.mobile.ui.compose.DarkTokens
import org.desklink.mobile.ui.compose.DeskLinkColors
import org.desklink.mobile.ui.compose.LightTokens
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/** The widgets wear the app's own palette: a colour in colors_widget.xml (every values folder) that drifts from the tokens fails here. */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
class WidgetPaletteTest {
    private val base: Context = ApplicationProvider.getApplicationContext()

    private fun themed(dark: Boolean): Context {
        val c = Configuration(base.resources.configuration)
        c.uiMode = (c.uiMode and Configuration.UI_MODE_NIGHT_MASK.inv()) or (if (dark) Configuration.UI_MODE_NIGHT_YES else Configuration.UI_MODE_NIGHT_NO)
        return base.createConfigurationContext(c)
    }

    private fun check(dark: Boolean, t: DeskLinkColors) {
        val c = themed(dark)
        fun same(name: String, res: Int, want: Color) = assertEquals("$name (${if (dark) "dark" else "light"})", want.toArgb(), c.getColor(res))
        same("surface", R.color.widget_bg, t.raised)
        same("text", R.color.widget_text, t.text)
        same("dim text", R.color.widget_text_dim, t.textDim)
        same("state mint", R.color.widget_mint, t.mintText)
        same("amber", R.color.widget_amber, t.amber)
        same("accent", R.color.widget_accent, t.accent)
        same("on accent", R.color.widget_on_accent, t.onAccent)
        same("tonal", R.color.widget_tonal, t.accentContainer)
        same("tile", R.color.widget_tile, t.fill)
        same("glyph", R.color.widget_glyph, t.accentText)
        same("hairline", R.color.widget_hair, t.hairline)
    }

    @Test fun lightIsTheAppsLightPalette() = check(false, LightTokens)

    @Test fun darkIsTheAppsDarkPalette() = check(true, DarkTokens)

    @Test fun cornersAreTheHeroAndTileRadii() {
        val d = base.resources.displayMetrics.density
        assertEquals(28f, base.resources.getDimension(R.dimen.widget_radius) / d, 0.01f)
        assertEquals(16f, base.resources.getDimension(R.dimen.widget_inner_radius) / d, 0.01f)
    }

    @Test fun aButtonsResultIsShownForThreeSeconds() {
        assertTrue(DeskWidgets.resultFresh(at = 1_000, now = 1_000))
        assertTrue(DeskWidgets.resultFresh(at = 1_000, now = 3_999))
        assertFalse(DeskWidgets.resultFresh(at = 1_000, now = 4_000))
        assertFalse(DeskWidgets.resultFresh(at = 1_000, now = 500))
    }
}
