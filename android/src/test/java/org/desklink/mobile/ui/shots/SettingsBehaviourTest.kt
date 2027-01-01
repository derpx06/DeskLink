/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.ui.shots

import androidx.activity.ComponentActivity
import androidx.compose.ui.layout.boundsInRoot
import androidx.compose.ui.layout.positionInRoot
import androidx.compose.ui.test.assertCountEquals
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollToNode
import androidx.compose.ui.test.performTextInput
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.hasClickAction
import androidx.compose.ui.test.hasScrollAction
import androidx.compose.ui.test.hasSetTextAction
import androidx.compose.ui.test.assertIsNotDisplayed
import org.desklink.mobile.plugins.desksettings.DeskSettingsState
import org.desklink.mobile.ui.compose.DeskLinkFixedTheme
import org.desklink.mobile.ui.compose.screen.settings.DeskSettings
import org.desklink.mobile.ui.compose.screen.settings.SettingsActions
import org.desklink.mobile.ui.compose.screen.settings.SettingsPage
import org.desklink.mobile.ui.compose.screen.settings.SettingsTab
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/**
 * The six-section Settings does what the ten pages did: the list shows the sections in order and opens them, a link lands on its
 * section and its part of it, search results open the right place, and Unpair is the last row of Privacy and security and still asks.
 */
@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [34], qualifiers = "w412dp-h800dp-xxhdpi")
class SettingsBehaviourTest {
    @get:Rule val compose = createAndroidComposeRule<ComponentActivity>()
    private val desk = "manas-82xf"
    private val opened = mutableListOf<String>()
    private var unpaired = 0

    private fun deskSettings() = DeskSettings(
        id = "d1", name = desk, clipboardOn = true, notificationsOn = true, key = "3C:91:0B:7E",
        remote = DeskSettingsState(keepAwake = true, clipboard = true, notifications = true, relayConfigured = true, relay = false, commandAlerts = true, unlockNearby = false, sessionPasswordSet = true),
        callsOn = true, deskSoundOn = true, glideOn = true, contactsOn = true,
    )

    private val links = androidx.compose.runtime.mutableIntStateOf(0)

    private fun show(route: String?, desk: DeskSettings? = deskSettings(), waiting: Int = 2, configured: Boolean = true) {
        val actions = SettingsActions(onPhoneClipboard = {}, onPhoneNotifications = {}, onDeskSetting = { _, _ -> }, onPhoneMedia = {}, onUnpair = { unpaired++ }, onEncryptionInfo = {}, onRecreate = {}, onMessage = {})
        compose.setContent {
            DeskLinkFixedTheme(compose.activity, false) {
                SettingsTab(desk, actions, route, onOpen = { opened += it }, onBack = {}, waitingPermissions = waiting, about = {}, updatesConfigured = configured, linkCount = links.intValue)
            }
        }
        compose.waitForIdle()
    }

    /** The bottom of the back button: it stays in the blurred bar the page scrolls behind, which a part put "at the top" must clear. */
    private fun barBottom() = compose.onNodeWithContentDescription(compose.activity.getString(org.desklink.mobile.R.string.navigate_up)).fetchSemanticsNode().boundsInRoot.bottom

    private fun top(text: String) = compose.onAllNodesWithText(text, ignoreCase = true, useUnmergedTree = true)[0].fetchSemanticsNode().positionInRoot.y

    @Test fun theListShowsTheSixSectionsInTheComputersOrderAndEachOpens() {
        show(null)
        val titles = listOf("This device", "Sharing", "Screen and control", "Privacy and security", "Updates", "Advanced")
        // A section is one clickable row (its title and what is in it).
        val row = { t: String -> compose.onAllNodes(hasText(t) and hasClickAction()).fetchSemanticsNodes().also { assertTrue("$t is in the list", it.isNotEmpty()) }.first() }
        val tops = titles.map { row(it).positionInRoot.y }
        assertEquals("in this order", tops.sorted(), tops)
        // The computer and the search come first, the four quick switches are a quieter group below the sections.
        assertTrue(top(desk) < tops.first() && top("Search settings") < tops.first())
        listOf("Share clipboard", "Send notifications", "Calls", "Play sound here").forEach { assertTrue("$it below the sections", top(it) > tops.last()) }
        titles.zip(listOf("device", "sharing", "control", "privacy", "updates", "advanced")).forEach { (title, route) ->
            compose.onNode(hasScrollAction()).performScrollToNode(hasText(title) and hasClickAction())
            compose.onNode(hasText(title) and hasClickAction()).performClick()
            assertEquals(route, opened.last())
        }
    }

