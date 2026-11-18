/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.ui.shots

import android.net.Uri
import androidx.activity.ComponentActivity
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.assertCountEquals
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollToNode
import androidx.compose.ui.test.hasText
import org.desklink.mobile.plugins.folders.BucketEngine
import org.desklink.mobile.plugins.folders.BucketItem
import org.desklink.mobile.plugins.folders.BucketUi
import org.desklink.mobile.plugins.folders.BucketView
import org.desklink.mobile.plugins.folders.Phase
import org.desklink.mobile.plugins.share.TransferRecord
import org.desklink.mobile.ui.compose.DeskLinkFixedTheme
import org.desklink.mobile.ui.compose.screen.tabs.FilesTab
import org.desklink.mobile.ui.compose.screen.transfers.LiveTransfer
import org.desklink.mobile.ui.compose.screen.transfers.TransferActions
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/** What a person can do on the redesigned Files tab still works: cancel, send, filter, the row menu, the Bucket row. */
@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [34], qualifiers = "w412dp-h1200dp-xxhdpi")
class FilesBehaviourTest {
    @get:Rule val compose = createAndroidComposeRule<ComponentActivity>()
    @After fun clear() = BucketEngine.setViewsForTest(emptyMap())

    private fun rec(name: String, sent: Boolean = false): TransferRecord {
        val f = java.io.File(compose.activity.cacheDir, name).also { it.writeBytes(ByteArray(4)) }
        return TransferRecord("id-$name", "d1", "manas-82xf", name, 4, sent, System.currentTimeMillis() - 60_000, Uri.fromFile(f).toString(), null)
    }

    private fun show(live: LiveTransfer? = null, files: List<TransferRecord>, actions: TransferActions, bucket: BucketView? = null) {
        BucketEngine.setViewsForTest(listOfNotNull(bucket).associateBy { it.deviceId })
        compose.setContent {
            DeskLinkFixedTheme(compose.activity, false) { FilesTab(BucketUi(compose.activity, isConnected = { true }), "d1", "manas-82xf", live, files, 0, actions) }
        }
    }

    private fun actions(cancel: () -> Unit = {}, send: () -> Unit = {}, remove: (TransferRecord) -> Unit = {}) = TransferActions({}, send, cancel, {}, {}, {}, remove)

    @Test fun theRunningTransferHasOneCancelAndItWorks() {
        var cancelled = 0
        show(LiveTransfer("holiday.mp4", true, 0.5f, "50%"), listOf(rec("a.pdf")), actions(cancel = { cancelled++ }))
        compose.onAllNodesWithText("Cancel").assertCountEquals(1)
        compose.onNodeWithText("Cancel").performClick()
        assertEquals(1, cancelled)
    }

    @Test fun theEmptyStateTeachesAndItsButtonSends() {
        var sent = 0
        show(null, emptyList(), actions(send = { sent++ }))
        compose.onNodeWithText("No files yet").assertIsDisplayed()
        // The header button and the empty state's own: both send.
        compose.onAllNodesWithText("Send files").assertCountEquals(2)
        compose.onAllNodesWithText("Send files")[1].performClick()
        assertEquals(1, sent)
    }

    @Test fun aChipShowsOnlyItsKind() {
        show(null, listOf(rec("report.pdf"), rec("photo.jpg")), actions())
        compose.onNodeWithText("report.pdf").assertIsDisplayed()
        compose.onNodeWithText("Images").performClick()
        compose.onAllNodesWithText("report.pdf").assertCountEquals(0)
        compose.onNodeWithText("photo.jpg").assertIsDisplayed()
    }

    @Test fun theOverflowMenuRemovesThatRowOnly() {
        val removed = mutableListOf<String>()
        show(null, listOf(rec("one.pdf"), rec("two.pdf")), actions(remove = { removed += it.name }))
        compose.onNodeWithContentDescription("More options for two.pdf", substring = true).performClick()
        compose.onNodeWithText("Remove from list").performClick()
        assertEquals(listOf("two.pdf"), removed)
    }

    @Test fun theBucketIsOneRowThatSaysWhereItStands() {
        val item = BucketItem("a.docx", 10, 5, null, BucketItem.State.SYNCED, null)
        show(null, listOf(rec("a.pdf")), actions(), BucketView("d1", "tree", Phase.UP_TO_DATE, listOf(item, item.copy(name = "b.docx", path = "b.docx")), emptyList(), null, 20, false, false, null))
        compose.onNodeWithText("Up to date\u00A0· 2 items\u00A0· same on both").assertIsDisplayed()
        // One merged stop for the row, named with its status.
        compose.onNodeWithContentDescription("Bucket, Up to date\u00A0· 2 items\u00A0· same on both").assertIsDisplayed()
    }
}
