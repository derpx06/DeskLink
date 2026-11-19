/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.ui.settings

import org.desklink.mobile.ui.compose.screen.settings.SettingsPage
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class SettingsPageTest {
    @Test
    fun theSectionsAreTheSixTheComputerHasInTheSameOrder() {
        assertEquals(
            listOf("computer", "sharing", "control", "privacy", "updates", "advanced"),
            SettingsPage.entries.map { it.route },
        )
    }

    @Test
    fun withoutAComputerOnlyWhatDoesNotNeedOneIsListed() {
        assertEquals(listOf(SettingsPage.COMPUTER, SettingsPage.UPDATES, SettingsPage.ADVANCED), SettingsPage.WITHOUT_COMPUTER)
    }

    @Test
    fun aSubPageBelongsToItsSectionAndAnUnknownRouteToNone() {
        assertEquals(SettingsPage.ADVANCED, SettingsPage.groupOf(SettingsPage.NETWORK))
        assertEquals(SettingsPage.ADVANCED, SettingsPage.groupOf(SettingsPage.PERMISSIONS))
        assertEquals(SettingsPage.CONTROL, SettingsPage.groupOf("control"))
        assertNull(SettingsPage.groupOf("features"))
        assertNull(SettingsPage.of("more"))
    }

    @Test
    fun aPartOfAPageIsItsPageAndItsAnchor() {
        val route = SettingsPage.SHARING.at("files")
        assertEquals("sharing#files", route)
        assertEquals(SettingsPage.SHARING, SettingsPage.of(route))
        assertEquals(SettingsPage.SHARING, SettingsPage.groupOf(route))
        assertEquals("files", SettingsPage.anchorOf(route))
        assertNull(SettingsPage.anchorOf("sharing"))
    }

    @Test
    fun theTenOldPageNamesStillLandOnTheirSectionAndPart() {
        // A route kept by an old notification or saved state.
        val old = mapOf(
            "connection" to ("computer" to null), "appearance" to ("computer" to null), "notifications" to ("sharing" to "notifications"),
            "clipboard" to ("sharing" to "clipboard"), "calls" to ("sharing" to "calls"), "sound" to ("sharing" to "sound"),
            "files" to ("sharing" to "files"), "control" to ("control" to null), "privacy" to ("privacy" to null), "advanced" to ("advanced" to null),
        )
        old.forEach { (route, expected) ->
            assertEquals(route, expected.first, SettingsPage.of(route)?.route)
            assertEquals(route, expected.second, SettingsPage.anchorOf(route))
        }
    }
}