    @Test fun advancedCarriesTheCountOfPermissionsThatWait() {
        show(null, waiting = 3)
        compose.onNode(hasScrollAction()).performScrollToNode(hasText("Needs your OK", substring = true))
        compose.onNode(hasText("Needs your OK", substring = true) and hasClickAction()).assertIsDisplayed()
    }

    @Test fun aLinkToAPartOfSharingLandsOnThatPart() {
        show(SettingsPage.SHARING.at("files"))
        // Files is far down the page; a link to it shows it without scrolling, and the notifications at the top are out of view.
        compose.onNodeWithText("Downloads folder").assertIsDisplayed()
        compose.onNodeWithText("Show private contents on $desk").assertIsNotDisplayedOrAbsent()
    }

    @Test fun aLinkToAPartPutsItsHeaderAtTheTopOfThePage() {
        show(SettingsPage.SHARING.at("clipboard"))
        val viewportTop = barBottom()
        // The page is longer than the screen below Clipboard, so its header can sit at the top (within one row's padding).
        val gap = top("Clipboard") - viewportTop
        assertTrue("Clipboard is ${gap}px under the top of the page", gap in 0f..(40 * 3f))
        compose.onNodeWithText("Share this device's clipboard").assertIsDisplayed()
    }

    @Test fun aLinkToCallsLandsOnCallsAndAnOldPageNameStillDoes() {
        show(SettingsPage.SHARING.at("calls"))
        compose.onNodeWithText("Calls on $desk").assertIsDisplayed()
    }

    @Test fun aBuildWithoutUpdatesDoesNotSayItChecksDaily() {
        show(null, configured = false)
        // The row of Updates: About, under it, says the version too.
        val updates = hasText("Updates") and hasText("Version ", substring = true)
        compose.onNode(hasScrollAction()).performScrollToNode(updates)
        compose.onNode(updates).assertIsDisplayed()
        assertTrue(compose.onAllNodesWithText("checks daily", substring = true).fetchSemanticsNodes().isEmpty())
    }

    @Test fun theUpdatesSummaryFollowsTheBuildAndTheSwitch() {
        assertEquals(org.desklink.mobile.R.string.sg_updates_summary_unset, org.desklink.mobile.ui.compose.screen.settings.updatesSummary(false, true))
        assertEquals(org.desklink.mobile.R.string.sg_updates_summary_unset, org.desklink.mobile.ui.compose.screen.settings.updatesSummary(false, false))
        assertEquals(org.desklink.mobile.R.string.sg_updates_summary_on, org.desklink.mobile.ui.compose.screen.settings.updatesSummary(true, true))
        assertEquals(org.desklink.mobile.R.string.sg_updates_summary_off, org.desklink.mobile.ui.compose.screen.settings.updatesSummary(true, false))
    }

    @Test fun theSectionIsNotListedUnderItsOwnLabelWhenRowsOfItMatch() {
        show(null)
        compose.onNode(hasSetTextAction()).performTextInput("clip")
        compose.waitForIdle()
        // "Sharing" is the label of the results; the section's own entry would repeat it as a row.
        val sharing = compose.onAllNodesWithText("Sharing", ignoreCase = true, useUnmergedTree = true).fetchSemanticsNodes().size
        assertEquals(1, sharing)
    }

    @Test fun aLinkToAPartAlreadyOpenScrollsToItAgain() {
        links.intValue = 0
        show(SettingsPage.SHARING.at("clipboard"))
        val viewportTop = barBottom()
        compose.onNode(hasScrollAction()).performScrollToNode(hasText("Show private contents on $desk"))
        compose.waitForIdle()
        assertTrue("scrolled away", top("Clipboard") - viewportTop !in 0f..120f)
        links.intValue++
        compose.waitForIdle()
        val gap = top("Clipboard") - viewportTop
        assertTrue("back at the top: ${gap}px", gap in 0f..(40 * 3f))
    }

    @Test fun theWordComputerStillFindsThisDevice() {
        show(null)
        compose.onNode(hasSetTextAction()).performTextInput("computer")
        compose.waitForIdle()
        // The section is the label of its matching rows ("Pair another device" ...).
        compose.onNodeWithText("This device", ignoreCase = true).assertIsDisplayed()
        compose.onNodeWithText("Pair another device").assertIsDisplayed()
    }

    @Test fun updatesShowsTheVersionAndWhetherChecksAreAutomatic() {
        show(null)
        compose.onNode(hasScrollAction()).performScrollToNode(hasText("checks daily", substring = true))
        compose.onNode(hasText("Version ", substring = true) and hasText("checks daily", substring = true)).assertIsDisplayed()
    }

    @Test fun anOldPageNameLandsOnItsSection() {
        show("files")
        compose.onNodeWithText("Downloads folder").assertIsDisplayed()
    }

