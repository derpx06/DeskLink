/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.ui.shots

import android.net.Uri
import androidx.activity.ComponentActivity
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import org.desklink.mobile.plugins.folders.BucketCommands
import org.desklink.mobile.plugins.folders.BucketEngine
import org.desklink.mobile.plugins.folders.BucketItem
import org.desklink.mobile.plugins.folders.BucketUi
import org.desklink.mobile.plugins.folders.BucketView
import org.desklink.mobile.plugins.folders.Phase
import org.desklink.mobile.ui.compose.DeskLinkFixedTheme
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/** The Bucket screen's menu (now only here, no longer on the Files tab's row) and the "Changed on both" choices reach the engine. */
@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [34], qualifiers = "w412dp-h1200dp-xxhdpi")
class BucketMenuTest {
    @get:Rule val compose = createAndroidComposeRule<ComponentActivity>()
    @After fun clear() = BucketEngine.setViewsForTest(emptyMap())

    private val calls = mutableListOf<String>()
    private val commands = object : BucketCommands {
        override fun syncNow(deviceId: String) { calls += "sync $deviceId" }
        override fun setPaused(deviceId: String, paused: Boolean) { calls += "paused $deviceId $paused" }
        override fun turnOff(deviceId: String) { calls += "off $deviceId" }
        override fun resolve(deviceId: String, path: String, how: BucketEngine.Resolve) { calls += "resolve $deviceId $path $how" }
    }

    private fun item(name: String, state: BucketItem.State = BucketItem.State.SYNCED) = BucketItem(name, 10, 5, null, state, Uri.parse("file:///b/$name"))

    private fun show(paused: Boolean = false, items: List<BucketItem> = listOf(item("a.docx"))) {
        BucketEngine.setViewsForTest(mapOf("d1" to BucketView("d1", "tree", Phase.UP_TO_DATE, items, emptyList(), null, 10, false, false, null, null, paused)))
        compose.setContent {
            DeskLinkFixedTheme(compose.activity, false) { BucketUi(compose.activity, isConnected = { true }, commands = commands).Screen("d1", onBack = {}) }
        }
    }

    @Test fun syncNowTurnOffAndPauseAreAskedForThisDevice() {
        show()
        compose.onNodeWithContentDescription("More Bucket options").performClick()
        compose.onNodeWithText("Sync now").performClick()
        compose.onNodeWithContentDescription("More Bucket options").performClick()
        compose.onNodeWithText("Pause sync").performClick()
        compose.onNodeWithContentDescription("More Bucket options").performClick()
        compose.onNodeWithText("Turn off the Bucket").performClick()
        assertEquals(listOf("sync d1", "paused d1 true", "off d1"), calls)
    }

    @Test fun aPausedBucketOffersResumeAndResumes() {
        show(paused = true)
        compose.onNodeWithContentDescription("More Bucket options").performClick()
        compose.onNodeWithText("Resume").performClick()
        assertEquals(listOf("paused d1 false"), calls)
    }

    @Test fun theThreeConflictChoicesResolveThatFile() {
        show(items = listOf(item("meeting-notes.docx", BucketItem.State.CONFLICT)))
        for (label in listOf("Keep both", "Keep this device's", "Keep your computer's")) {
            compose.onNode(hasText("meeting-notes.docx", substring = true) and androidx.compose.ui.test.hasClickAction()).performClick()
            compose.onNodeWithText("Changed on both").assertIsDisplayed()
            compose.onNodeWithText(label, substring = true).performClick()
        }
        assertEquals(
            listOf("resolve d1 meeting-notes.docx BOTH", "resolve d1 meeting-notes.docx PHONE", "resolve d1 meeting-notes.docx DESK"),
            calls,
        )
    }
}
