/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.ui.shots

import androidx.activity.ComponentActivity
import androidx.compose.runtime.getValue
import androidx.compose.runtime.setValue
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.semantics.getOrNull
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.assertIsNotEnabled
import androidx.compose.ui.test.hasClickAction
import androidx.compose.ui.test.hasContentDescription
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onAllNodesWithContentDescription
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import org.desklink.mobile.R
import org.desklink.mobile.ui.QrScanFlow
import org.desklink.mobile.ui.about.AboutData
import org.desklink.mobile.ui.about.AboutPerson
import org.desklink.mobile.ui.compose.DeskLinkFixedTheme
import org.desklink.mobile.ui.compose.screen.about.AboutScreen
import org.desklink.mobile.ui.compose.screen.onboarding.OnboardingScreen
import org.desklink.mobile.ui.compose.screen.onboarding.StayConnectedScreen
import org.desklink.mobile.ui.compose.screen.pairing.NearbyComputer
import org.desklink.mobile.ui.compose.screen.pairing.PairCodeScreen
import org.desklink.mobile.ui.compose.screen.pairing.PairCodeState
import org.desklink.mobile.ui.compose.screen.pairing.PairStage
import org.desklink.mobile.ui.compose.screen.pairing.ScanScreen
import org.desklink.mobile.ui.compose.screen.pairing.WelcomeScreen
import org.desklink.mobile.ui.compose.screen.settings.PermissionRow
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/**
 * What the first-run and pairing screens do when pressed, and what kind of control each row carries. Literal labels, real clicks,
 * the callbacks that fired.
 */
@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [34], qualifiers = "w412dp-h1600dp-xxhdpi")
class FlowsBehaviourTest {
    @get:Rule val compose = createAndroidComposeRule<ComponentActivity>()

    private fun show(content: @androidx.compose.runtime.Composable () -> Unit) = compose.setContent { DeskLinkFixedTheme(compose.activity, false) { content() } }

    private fun row(id: String, title: String, granted: Boolean, unknown: Boolean = false, blocked: Boolean = false, log: MutableList<String> = mutableListOf()) =
        PermissionRow(R.drawable.sym_notifications, title, "what $title is for", granted, unknown, id = id, blocked = blocked) { log += "allow $id" }

    @Test fun everyStayConnectedRowHasOneControlAnAllowButtonOrAnOnPillAndNeverASwitch() {
        val log = mutableListOf<String>()
        val rows = listOf(
            row("battery", "Unrestricted battery", granted = true, log = log),
            row("oem", "Keep DeskLink running", granted = false, unknown = true, log = log),
        )
        show { StayConnectedScreen("arch-desk", rows, onDone = { log += "done" }) }
        val switches = compose.onAllNodes(androidx.compose.ui.test.isToggleable()).fetchSemanticsNodes() +
            compose.onAllNodes(androidx.compose.ui.test.SemanticsMatcher("is a switch") { it.config.getOrNull(SemanticsProperties.Role) == Role.Switch }).fetchSemanticsNodes()
        assertEquals("no row is a switch", 0, switches.size)
        compose.onNodeWithContentDescription("On Unrestricted battery").assertIsDisplayed()
        assertTrue("the On pill is a state, not a button", compose.onAllNodes(hasContentDescription("On Unrestricted battery") and hasClickAction()).fetchSemanticsNodes().isEmpty())
        compose.onNodeWithContentDescription("Open Keep DeskLink running").performClick()
        assertEquals(listOf("allow oem"), log)
    }

    @Test fun stayConnectedHasOnePrimaryActionForWhatIsNextAndSkipUntilAllIsOn() {
        val log = mutableListOf<String>()
        show {
            StayConnectedScreen("arch-desk", listOf(row("battery", "Unrestricted battery", granted = false, log = log), row("oem", "Keep DeskLink running", granted = false, unknown = true, log = log)), onDone = { log += "done" })
        }
        compose.onNodeWithText("Stay connected").assertExists()
        assertEquals(1, compose.onAllNodes(hasText("Allow background running") and hasClickAction()).fetchSemanticsNodes().size)
        compose.onNodeWithText("Allow background running").performClick()
        compose.onNodeWithText("Skip").performClick()
        assertEquals("the primary asks for the first thing missing; Skip leaves", listOf("allow battery", "done"), log)
    }

    @Test fun stayConnectedEndsInDoneWithNothingToSkipOnceAllIsOn() {
        val log = mutableListOf<String>()
        show { StayConnectedScreen("arch-desk", listOf(row("battery", "Unrestricted battery", granted = true), row("oem", "Keep DeskLink running", granted = true)), onDone = { log += "done" }) }
        assertEquals(0, compose.onAllNodes(hasText("Skip")).fetchSemanticsNodes().size)
        assertEquals(0, compose.onAllNodes(hasText("Allow background running")).fetchSemanticsNodes().size)
        compose.onNodeWithText("Done").performClick()
        assertEquals(listOf("done"), log)
    }

    @Test fun theFirstRunIsOneScreenWithOnePrimaryPairButtonAndAWayOut() {
        val log = mutableListOf<String>()
        show { OnboardingScreen(paired = false, onPair = { log += "pair" }, onSkip = { log += "skip" }, onInstall = { log += "install" }) }
        assertEquals(1, compose.onAllNodes(hasText("Pair with a computer") and hasClickAction()).fetchSemanticsNodes().size)
        assertEquals("no pager, no Next", 0, compose.onAllNodes(hasText("Next")).fetchSemanticsNodes().size)
        compose.onNodeWithText("Send it the install link").performClick()
        compose.onNodeWithText("Explore first").performClick()
        compose.onNodeWithText("Pair with a computer").performClick()
        assertEquals(listOf("install", "skip", "pair"), log)
    }

