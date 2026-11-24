/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.ui

import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.compositeOver
import androidx.compose.ui.graphics.luminance
import org.desklink.mobile.ui.compose.AllTokens
import org.desklink.mobile.ui.compose.components.SHEET_SCRIM
import org.junit.Assert.assertTrue
import org.junit.Test

/** Sheets are near-opaque in every palette and their text keeps 4.5:1 on that surface. */
class SheetOpacityTest {
    private fun ratio(a: Color, b: Color): Float {
        val (hi, lo) = listOf(a.luminance(), b.luminance()).sortedDescending()
        return (hi + 0.05f) / (lo + 0.05f)
    }

    @Test fun sheetSurfaceIsNearOpaqueAndReadable() {
        AllTokens.forEach { t ->
            assertTrue("surface2 alpha", t.surface2.alpha >= 0.94f)
            val surface = t.surface2.copy(alpha = 1f)
            assertTrue("text on sheet ${ratio(t.text.compositeOver(surface), surface)}", ratio(t.text.compositeOver(surface), surface) >= 4.5f)
            assertTrue("dim text on sheet ${ratio(t.textDim.compositeOver(surface), surface)}", ratio(t.textDim.compositeOver(surface), surface) >= 4.5f)
        }
        assertTrue(SHEET_SCRIM >= 0.5f)
    }
}
