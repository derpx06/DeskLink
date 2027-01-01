/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.ui.onboarding

import org.desklink.mobile.ui.shots.scrollIntoLazyList
import androidx.activity.ComponentActivity
import androidx.compose.runtime.getValue
import androidx.compose.runtime.setValue
import androidx.compose.ui.test.hasClickAction
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performSemanticsAction
import androidx.compose.ui.test.performScrollTo
import org.desklink.mobile.R
import org.desklink.mobile.ui.compose.DeskLinkFixedTheme
import org.desklink.mobile.ui.compose.model.device.DeviceConnection
import org.desklink.mobile.ui.compose.screen.guide.Guide
import org.desklink.mobile.ui.compose.screen.guide.GuideAction
import org.desklink.mobile.ui.compose.screen.guide.GuideScreen
import org.desklink.mobile.ui.compose.screen.guide.GuideStatus
import org.desklink.mobile.ui.compose.screen.home.Blocker
import org.desklink.mobile.ui.compose.screen.home.ComputerRow
import org.desklink.mobile.ui.compose.screen.home.HomeActions
import org.desklink.mobile.ui.compose.screen.home.HomeOffers
import org.desklink.mobile.ui.compose.screen.home.HomeState
import org.desklink.mobile.ui.compose.screen.home.PaletteModel
import org.desklink.mobile.ui.compose.screen.home.PaletteScreen
import org.desklink.mobile.ui.compose.screen.onboarding.Welcome
import org.desklink.mobile.ui.compose.screen.onboarding.OnboardingRoute
import org.desklink.mobile.ui.compose.screen.onboarding.StayConnectedScreen
import org.desklink.mobile.ui.compose.screen.pairing.WelcomeScreen
import org.desklink.mobile.ui.compose.screen.settings.SettingsActions
import org.desklink.mobile.ui.compose.screen.settings.SettingsTab
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/** The first screen, the tour and the "Get started" guide: their words, where they lead, and every way into the guide. */
@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [34], qualifiers = "w360dp-h780dp-xhdpi")
class GuideAndGlanceTest {
    @get:Rule
    val compose = createAndroidComposeRule<ComponentActivity>()

    private fun s(id: Int) = compose.activity.getString(id)

    // ---- words -----------------------------------------------------------------------------------------------

    /** The desk's src/window/onboarding.rs pins the same lines: the two apps tell one story. */
    @Test
    fun theFirstScreenSaysWhatTheDeskSays() {
        assertEquals("Welcome to DeskLink", s(R.string.ob_glance_kicker))
        assertEquals("Your devices, together", s(R.string.ob_glance_title))
        assertEquals("Start in 3 steps", s(R.string.ob_glance_steps))
        assertEquals(listOf("Install DeskLink on both", "Pair once with a code", "Done: they connect on their own"), Welcome.steps.map(::s))
        assertEquals("No account. Only your paired devices can connect.", s(R.string.ob_glance_private))
    }

    @Test
    fun theGuideCardsAreTheDesksInTheSameOrder() {
        assertEquals("Get started", s(R.string.guide_title))
        assertEquals("What you can do, and how.", s(R.string.guide_subtitle))
        assertEquals(
            listOf(
                "Pair a computer", "Send a file", "Copy on one, paste on the other", "See your computer's screen on the phone",
                "Use the phone as a second screen", "Share your phone's screen to the computer", "Phone notifications on the computer",
                "Terminals on both", "Notes on both", "Find my phone", "Lock and unlock", "Glide: the mouse moves onto the phone",
                "Widgets and Quick Settings tiles", "Top-bar menu", "Can't connect?",
            ),
            Guide.cards.map { compose.activity.getString(it.title, "x", "computer", "Computer") },
        )
    }

    /** Words a person new to DeskLink should never meet on these screens (and nothing about working away from home: off this release). */
    @Test
    fun theNewScreensUseNoJargon() {
        val banned = Regex(
            "\\b(webrtc|tls|relay|turn server|stun|ice|peer|daemon|protocol|plugin|packet|mdns|lan|ssh|api|fingerprint|certificate|away from home|anywhere|internet)\\b",
            RegexOption.IGNORE_CASE,
        )
        val ours = R.string::class.java.fields.filter { f -> listOf("ob_glance_", "ob_welcome_", "ob_stay_", "guide_").any { f.name.startsWith(it) } && f.name != "guide_keywords" }
        assertTrue(ours.size > 40)
        ours.forEach { f ->
            val text = s(f.getInt(null))
            assertTrue("${f.name}: \"$text\"", !banned.containsMatchIn(text))
        }
    }

