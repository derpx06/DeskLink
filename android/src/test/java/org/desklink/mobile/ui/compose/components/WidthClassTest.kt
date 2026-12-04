/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.ui.compose.components

import org.junit.Assert.assertEquals
import org.junit.Test

class WidthClassTest {
    @Test fun boundariesFollowMaterial() {
        assertEquals(WidthClass.Compact, widthClassOf(0f))
        assertEquals(WidthClass.Compact, widthClassOf(599.9f))
        assertEquals(WidthClass.Medium, widthClassOf(600f))
        assertEquals(WidthClass.Medium, widthClassOf(839.9f))
        assertEquals(WidthClass.Expanded, widthClassOf(840f))
        assertEquals(WidthClass.Expanded, widthClassOf(1280f))
    }
}
