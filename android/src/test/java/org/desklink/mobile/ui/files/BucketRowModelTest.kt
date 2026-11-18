/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.ui.files

import org.desklink.mobile.plugins.folders.BucketItem
import org.desklink.mobile.plugins.folders.BucketView
import org.desklink.mobile.plugins.folders.Phase
import org.desklink.mobile.ui.compose.screen.transfers.BucketStatus
import org.desklink.mobile.ui.compose.screen.transfers.bucketStatus
import org.desklink.mobile.ui.compose.screen.transfers.recentBucketFiles
import org.junit.Assert.assertEquals
import org.junit.Test

class BucketRowModelTest {
    private fun view(phase: Phase = Phase.UP_TO_DATE, paused: Boolean = false) =
        BucketView("d", "tree", phase, emptyList(), emptyList(), null, 0, false, false, null, null, paused)

    private fun item(name: String, mtime: Long, dir: Boolean = false) =
        BucketItem(name, 1, mtime, null, BucketItem.State.SYNCED, null, dir = dir)

    @Test fun anUnreachableComputerIsWaitingWhateverElseIsTrue() {
        assertEquals(BucketStatus.WAITING, bucketStatus(view(Phase.SYNCING, paused = true), connected = false))
    }

    @Test fun movingBeatsPausedAndBothBeatUpToDate() {
        assertEquals(BucketStatus.SYNCING, bucketStatus(view(Phase.SCANNING, paused = true), true))
        assertEquals(BucketStatus.PAUSED, bucketStatus(view(paused = true), true))
        assertEquals(BucketStatus.UP_TO_DATE, bucketStatus(view(), true))
    }

    @Test fun thePreviewIsTheNewestFourFilesAndNeverAFolder() {
        val items = listOf(item("a", 10), item("dir", 99, dir = true), item("b", 50), item("c", 30), item("d", 40), item("e", 20), item("f", 60))
        assertEquals(listOf("f", "b", "d", "c"), recentBucketFiles(items, 4).map { it.name })
        assertEquals(emptyList<String>(), recentBucketFiles(listOf(item("x", 1, dir = true)), 4).map { it.name })
    }
}
