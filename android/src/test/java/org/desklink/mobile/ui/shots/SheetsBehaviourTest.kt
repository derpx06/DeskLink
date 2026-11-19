/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.ui.shots

import androidx.activity.ComponentActivity
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.hasText
import androidx.compose.runtime.getValue
import androidx.compose.runtime.setValue
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import org.desklink.mobile.ui.compose.DeskLinkFixedTheme
import org.desklink.mobile.ui.compose.components.AccessibilityDisclosureDialog
import org.desklink.mobile.ui.compose.components.ConfirmSendDialog
import org.desklink.mobile.ui.compose.components.FirstShareDialog
import org.desklink.mobile.ui.compose.components.PickComputerDialog
import org.desklink.mobile.ui.compose.components.ReplacePairingDialog
import org.desklink.mobile.ui.compose.components.UnpairDialog
import org.desklink.mobile.ui.compose.model.device.DeviceConnection
import org.desklink.mobile.ui.compose.screen.home.ComputerRow
import org.desklink.mobile.ui.compose.screen.home.ComputersContent
import org.desklink.mobile.ui.compose.screen.home.HomeActions
import org.desklink.mobile.ui.compose.screen.home.HomeState
import org.junit.Assert.assertEquals
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/**
 * What each sheet and dialog of the pairing, setup and share flows does when its buttons are pressed: literal labels, real clicks,
 * and the list of callbacks that fired. A dialog that destroys something (Unpair, Replace) does nothing until its coral button.
 */
@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [34], qualifiers = "w412dp-h900dp-xxhdpi")
class SheetsBehaviourTest {
    @get:Rule val compose = createAndroidComposeRule<ComponentActivity>()

    private fun show(content: @androidx.compose.runtime.Composable () -> Unit) = compose.setContent { DeskLinkFixedTheme(compose.activity, false) { content() } }

    @Test fun unpairNeedsItsConfirmAndCancelKeepsThePairing() {
        val log = mutableListOf<String>()
        show { UnpairDialog("arch-desk", onUnpair = { log += "unpair" }, onDismiss = { log += "dismiss" }) }
        compose.onNodeWithText("Unpair arch-desk?").assertIsDisplayed()
        assertEquals("nothing happens before a button", emptyList<String>(), log)
        compose.onNodeWithText("Cancel").performClick()
        assertEquals(listOf("dismiss"), log)
        compose.onNodeWithText("Unpair").performClick()
        assertEquals(listOf("dismiss", "unpair"), log)
    }

    @Test fun replacingAPairingNeedsItsConfirmAndCancelLeavesItAsItWas() {
        val log = mutableListOf<String>()
        show { ReplacePairingDialog("arch-desk", onReplace = { log += "replace" }, onCancel = { log += "cancel" }) }
        assertEquals(emptyList<String>(), log)
        compose.onNodeWithText("Cancel").performClick()
        assertEquals(listOf("cancel"), log)
    }

    @Test fun theFirstShareStartsUntickedAndDoneHandsOverExactlyWhatWasTicked() {
        val log = mutableListOf<String>()
        show { FirstShareDialog("arch-desk", onDone = { c, n -> log += "done c=$c n=$n" }, onDismiss = { log += "dismiss" }) }
        compose.onNodeWithText("Done").performClick()
        compose.onNodeWithText("Clipboard", substring = true).performClick()
        compose.onNodeWithText("Done").performClick()
        assertEquals(listOf("done c=false n=false", "done c=true n=false"), log)
    }

    @Test fun theAccessibilityDisclosureHasAgreeAndNoThanksAndNothingElse() {
        val log = mutableListOf<String>()
        show { AccessibilityDisclosureDialog(onAgree = { log += "agree" }, onDeny = { log += "deny" }) }
        compose.onNodeWithText("Let DeskLink use Accessibility?").assertIsDisplayed()
        compose.onNodeWithText("No thanks").performClick()
        compose.mainClock.advanceTimeBy(500) // Agree is armed after 400 ms
        compose.onNodeWithText("Agree").performClick()
        assertEquals(listOf("deny", "agree"), log)
    }

    @Test fun sendIsDeadUntilArmedThenSendsAndCancelAlwaysCancels() {
        val log = mutableListOf<String>()
        var armed by androidx.compose.runtime.mutableStateOf(false)
        show { ConfirmSendDialog("arch-desk", "hello there", armed, onSend = { log += "send" }, onCancel = { log += "cancel" }) }
        compose.onNodeWithText("hello there").assertIsDisplayed()
        compose.onNodeWithText("Send").performClick()
        assertEquals("a tap in the first moments sends nothing", emptyList<String>(), log)
        armed = true
        compose.waitForIdle()
        compose.onNodeWithText("Send").performClick()
        compose.onNodeWithText("Cancel").performClick()
        assertEquals(listOf("send", "cancel"), log)
    }

