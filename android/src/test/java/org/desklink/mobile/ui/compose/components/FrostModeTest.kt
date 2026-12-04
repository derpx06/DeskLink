/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.ui.compose.components

import org.junit.Assert.assertEquals
import org.junit.Test

class FrostModeTest {
    @Test fun blursOnAndroid12WithASource() = assertEquals(FrostMode.BLUR, frostMode(31, false, true))
    @Test fun highContrastIsSolidEverywhere() = assertEquals(FrostMode.SOLID, frostMode(36, true, true))
    @Test fun belowAndroid12IsTranslucent() = assertEquals(FrostMode.TRANSLUCENT, frostMode(30, false, true))
    @Test fun noSourceIsTranslucent() = assertEquals(FrostMode.TRANSLUCENT, frostMode(36, false, false))
}
