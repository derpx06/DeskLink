/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.ui.onboarding

import androidx.activity.ComponentActivity
import androidx.compose.ui.test.assertHeightIsAtLeast
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.unit.dp
import org.desklink.mobile.ui.compose.DeskLinkFixedTheme
import org.desklink.mobile.ui.compose.screen.onboarding.OnboardingRoute
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [34], qualifiers = "w360dp-h780dp-xhdpi")
class OnboardingBehaviorTest {
    @get:Rule
    val compose = createAndroidComposeRule<ComponentActivity>()

    @Test
    fun replayedOnAPairedPhoneItEndsInDoneWithNothingToSkip() {
        var done = 0
        compose.setContent { DeskLinkFixedTheme(compose.activity, false) { OnboardingRoute(paired = true, onPair = { done++ }, onSkip = {}) } }
        compose.onNodeWithText("Your devices, together").assertExists()
        assertEquals(0, compose.onAllNodes(hasText("Explore first")).fetchSemanticsNodes().size)
        assertEquals(0, compose.onAllNodes(hasText("Pair with a computer")).fetchSemanticsNodes().size)
        repeat(2) { compose.onNodeWithText("Next").performClick(); compose.waitForIdle() }
        compose.onNodeWithText("Done").performClick()
        assertEquals(1, done)
    }

    @Test
    fun backGoesToThePageBefore() {
        compose.setContent { DeskLinkFixedTheme(compose.activity, false) { OnboardingRoute(paired = false, onPair = {}, onSkip = {}) } }
        compose.onNodeWithText("Next").performClick()
        compose.waitForIdle()
        compose.onNodeWithText("Everything within reach").assertExists()
        compose.runOnUiThread { compose.activity.onBackPressedDispatcher.onBackPressed() }
        compose.waitForIdle()
        compose.onNodeWithText("Your devices, together").assertExists()
    }

    @Test
    fun theWayOutIsFortyEightDpToTouchAndPinnedAboveTheWords() {
        compose.setContent { DeskLinkFixedTheme(compose.activity, false) { OnboardingRoute(paired = false, onPair = {}, onSkip = {}) } }
        val skip = compose.onNodeWithText("Explore first")
        skip.assertHeightIsAtLeast(48.dp)
        val skipTop = skip.fetchSemanticsNode().boundsInRoot.top
        val headlineTop = compose.onNodeWithText("Your devices, together").fetchSemanticsNode().boundsInRoot.top
        assertTrue("the header sits above the content", skipTop < headlineTop)
    }
}
