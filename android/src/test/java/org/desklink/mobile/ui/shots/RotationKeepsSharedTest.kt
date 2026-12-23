/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.ui.shots

import android.content.Intent
import androidx.compose.ui.test.junit4.createEmptyComposeRule
import androidx.compose.ui.test.onNodeWithText
import androidx.test.core.app.ActivityScenario
import androidx.test.core.app.ApplicationProvider
import org.desklink.mobile.R
import org.desklink.mobile.plugins.notes.NotesActivity
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/** What another app shared must not vanish because the phone was turned while DeskLink was asking about it. */
@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [34], qualifiers = "w412dp-h1200dp-xxhdpi")
class RotationKeepsSharedTest {
    @get:Rule val compose = createEmptyComposeRule()

    @Test fun sharedTextIsStillAskedAboutAfterATurn() {
        val context = ApplicationProvider.getApplicationContext<android.content.Context>()
        val intent = Intent(context, NotesActivity::class.java).setAction(Intent.ACTION_SEND).setType("text/plain").putExtra(Intent.EXTRA_TEXT, "Milk and eggs")
        ActivityScenario.launch<NotesActivity>(intent).use { scenario ->
            val question = context.getString(R.string.notes_confirm_save_title)
            compose.onNodeWithText(question).assertExists()
            scenario.recreate()
            compose.onNodeWithText(question).assertExists()
            compose.onNodeWithText("Milk and eggs", substring = true).assertExists()
        }
    }
}