    @Test fun agreeOnTheAccessibilityDisclosureIsDeadUntilTheRealDelayHasPassed() {
        val log = mutableListOf<String>()
        compose.mainClock.autoAdvance = false
        show { AccessibilityDisclosureDialog(onAgree = { log += "agree" }, onDeny = { log += "deny" }) }
        compose.onNodeWithText("Agree").performClick()
        compose.mainClock.advanceTimeBy(org.desklink.mobile.ui.compose.components.SEND_TAP_DELAY_MS - 100)
        compose.onNodeWithText("Agree").performClick()
        assertEquals("a tap before 400 ms agrees to nothing", emptyList<String>(), log)
        compose.mainClock.advanceTimeBy(200)
        compose.onNodeWithText("Agree").performClick()
        assertEquals(listOf("agree"), log)
        compose.onNodeWithText("No thanks").performClick()
        assertEquals(listOf("agree", "deny"), log)
    }

    @Test fun theSendDialogArmsItselfAfterTheRealDelay() {
        val log = mutableListOf<String>()
        compose.mainClock.autoAdvance = false
        show { val armed = org.desklink.mobile.ui.compose.components.rememberArmed(); ConfirmSendDialog("arch-desk", "hi", armed, { log += "send" }, {}) }
        compose.onNodeWithText("Send").performClick()
        assertEquals(emptyList<String>(), log)
        compose.mainClock.advanceTimeBy(500)
        compose.onNodeWithText("Send").performClick()
        assertEquals(listOf("send"), log)
    }

    @Test fun theReplaceConfirmReplacesAndOnlyThat() {
        val log = mutableListOf<String>()
        show { ReplacePairingDialog("arch-desk", onReplace = { log += "replace" }, onCancel = { log += "cancel" }) }
        compose.onNodeWithText("Replace").performClick()
        assertEquals(listOf("replace"), log)
    }

    @Test fun pickingAComputerSendsToThatOneOnly() {
        val log = mutableListOf<String>()
        show { PickComputerDialog("the text", listOf("arch-desk", "office"), armed = true, onPick = { log += "pick $it" }, onCancel = { log += "cancel" }) }
        compose.onNodeWithText("Send to which computer?").assertIsDisplayed()
        compose.onNodeWithText("office").performClick()
        assertEquals(listOf("pick 1"), log)
    }

    private val state = HomeState("d1", "arch-desk", DeviceConnection.LOCAL, listOf(ComputerRow("d1", "arch-desk", DeviceConnection.LOCAL), ComputerRow("d2", "office-desk", DeviceConnection.OFFLINE)))

    private fun actions(log: MutableList<String>) = HomeActions(
        { log += "select $it" }, { log += "pair" }, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {},
    )

    @Test fun theComputersSheetSwitchesComputerOrPairsAnotherAndClosesBoth() {
        val log = mutableListOf<String>()
        show { ComputersContent(state, onDismiss = { log += "close" }, actions = actions(log)) }
        compose.onNodeWithText("Your computers").assertIsDisplayed()
        compose.onNodeWithText("office-desk").performClick()
        compose.onNodeWithText("Pair another computer").performClick()
        assertEquals(listOf("close", "select d2", "close", "pair"), log)
    }

    @Test fun theSelectedComputerIsMarkedSelectedForTalkBack() {
        show { ComputersContent(state, {}, actions(mutableListOf())) }
        compose.onNode(hasText("arch-desk", substring = true) and androidx.compose.ui.test.isSelected()).assertExists()
    }
}

/** At the largest text the first-share dialog's second checkbox and its last line sit below the fold: they are reached by scrolling. */
@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [34], qualifiers = "w412dp-h900dp-xxhdpi")
class FirstShareHugeTextTest {
    @get:Rule val compose = createAndroidComposeRule<ComponentActivity>()

    @org.junit.Before fun fontScale() = org.robolectric.RuntimeEnvironment.setFontScale(2.0f)

    @Test fun theSecondCheckboxAndTheLastLineAreReachableByScrolling() {
        val log = mutableListOf<String>()
        compose.setContent { DeskLinkFixedTheme(compose.activity, false) { FirstShareDialog("arch-desk", { c, n -> log += "c=$c n=$n" }, {}) } }
        compose.onNodeWithText("Notifications:", substring = true).performScrollTo().performClick()
        compose.onNodeWithText("Files and links are always sent", substring = true).performScrollTo().assertIsDisplayed()
        compose.onNodeWithText("Done").performClick()
        assertEquals(listOf("c=false n=true"), log)
    }
}
