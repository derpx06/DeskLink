/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.ui.shots

import androidx.activity.ComponentActivity
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.ui.test.assertCountEquals
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onAllNodesWithContentDescription
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.performClick
import org.desklink.mobile.plugins.notes.NotesStore
import org.desklink.mobile.plugins.notes.NotesUi
import org.desklink.mobile.ui.compose.DeskLinkFixedTheme
import org.desklink.mobile.ui.compose.screen.tabs.NotesTab
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/** On a tablet the open note's own header has an expand button: the editor takes the whole width, and the same button puts the list back. */
@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [34], qualifiers = "w1280dp-h800dp-mdpi")
class NotesExpandTest {
    @get:Rule val compose = createAndroidComposeRule<ComponentActivity>()

    @Test fun theEditorExpandsToTheFullWidthAndComesBack() {
        val ctx = compose.activity
        NotesStore.with(ctx) { s -> s.notes.clear(); s.snippets.clear(); Unit to true }
        NotesStore.newNote(ctx, "Quiz prep", "Chapters 4 to 7")
        compose.setContent {
            DeskLinkFixedTheme(ctx, false) {
                val editing = remember { mutableStateOf<String?>(NotesStore.notes(ctx).first().id) }
                NotesTab(remember { NotesUi(ctx, editing) }, ctx, "manas-82xf", clipboardOn = true, onClipboard = {}, onSendClipboard = {}, onMessage = {})
            }
        }
        compose.waitForIdle()
        compose.onAllNodesWithContentDescription("Show the list again").assertCountEquals(0)
        compose.onNodeWithContentDescription("Expand the note to the full width").assertIsDisplayed()
        compose.onNodeWithContentDescription("Expand the note to the full width").performClick()
        compose.waitForIdle()
        compose.onNodeWithContentDescription("Show the list again").assertIsDisplayed()
        compose.onAllNodesWithContentDescription("Expand the note to the full width").assertCountEquals(0)
        compose.onNodeWithContentDescription("Show the list again").performClick()
        compose.waitForIdle()
        compose.onNodeWithContentDescription("Expand the note to the full width").assertIsDisplayed()
    }
}