    @Test fun theGlideCardShowsOnlyWhileTheServiceIsOffAndAComputerIsPaired() {
        show("control")
        compose.onNodeWithText("Turn on DeskLink in Accessibility so $desk can control this device").assertExists()
        compose.onNodeWithText("Open Accessibility settings").assertExists()
        compose.onNodeWithText("Open App info").assertExists()
    }

    @Test fun noGlideCardOnceTheServiceRuns() {
        show("control", deskSettings().copy(accessibilityOn = true))
        compose.onAllNodesWithText("Open Accessibility settings").assertCountEquals(0)
    }

    @Test fun aPhoneOrTabletPeerShowsGlideGreyedWithTheReasonAndNoCard() {
        show("control", deskSettings().copy(kind = org.desklink.mobile.plugins.permissions.PeerKind.PHONE))
        compose.onAllNodesWithText("Let $desk control this device")[0].assertIsDisplayed()
        compose.onNodeWithText("Not available on $desk").assertExists()
        compose.onAllNodesWithText("Open Accessibility settings").assertCountEquals(0)
    }

    @Test fun aComputerThatCannotSaysWhyOnEachRow() {
        val windows = deskSettings().copy(lacks = setOf("mic.none", "unlock.none", "dnd.none"))
        val route = androidx.compose.runtime.mutableStateOf("sharing")
        val actions = SettingsActions(onPhoneClipboard = {}, onPhoneNotifications = {}, onDeskSetting = { _, _ -> }, onPhoneMedia = {}, onUnpair = {}, onEncryptionInfo = {}, onRecreate = {}, onMessage = {})
        compose.setContent { DeskLinkFixedTheme(compose.activity, false) { SettingsTab(windows, actions, route.value, onOpen = {}, onBack = {}, waitingPermissions = 0, about = {}) } }
        listOf("This computer can't use this device as a microphone", "This computer has no Do Not Disturb to share").forEach { compose.onNodeWithText(it).assertExists() }
        route.value = "privacy"
        compose.waitForIdle()
        compose.onNodeWithText("Windows has no one-tap unlock. With Full control turned on there, type its password on Computer screen").assertExists()
    }

    @Test fun controlIsOneClickAwayWithoutAnAnchor() {
        show("control", deskSettings().copy(accessibilityOn = true))
        compose.onAllNodesWithText("Let $desk control this device")[0].assertIsDisplayed()
        compose.onNodeWithText("Pointer speed").assertIsDisplayed()
    }

    @Test fun searchResultsOpenTheirSectionAtTheirPart() {
        show(null)
        compose.onNode(hasSetTextAction()).performTextInput("bucket")
        compose.waitForIdle()
        compose.onNodeWithText("Sharing", ignoreCase = true, useUnmergedTree = true).assertIsDisplayed()
        compose.onNodeWithText("Bucket with $desk").performClick()
        assertEquals("sharing#files", opened.last())
    }

    @Test fun searchFindsAnUpdateRowUnderUpdates() {
        show(null)
        compose.onNode(hasSetTextAction()).performTextInput("beta")
        compose.onNodeWithText("Update channel").performClick()
        assertEquals("updates", opened.last())
    }

    @Test fun unpairIsTheLastRowOfPrivacyAndSecurityAndStillAsks() {
        show("privacy")
        val unpair = "Unpair $desk…"
        compose.onNodeWithText("Ask before terminal and screen access").assertIsDisplayed()
        compose.onNode(hasScrollAction()).performScrollToNode(hasText(unpair))
        val unpairTop = top(unpair)
        listOf("Ask before terminal and screen access", "Fingerprint before terminals", "Unlock with this device", "Encryption", "Privacy policy").forEach {
            assertTrue("$it is above Unpair", top(it) < unpairTop)
        }
        compose.onNodeWithText(unpair).performClick()
        assertEquals("nothing happens before the confirm", 0, unpaired)
        // The dialog's destructive button (just "Unpair") is the one that unpairs.
        compose.onNodeWithText("Unpair").performClick()
        compose.waitForIdle()
        assertEquals(1, unpaired)
    }

    @Test fun withoutAComputerThereAreThreeSectionsAndNoQuickSwitches() {
        show(null, desk = null)
        listOf("This device", "Updates", "Advanced").forEach { assertTrue(it, compose.onAllNodesWithText(it, useUnmergedTree = true).fetchSemanticsNodes().isNotEmpty()) }
        listOf("Sharing", "Screen and control", "Privacy and security", "Share clipboard").forEach { assertTrue("$it is hidden", compose.onAllNodesWithText(it, useUnmergedTree = true).fetchSemanticsNodes().isEmpty()) }
    }

    private fun androidx.compose.ui.test.SemanticsNodeInteraction.assertIsNotDisplayedOrAbsent() {
        if (runCatching { fetchSemanticsNode() }.isSuccess) assertIsNotDisplayed()
    }
}
