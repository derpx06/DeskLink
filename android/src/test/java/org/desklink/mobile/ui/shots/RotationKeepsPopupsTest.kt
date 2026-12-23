/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.ui.shots

import android.net.Uri
import androidx.activity.ComponentActivity
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.hasClickAction
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.junit4.StateRestorationTester
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import org.desklink.mobile.plugins.folders.BucketEngine
import org.desklink.mobile.plugins.folders.BucketItem
import org.desklink.mobile.plugins.folders.BucketUi
import org.desklink.mobile.plugins.folders.BucketView
import org.desklink.mobile.plugins.folders.Phase
import org.desklink.mobile.plugins.notes.NotesListState
import org.desklink.mobile.plugins.notes.rememberNotesListState
import org.desklink.mobile.ui.compose.DeskLinkFixedTheme
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/** Turning the phone must not close a question or drop a selection. */
@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [34], qualifiers = "w412dp-h1200dp-xxhdpi")
class RotationKeepsPopupsTest {
    @get:Rule val compose = createAndroidComposeRule<ComponentActivity>()
    @After fun clear() = BucketEngine.setViewsForTest(emptyMap())

    private fun bucket(vararg items: BucketItem) =
        BucketEngine.setViewsForTest(mapOf("d1" to BucketView("d1", "tree", Phase.UP_TO_DATE, items.toList(), emptyList(), null, 10, false, false, null, null, false)))

    @Test fun aFilesQuestionStaysOpenAndGoesWithItsFile() {
        bucket(BucketItem("notes.docx", 10, 5, null, BucketItem.State.CONFLICT, Uri.parse("file:///b/notes.docx")))
        val turning = StateRestorationTester(compose)
        turning.setContent { DeskLinkFixedTheme(compose.activity, false) { BucketUi(compose.activity, isConnected = { true }).Screen("d1", onBack = {}) } }
        compose.onNode(hasText("notes.docx", substring = true) and hasClickAction()).performClick()
        compose.onNodeWithText("Changed on both").assertIsDisplayed()
        turning.emulateSavedInstanceStateRestore()
        compose.onNodeWithText("Changed on both").assertIsDisplayed()
        bucket()
        compose.waitForIdle()
        compose.onNodeWithText("Changed on both").assertDoesNotExist()
    }

    @Test fun selectedNotesStaySelected() {
        lateinit var state: NotesListState
        val turning = StateRestorationTester(compose)
        turning.setContent { state = rememberNotesListState(compose.activity) }
        compose.runOnIdle { state.select("a"); state.select("b") }
        turning.emulateSavedInstanceStateRestore()
        compose.runOnIdle {
            assertTrue(state.selecting)
            assertEquals(listOf("a", "b"), state.selected.toList())
        }
    }
}
