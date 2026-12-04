/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.ui.shots

import android.net.Uri
import androidx.activity.ComponentActivity
import androidx.compose.ui.test.assertCountEquals
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onAllNodesWithContentDescription
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import org.desklink.mobile.plugins.folders.BucketEngine
import org.desklink.mobile.plugins.folders.BucketUi
import org.desklink.mobile.plugins.share.TransferRecord
import org.desklink.mobile.ui.compose.DeskLinkFixedTheme
import org.desklink.mobile.ui.compose.screen.tabs.FilesTab
import org.desklink.mobile.ui.compose.screen.transfers.TransferActions
import org.junit.After
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/** On a tablet the file preview pane can be put away with its close button: the files then fill the window as a grid, and a tap on a card opens the preview again. */
@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [34], qualifiers = "w1280dp-h800dp-mdpi")
class FilesPreviewCloseTest {
    @get:Rule val compose = createAndroidComposeRule<ComponentActivity>()
    @After fun clear() = BucketEngine.setViewsForTest(emptyMap())

    private fun rec(name: String): TransferRecord {
        val f = java.io.File(compose.activity.cacheDir, name).also { it.writeBytes(ByteArray(4)) }
        return TransferRecord("id-$name", "d1", "manas-82xf", name, 4, false, System.currentTimeMillis() - 60_000, Uri.fromFile(f).toString(), null)
    }

    private fun shot(name: String) {
        val dir = java.io.File(System.getProperty("user.home"), ".cache/desklink-shots-files-grid").also { it.mkdirs() }
        val view = compose.activity.window.decorView
        val bitmap = android.graphics.Bitmap.createBitmap(view.width.coerceAtLeast(1), view.height.coerceAtLeast(1), android.graphics.Bitmap.Config.ARGB_8888)
        view.draw(android.graphics.Canvas(bitmap))
        java.io.File(dir, "$name.png").outputStream().use { bitmap.compress(android.graphics.Bitmap.CompressFormat.PNG, 100, it) }
    }

    @Test fun thePreviewCanBeClosedAndAnotherRowOpensItAgain() {
        BucketEngine.setViewsForTest(emptyMap())
        val files = listOf(rec("one.txt"), rec("two.txt"))
        compose.setContent {
            DeskLinkFixedTheme(compose.activity, false) {
                FilesTab(BucketUi(compose.activity, isConnected = { true }), "d1", "manas-82xf", null, files, 0, TransferActions({}, {}, {}, {}, {}, {}, {}))
            }
        }
        compose.waitForIdle()
        compose.onNodeWithContentDescription("Close preview").assertIsDisplayed()
        compose.onNodeWithContentDescription("Close preview").performClick()
        compose.waitForIdle()
        compose.onAllNodesWithContentDescription("Close preview").assertCountEquals(0)
        compose.onAllNodesWithText("Pick a file").assertCountEquals(0)
        compose.onNodeWithText("two.txt").assertIsDisplayed()
        shot("grid")
        compose.onNodeWithText("two.txt").performClick()
        compose.waitForIdle()
        compose.onNodeWithContentDescription("Close preview").assertIsDisplayed()
    }
}
