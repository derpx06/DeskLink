/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.ui.shots

import android.net.Uri
import androidx.activity.ComponentActivity
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.assertCountEquals
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onAllNodesWithContentDescription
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
import org.desklink.mobile.plugins.share.SendAgain
import org.desklink.mobile.plugins.share.TransferRecord
import org.desklink.mobile.plugins.share.UnpublishedFiles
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

    private fun show(
        live: LiveTransfer? = null, files: List<TransferRecord>, actions: TransferActions, bucket: BucketView? = null,
        unsaved: List<UnpublishedFiles.Item> = emptyList(), sendAgain: List<SendAgain.Item> = emptyList(),
        onSendAgain: (String) -> Unit = {}, onDismissSendAgain: (String) -> Unit = {}, onRetry: (String) -> Unit = {}, onDiscard: (String) -> Unit = {},
        alsoLive: List<Pair<LiveTransfer, () -> Unit>> = emptyList(),
    ) {
        BucketEngine.setViewsForTest(listOfNotNull(bucket).associateBy { it.deviceId })
        compose.setContent {
            DeskLinkFixedTheme(compose.activity, false) {
                FilesTab(
                    BucketUi(compose.activity, isConnected = { true }), "d1", "manas-82xf", live, files, 0, actions, alsoLive = alsoLive,
                    unsaved = unsaved, sendAgain = sendAgain, onSendAgain = onSendAgain, onDismissSendAgain = onDismissSendAgain,
                    onRetryUnsaved = onRetry, onDiscardUnsaved = onDiscard,
                )
            }
        }
    }

    private val again = SendAgain.Item("s1", "d1", "holiday.mov", unreadable = false, at = 0L)
    private val unsavedItem = UnpublishedFiles.Item("u1", "report.pdf", 1_000_000, null, null, "d1", java.io.File("report.pdf"), storageFull = true)

    private fun actions(cancel: () -> Unit = {}, send: () -> Unit = {}, remove: (TransferRecord) -> Unit = {}) = TransferActions({}, send, cancel, {}, {}, {}, remove)

    @Test fun theRunningTransferHasOneCancelAndItWorks() {
        var cancelled = 0
        show(LiveTransfer("holiday.mp4", true, 0.5f, "38 MiB/s"), listOf(rec("a.pdf")), actions(cancel = { cancelled++ }))
        compose.onAllNodesWithContentDescription("Cancel holiday.mp4").assertCountEquals(1)
        compose.onNodeWithContentDescription("Cancel holiday.mp4").performClick()
        assertEquals(1, cancelled)
    }

    @Test fun transfersThatGoOnAfterTheFirstEndedKeepTheirOwnCancel() {
        val cancelled = mutableListOf<String>()
        show(null, listOf(rec("a.pdf")), actions(), alsoLive = listOf("one.zip", "two.zip").map { LiveTransfer(it, true, 0.5f, "38 MiB/s") to { cancelled += it; Unit } })
        compose.onNodeWithContentDescription("Cancel two.zip").performClick()
        compose.onNodeWithContentDescription("Cancel one.zip").performClick()
        assertEquals(listOf("two.zip", "one.zip"), cancelled)
    }

    @Test fun theEmptyStateTeachesAndItsButtonSends() {
        var sent = 0
        show(null, emptyList(), actions(send = { sent++ }))
        compose.onNodeWithText("No files yet").assertIsDisplayed()
        // One Send files only (the header has none): the empty state's own button.
        compose.onAllNodesWithContentDescription("Send files").assertCountEquals(0)
        compose.onAllNodesWithText("Send files").assertCountEquals(1)
        compose.onAllNodesWithText("Send files")[0].performClick()
        assertEquals(1, sent)
    }

    @Test fun aChipShowsOnlyItsKind() {
        show(null, listOf(rec("report.pdf"), rec("photo.jpg")), actions())
        compose.onNodeWithText("report.pdf").assertIsDisplayed()
        compose.onNodeWithText("Images").performClick()
        compose.onAllNodesWithText("report.pdf").assertCountEquals(0)
        compose.onNodeWithText("photo.jpg").assertIsDisplayed()
    }

    @Test fun undoBringsTheRemovedRowBack() {
        val removed = mutableListOf<String>()
        show(null, listOf(rec("one.pdf"), rec("two.pdf")), actions(remove = { removed += it.name }))
        compose.onNodeWithContentDescription("More options for two.pdf", substring = true).performClick()
        compose.onNodeWithText("Remove from list").performClick()
        compose.onNodeWithText("Undo").performClick()
        compose.mainClock.advanceTimeBy(6_000)
        compose.waitForIdle()
        assertEquals(emptyList<String>(), removed)
        compose.onNodeWithText("two.pdf").assertExists()
    }

    @Test fun theOverflowMenuRemovesThatRowOnly() {
        val removed = mutableListOf<String>()
        show(null, listOf(rec("one.pdf"), rec("two.pdf")), actions(remove = { removed += it.name }))
        compose.onNodeWithContentDescription("More options for two.pdf", substring = true).performClick()
        compose.onNodeWithText("Remove from list").performClick()
        // The removal waits five seconds behind "Undo", and is made when they pass.
        compose.onNodeWithText("Undo").assertExists()
        assertEquals(emptyList<String>(), removed)
        compose.mainClock.advanceTimeBy(5_500)
        compose.waitForIdle()
        assertEquals(listOf("two.pdf"), removed)
    }

    @Test fun theBucketIsOneRowThatSaysWhereItStands() {
        val item = BucketItem("a.docx", 10, 5, null, BucketItem.State.SYNCED, null)
        show(null, listOf(rec("a.pdf")), actions(), BucketView("d1", "tree", Phase.UP_TO_DATE, listOf(item, item.copy(name = "b.docx", path = "b.docx")), emptyList(), null, 20, false, false, null))
        compose.onNodeWithText("Up to date\u00A0· 2 items\u00A0· same\u00A0on\u00A0both").assertIsDisplayed()
        // One merged stop for the row, named with its status.
        compose.onNodeWithContentDescription("Bucket, Up to date\u00A0· 2 items\u00A0· same\u00A0on\u00A0both").assertIsDisplayed()
    }

    @Test fun shareAndOpenWithGoToThatRow() {
        val shared = mutableListOf<String>(); val opened = mutableListOf<String>()
        show(null, listOf(rec("one.pdf"), rec("two.pdf")), TransferActions({}, {}, {}, {}, { shared += it.name }, { opened += it.name }, {}))
        compose.onNodeWithContentDescription("More options for one.pdf").performClick()
        compose.onNodeWithText("Share").performClick()
        compose.onNodeWithContentDescription("More options for two.pdf").performClick()
        compose.onNodeWithText("Open with").performClick()
        assertEquals(listOf("one.pdf"), shared)
        assertEquals(listOf("two.pdf"), opened)
    }

    @Test fun sendAgainAndDismissNameTheirNotice() {
        val sent = mutableListOf<String>(); val dismissed = mutableListOf<String>()
        show(null, listOf(rec("a.pdf")), actions(), sendAgain = listOf(again), onSendAgain = { sent += it }, onDismissSendAgain = { dismissed += it })
        compose.onNodeWithText("Send again").performClick()
        compose.onNodeWithText("Dismiss").performClick()
        assertEquals(listOf("s1"), sent)
        assertEquals(listOf("s1"), dismissed)
    }

    @Test fun anUnsavedFileCanBeRetriedOrDeleted() {
        val retried = mutableListOf<String>(); val discarded = mutableListOf<String>()
        show(null, listOf(rec("a.pdf")), actions(), unsaved = listOf(unsavedItem), onRetry = { retried += it }, onDiscard = { discarded += it })
        compose.onNodeWithText("Try again").performClick()
        compose.onNodeWithText("Delete").performClick()
        assertEquals(listOf("u1"), retried)
        assertEquals(listOf("u1"), discarded)
    }
}
