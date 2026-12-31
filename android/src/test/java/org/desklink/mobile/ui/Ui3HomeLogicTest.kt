/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.ui

import org.desklink.mobile.helpers.OemBackground
import org.desklink.mobile.helpers.ServiceWatchdog
import org.desklink.mobile.ui.compose.screen.home.quickColumns
import org.desklink.mobile.ui.compose.screen.licenses.licenseParagraphs
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class Ui3HomeLogicTest {
    private val day = 24 * 3600_000L

    @Test fun stoppingTwiceThisWeekRaisesTheBanner() {
        val now = 100 * day
        assertFalse(ServiceWatchdog.keepsStopping(listOf(now - day), now))
        assertTrue(ServiceWatchdog.keepsStopping(listOf(now - 2 * day, now - day), now))
        // Old stops do not count.
        assertFalse(ServiceWatchdog.keepsStopping(listOf(now - 30 * day, now - day), now))
    }

    @Test fun dismissedBannerWaitsForTheNextStop() {
        val now = 100 * day
        val stops = listOf(now - 2 * day, now - day)
        assertFalse(ServiceWatchdog.keepsStopping(stops, now, dismissedCount = 2))
        assertTrue(ServiceWatchdog.keepsStopping(stops + now, now, dismissedCount = 2))
    }

    @Test fun quickActionsColumnsFollowTheRealWidth() {
        assertEquals(4, quickColumns(400f, 1.0f))
        assertEquals(4, quickColumns(304f, 1.0f))
        assertEquals(2, quickColumns(260f, 1.0f))
        assertEquals(2, quickColumns(500f, 1.5f))
    }

    @Test fun licenseTextBecomesSmallPiecesWithDividers() {
        val rule = "-".repeat(80)
        val text = "A one\n\nA two\n$rule\nB one\n"
        assertEquals(listOf("A one", "A two", "", "B one"), licenseParagraphs(text))
        assertEquals("GPL\nVersion 2", licenseParagraphs("${" ".repeat(20)}GPL\n${" ".repeat(23)}Version 2").first())
    }

    @Test fun xiaomiFamilyIsRecognised() {
        assertTrue(OemBackground.isXiaomi("Xiaomi"))
        assertTrue(OemBackground.isXiaomi("POCO"))
        assertFalse(OemBackground.isXiaomi("samsung"))
    }
}
