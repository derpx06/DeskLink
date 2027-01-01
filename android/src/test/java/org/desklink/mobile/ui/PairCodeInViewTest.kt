package org.desklink.mobile.ui

import androidx.activity.ComponentActivity
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithText
import org.desklink.mobile.ui.compose.DeskLinkTheme
import org.desklink.mobile.ui.compose.screen.pairing.PairCodeScreen
import org.desklink.mobile.ui.compose.screen.pairing.PairCodeState
import org.desklink.mobile.ui.compose.screen.pairing.PairStage
import org.junit.Assert.assertEquals
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/** "They match" is never offered while the code itself is out of view: on a phone on its side it was below the fold. */
@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE) // real letters: the stand-in ones are so small that everything fits
@Config(sdk = [34])
class PairCodeInViewTest {
    @get:Rule val compose = createAndroidComposeRule<ComponentActivity>()

    private fun codeAndButtonInView() {
        compose.setContent { DeskLinkTheme(compose.activity) { PairCodeScreen(PairCodeState("DESKLINK-WIN", "482913", PairStage.ASKED), {}, {}, {}) } }
        // The whole card, not its top edge: "displayed" is true of a card whose digits are cut off.
        val card = compose.onNodeWithContentDescription("4 8 2 9 1 3", substring = true).assertIsDisplayed().fetchSemanticsNode()
        assertEquals("the code card is cut off", card.size.height.toFloat(), card.boundsInRoot.height, 1f)
        compose.onNodeWithText("They match").assertIsDisplayed()
    }

    @Test @Config(qualifiers = "w411dp-h891dp-xxhdpi") fun upright() = codeAndButtonInView()
    @Test @Config(qualifiers = "w891dp-h411dp-land-xxhdpi") fun onItsSide() = codeAndButtonInView()
    @Test @Config(qualifiers = "w640dp-h360dp-land-xhdpi") fun aSmallPhoneOnItsSide() = codeAndButtonInView()
    @Test @Config(qualifiers = "w411dp-h420dp-xxhdpi") fun halfOfASplitScreen() = codeAndButtonInView()
}
