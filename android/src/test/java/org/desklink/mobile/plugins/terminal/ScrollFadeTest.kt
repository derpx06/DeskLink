/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.plugins.terminal

import org.junit.Assert.assertEquals
import org.junit.Test

/** The fade at the end of a scrolling key row: how much of it shows for what is left to scroll. */
class ScrollFadeTest {
    @Test fun noFadeAtTheEdgeOfTheContent() = assertEquals(0f, scrollFade(0, 28f), 0f)
    @Test fun halfTheFadeWithHalfAFadeLeft() = assertEquals(0.5f, scrollFade(14, 28f), 0f)
    @Test fun fullFadeWithMoreThanAFadeLeft() = assertEquals(1f, scrollFade(500, 28f), 0f)
    @Test fun aRowThatFitsNeverFades() = assertEquals(0f, scrollFade(0, 28f), 0f)
    @Test fun aNegativeDistanceOrNoFadeWidthIsNothing() {
        assertEquals(0f, scrollFade(-5, 28f), 0f)
        assertEquals(0f, scrollFade(100, 0f), 0f)
    }
}