    // ---- first run: one welcome -> pairing ------------------------------------------------------------------

    @Test
    fun theFirstRunIsThreePagesThatEndInPairing() {
        var paired = 0
        var skipped = 0
        compose.setContent { DeskLinkFixedTheme(compose.activity, false) { OnboardingRoute(paired = false, onPair = { paired++ }, onSkip = { skipped++ }) } }
        compose.onNodeWithText("Your devices, together").assertExists()
        assertEquals("not before the last page", 0, compose.onAllNodes(hasText("Pair with a computer")).fetchSemanticsNodes().size)
        compose.onNodeWithText("Next").performClick()
        compose.waitForIdle()
        compose.onNodeWithText("Everything within reach").assertExists()
        compose.onNodeWithText("Next").performClick()
        compose.waitForIdle()
        compose.onNodeWithText("Start in 3 steps").assertExists()
        // One primary button.
        assertEquals(1, compose.onAllNodes(hasText("Pair with a computer") and hasClickAction()).fetchSemanticsNodes().size)
        compose.onNodeWithText("Pair with a computer").performClick()
        assertEquals(1, paired)
        assertEquals(0, skipped)
    }

    @Test
    fun exploreFirstLeavesTheWelcome() {
        var skipped = 0
        compose.setContent { DeskLinkFixedTheme(compose.activity, false) { OnboardingRoute(paired = false, onPair = {}, onSkip = { skipped++ }) } }
        compose.onNodeWithText("Explore first").performClick()
        assertEquals(1, skipped)
    }

    @Test
    fun theWelcomeAsksForNothing() {
        // Pairing asks for notifications, the scan screen for the camera, each feature for its own: no permission row here.
        compose.setContent { DeskLinkFixedTheme(compose.activity, false) { OnboardingRoute(paired = false, onPair = {}, onSkip = {}) } }
        listOf("Allow", "Allow all", "Camera", "Contacts", "Notification access").forEach {
            assertEquals(it, 0, compose.onAllNodes(hasText(it)).fetchSemanticsNodes().size)
        }
    }

    // ---- the guide ---------------------------------------------------------------------------------------------

    private val ready = HomeState("d1", "arch-desk", DeviceConnection.LOCAL, listOf(ComputerRow("d1", "arch-desk", DeviceConnection.LOCAL)))

    @Test
    fun everyActionHasACardAndEveryCardCanBeActedOnOrSaysWhere() {
        val used = Guide.cards.mapNotNull { it.action }.toSet() + GuideAction.WIFI // the trouble card's second button
        assertEquals(GuideAction.entries.toSet(), used)
        Guide.cards.forEach { assertTrue(it.id, (it.button != null && it.action != null) || it.atComputer) }
    }

    @Test
    fun beforePairingEveryCardThatNeedsAComputerSaysSoAndOffersPairing() {
        Guide.cards.forEach { card -> assertEquals(card.id, card.needsComputer, Guide.status(card, null) == GuideStatus.NeedsPair) }
        val actions = mutableListOf<GuideAction>()
        compose.setContent { DeskLinkFixedTheme(compose.activity, false) { GuideScreen(null, onBack = {}, onAction = { actions += it }) } }
        val needing = Guide.cards.count { it.needsComputer }
        assertEquals(needing, compose.onAllNodesWithText("Pair a computer first.").fetchSemanticsNodes().size)
        val buttons = compose.onAllNodes(hasText("Pair a computer") and hasClickAction())
        repeat(buttons.fetchSemanticsNodes().size) { buttons[it].performSemanticsAction(androidx.compose.ui.semantics.SemanticsActions.OnClick) }
        assertTrue(actions.isNotEmpty() && actions.all { it == GuideAction.PAIR })
    }

    @Test
    fun withAComputerEveryCardsButtonDoesItsAction() {
        val actions = mutableListOf<GuideAction>()
        compose.setContent { DeskLinkFixedTheme(compose.activity, false) { GuideScreen(ready, onBack = {}, onAction = { actions += it }) } }
        val labels = listOf(
            "Pair another computer", "Send a file", "Send clipboard", "Open Computer screen", "Share this screen", "Notification settings",
            "Open terminals", "New note", "Ring your computer", "Lock your computer", "Glide settings", "Add a tile", "Look again", "Wi-Fi settings",
        )
        labels.forEach { label ->
            val nodes = compose.onAllNodes(hasText(label) and hasClickAction())
            repeat(nodes.fetchSemanticsNodes().size) { nodes[it].performSemanticsAction(androidx.compose.ui.semantics.SemanticsActions.OnClick) }
        }
        assertEquals(GuideAction.entries.toSet(), actions.toSet())
        assertEquals("Computer screen and Extend both open Computer screen", 2, actions.count { it == GuideAction.DESK_SCREEN })
    }

