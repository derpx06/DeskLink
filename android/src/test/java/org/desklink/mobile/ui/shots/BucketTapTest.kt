/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.ui.shots

import android.net.Uri
import androidx.activity.ComponentActivity
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.hasClickAction
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performTouchInput
import androidx.compose.ui.test.longClick
import org.desklink.mobile.plugins.folders.BucketCommands
import org.desklink.mobile.plugins.folders.BucketEngine
import org.desklink.mobile.plugins.folders.BucketItem
import org.desklink.mobile.plugins.folders.BucketUi
import org.desklink.mobile.plugins.folders.BucketView
import org.desklink.mobile.plugins.folders.Phase
import org.desklink.mobile.ui.compose.DeskLinkFixedTheme
import org.junit.After
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/** The tap path of a Bucket file: it opens something or says why, and a long press is the menu with every action. */
@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [34], qualifiers = "w412dp-h1200dp-xxhdpi")
class BucketTapTest {
    @get:Rule val compose = createAndroidComposeRule<ComponentActivity>()
    @After fun clear() = BucketEngine.setViewsForTest(emptyMap())

    private val commands = object : BucketCommands {
        override fun syncNow(deviceId: String) = Unit
        override fun setPaused(deviceId: String, paused: Boolean) = Unit
        override fun turnOff(deviceId: String) = Unit
        override fun resolve(deviceId: String, path: String, how: BucketEngine.Resolve) = Unit
    }
    private val pdf = "Module2_Electro Analytical Techniques.pdf"

    private fun show(item: BucketItem) {
        BucketEngine.setViewsForTest(mapOf("d1" to BucketView("d1", "tree", Phase.UP_TO_DATE, listOf(item), emptyList(), null, 10, false, false, null, null, false)))
        compose.setContent {
            DeskLinkFixedTheme(compose.activity, false) { BucketUi(compose.activity, isConnected = { true }, commands = commands).Screen("d1", onBack = {}) }
        }
    }

    private fun tile() = compose.onNode(hasText(pdf, substring = true) and hasClickAction())

    @Test fun aTapOnAFileNotYetOnThisDeviceSaysSoInsteadOfOpeningAMenu() {
        show(BucketItem(pdf, 10, 5, null, BucketItem.State.WAITING, null))
        tile().performClick()
        compose.onNodeWithText("is not on this device yet", substring = true).assertIsDisplayed()
        compose.onNodeWithText("Try again").assertIsDisplayed()
        compose.onNodeWithText("Wait").assertIsDisplayed()
    }

    @Test fun aTapOnAPdfOnThisDeviceOpensThePreviewAndAFileThatCannotBeReadSaysSo() {
        show(BucketItem(pdf, 10, 5, null, BucketItem.State.SYNCED, Uri.parse("file:///nonexistent/$pdf")))
        tile().performClick()
        compose.waitUntil(5_000) { compose.onAllNodes(hasText("This file cannot be shown here.")).fetchSemanticsNodes().isNotEmpty() }
        compose.onNodeWithText("Open with…").assertIsDisplayed()
    }

    @Test fun aLongPressShowsTheMenuWithEveryAction_evenForAFileNotYetHere() {
        show(BucketItem(pdf, 10, 5, null, BucketItem.State.WAITING, null))
        tile().performTouchInput { longClick() }
        for (label in listOf("Open", "Open with…", "Share", "Save a copy", "Select", "Rename", "Remove from both")) {
            compose.onNodeWithText(label).assertIsDisplayed()
        }
    }
}