    @Test fun theWelcomeHasOnePrimaryPairButtonAndItsLinks() {
        val log = mutableListOf<String>()
        show { WelcomeScreen(onPair = { log += "pair" }, onSettings = { log += "settings" }, onGuide = { log += "guide" }) }
        compose.onNodeWithText("Your devices,\nworking as one.").assertExists()
        assertEquals(1, compose.onAllNodes(hasText("Pair with a computer") and hasClickAction()).fetchSemanticsNodes().size)
        compose.onNodeWithContentDescription("Settings").performClick()
        compose.onNodeWithText("Get started guide").performClick()
        compose.onNodeWithText("Pair with a computer").performClick()
        assertEquals(listOf("settings", "guide", "pair"), log)
    }

    @Test fun theScanScreenPairsANearbyComputerTypesAnAddressAndCloses() {
        val log = mutableListOf<String>()
        show {
            ScanScreen(
                listOf(NearbyComputer("d1", "arch-desk")), camera = false, onAllowCamera = { log += "camera" }, onCode = {},
                onPairNearby = { log += "pair $it" }, onClose = { log += "close" }, onTypeAddress = { log += "address" },
            )
        }
        compose.onNodeWithContentDescription("Pair with arch-desk").performClick()
        compose.onNodeWithText("Type the computer's address instead").performClick()
        compose.onNodeWithText("Allow camera").performClick()
        compose.onNodeWithContentDescription("Close").performClick()
        assertEquals(listOf("pair d1", "address", "camera", "close"), log)
    }

    /** After "Type its address" the person comes back here: the computer they reached is offered to pair, by its kind. */
    @Test fun theChooseStepOffersANearbyComputerToPair() {
        val log = mutableListOf<String>()
        show {
            org.desklink.mobile.ui.compose.screen.pairing.PairChooseScreen(
                onScan = {}, onType = {}, onShowCode = {}, onBack = {},
                nearby = listOf(NearbyComputer("d1", "arch-desk")), onPairNearby = { log += "pair $it" },
            )
        }
        compose.onNodeWithText("Pair with arch-desk").performScrollTo().performClick()
        assertEquals(listOf("pair d1"), log)
    }

    @Test fun aScanFailureIsSaidInALiveRegionAndScanAgainRestartsIt() {
        val log = mutableListOf<String>()
        show {
            ScanScreen(emptyList(), camera = true, scanning = false, stopped = QrScanFlow.State.Stopped("That is not a DeskLink code."), onRescan = { log += "again" }, onAllowCamera = {}, onCode = {}, onPairNearby = {}, onClose = {})
        }
        val node = compose.onNodeWithText("That is not a DeskLink code.").fetchSemanticsNode()
        assertEquals(androidx.compose.ui.semantics.LiveRegionMode.Assertive, node.config.getOrNull(SemanticsProperties.LiveRegion))
        compose.onNodeWithText("Scan again").performClick()
        assertEquals(listOf("again"), log)
    }

    @Test fun theCodeScreenAsksThenMatchesOrCancels() {
        val log = mutableListOf<String>()
        show { PairCodeScreen(PairCodeState("arch-desk", "482913", PairStage.ASKED), onCancel = { log += "cancel" }, onMatch = { log += "match" }, onRequest = { log += "request" }) }
        compose.onNodeWithText("They match").performClick()
        compose.onNodeWithText("They don't").performClick()
        assertEquals(listOf("match", "cancel"), log)
    }

    @Test fun theCodeScreenAfterARefusalOffersToRequestAgainAndWhileWaitingOffersOnlyCancel() {
        val log = mutableListOf<String>()
        var stage by androidx.compose.runtime.mutableStateOf(PairStage.IDLE)
        show { PairCodeScreen(PairCodeState("arch-desk", null, stage), onCancel = { log += "cancel" }, onMatch = {}, onRequest = { log += "request" }) }
        compose.onNodeWithText("Request pairing").performClick()
        stage = PairStage.WAITING
        compose.waitForIdle()
        assertEquals(0, compose.onAllNodes(hasText("Request pairing") or hasText("They match")).fetchSemanticsNodes().size)
        compose.onNodeWithText("Cancel").performClick()
        assertEquals(listOf("request", "cancel"), log)
    }

    private val about = AboutData(
        name = "DeskLink", icon = R.drawable.desklink_mark, versionName = "0.3.0", build = "20300", developer = "derpx06",
        developerURL = "https://github.com/derpx06", bugURL = "https://example.org/bugs", sourceCodeURL = "https://example.org/src",
        privacyURL = "https://example.org/privacy", upstreamAuthors = listOf(AboutPerson("KDE Connect author", R.string.developer)),
    )

    @Test fun aboutKeepsEveryRowItHadAndEachDoesItsThing() {
        val log = mutableListOf<String>()
        show { AboutScreen(about, onOpenUrl = { log += it }, onCopyDetails = { log += "copy" }, onLicensesClicked = { log += "licenses" }, onReplayTour = { log += "tour" }) }
        compose.onNodeWithText("Report a problem").performScrollTo().performClick()
        compose.onNodeWithText("Licenses").performScrollTo().performClick()
        compose.onNodeWithText("Welcome screen").performScrollTo().performClick()
        compose.onNodeWithText("Privacy policy").performScrollTo().performClick()
        assertEquals(listOf("https://example.org/bugs", "licenses", "tour", "https://example.org/privacy"), log)
        // The credits stay, and the sentence that DeskLink is not made or endorsed by KDE.
        compose.onNodeWithText("Based on KDE Connect", substring = true).performScrollTo().assertExists()
        compose.onNodeWithText("not made or endorsed", substring = true).performScrollTo().assertExists()
    }
}