    @Test
    fun aCardHomeCannotRunNowSaysWhyAndOffersTheFix() {
        val blocked = ready.copy(offers = HomeOffers(ring = false, why = mapOf(PaletteModel.Action.RING to Blocker.PHONE_OFF)))
        var asked: Pair<String, Blocker>? = null
        compose.setContent { DeskLinkFixedTheme(compose.activity, false) { GuideScreen(blocked, onBack = {}, onAction = {}, onBlocked = { card, _, b -> asked = card.id to b }) } }
        compose.onNodeWithText("Find my phone is turned off on this device.").performScrollTo().assertExists()
        compose.onNode(hasText("Turn on") and hasClickAction()).performScrollTo().performClick()
        assertEquals("find" to Blocker.PHONE_OFF, asked)
    }

    // ---- every way in --------------------------------------------------------------------------------------------

    @Test
    fun theFindAnythingPaletteOpensTheGuide() {
        assertTrue(PaletteModel.Action.GUIDE in PaletteModel.offeredActions(ready))
        var opened = 0
        val actions = HomeActions({}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, onGuide = { opened++ })
        compose.setContent { DeskLinkFixedTheme(compose.activity, false) { PaletteScreen(ready, actions, onClose = {}, onSendLink = {}) } }
        compose.scrollIntoLazyList(androidx.compose.ui.test.hasText("Get started guide"))
        compose.onNodeWithText("Get started guide").performScrollTo().performClick()
        assertEquals(1, opened)
    }

    @Test
    fun settingsOpensTheGuide() {
        var opened = 0
        val noop = SettingsActions(onPhoneClipboard = {}, onPhoneNotifications = {}, onDeskSetting = { _, _ -> }, onPhoneMedia = {}, onUnpair = {}, onEncryptionInfo = {}, onRecreate = {}, onMessage = {})
        compose.setContent {
            DeskLinkFixedTheme(compose.activity, false) {
                SettingsTab(desk = null, actions = noop, route = null, onOpen = {}, onBack = {}, waitingPermissions = 0, about = {}, onGuide = { opened++ })
            }
        }
        compose.onNodeWithText("Get started guide").performScrollTo().performClick()
        assertEquals(1, opened)
    }

    @Test
    fun settingsOpensAboutAndGitHubFromItsOwnList() {
        var opened: String? = null
        val noop = SettingsActions(onPhoneClipboard = {}, onPhoneNotifications = {}, onDeskSetting = { _, _ -> }, onPhoneMedia = {}, onUnpair = {}, onEncryptionInfo = {}, onRecreate = {}, onMessage = {})
        compose.setContent {
            DeskLinkFixedTheme(compose.activity, false) {
                SettingsTab(desk = null, actions = noop, route = null, onOpen = { opened = it }, onBack = {}, waitingPermissions = 0, about = {})
            }
        }
        compose.onNodeWithText("About").performScrollTo().performClick()
        assertEquals(org.desklink.mobile.ui.compose.screen.settings.SettingsPage.ABOUT, opened)
        compose.onNodeWithText("Star on GitHub").performScrollTo().performClick()
        assertEquals("https://github.com/derpx06/DeskLink", org.robolectric.Shadows.shadowOf(compose.activity).nextStartedActivity.dataString)
    }

    @Test
    fun welcomeAndTheChecklistAfterPairingOpenTheGuide() {
        var opened = 0
        var screen by androidx.compose.runtime.mutableStateOf(0)
        compose.setContent {
            DeskLinkFixedTheme(compose.activity, false) {
                if (screen == 0) WelcomeScreen(onPair = {}, onSettings = {}, onGuide = { opened++ })
                else StayConnectedScreen("arch-desk", emptyList(), onSeeWhatYouCanDo = { opened++ }) {}
            }
        }
        compose.onNodeWithText("Get started guide").performClick()
        screen = 1
        compose.onNodeWithText("See what you can do").performScrollTo().performClick()
        assertEquals(2, opened)
    }
}
