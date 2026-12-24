/*
 * SPDX-License-Identifier: GPL-3.0-or-later
 */
package org.desklink.mobile.plugins.share

import android.os.SystemClock
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner

@RunWith(RobolectricTestRunner::class)
class TransferProgressTest {
    @Test
    fun aSendPausedByALostLinkStaysOnHomeAsResumingNotFailed() {
        TransferProgress.update("d1", 42, true, "photo.jpg", 40, 1000)
        TransferProgress.resuming(42)
        val shown = TransferProgress.visibleFor("d1", now = SystemClock.elapsedRealtime() + 60_000)
        assertTrue(shown!!.resuming)
        assertFalse(shown.failed)
        assertFalse(shown.finished)
        // An ordinary finished one goes away after a few seconds.
        TransferProgress.update("d1", 43, false, "b.jpg", 100, 10) // a file coming in, not the retry of the one that waits
        TransferProgress.finish(43, "b.jpg", false)
        assertEquals("the one that waits is still there", 42L, TransferProgress.visibleFor("d1", now = SystemClock.elapsedRealtime() + 60_000)!!.jobId)
        TransferProgress.cancel(42)
        assertNull(TransferProgress.visibleFor("d1", now = SystemClock.elapsedRealtime() + 60_000))
        TransferProgress.cancel(43)
    }

    @Test
    fun aDiscardedPausedSendLeavesHome() {
        TransferProgress.update("d2", 50, true, "c.jpg", 10, 100)
        TransferProgress.resuming(50)
        TransferProgress.dropResuming("other")
        assertTrue(TransferProgress.visibleFor("d2")!!.resuming)
        TransferProgress.dropResuming("d2")
        assertNull(TransferProgress.visibleFor("d2"))
    }

    /** Two computers, two directions: each keeps its own row, and the row on show (what Cancel ends) does not jump. */
    @Test
    fun transfersAtTheSameTimeKeepTheirRows() {
        TransferProgress.update("a", 60, true, "big.iso", 10, 1000)
        TransferProgress.update("a", 61, false, "in.jpg", 10, 1000)
        TransferProgress.update("b", 62, false, "other.jpg", 10, 1000)
        assertEquals(60L, TransferProgress.visibleFor("a")!!.jobId)
        assertEquals(62L, TransferProgress.visibleFor("b")!!.jobId)
        TransferProgress.finish(60, "big.iso", true)
        assertEquals("the next running one", 61L, TransferProgress.visibleFor("a")!!.jobId)
        TransferProgress.finish(61, "in.jpg", false)
        assertTrue(TransferProgress.visibleFor("a")!!.finished)
        val app = org.robolectric.RuntimeEnvironment.getApplication()
        assertFalse("nothing left to cancel", TransferProgress.cancelShown(app, "a"))
        assertTrue(TransferProgress.cancelShown(app, "b"))
        TransferProgress.cancel(62)
        assertNull(TransferProgress.visibleFor("b"))
    }

    @Test
    fun aNewSendLeavesTheOthersThatWaitWithTheirCancel() {
        TransferProgress.update("w", 80, true, "a.bin", 10, 1000)
        TransferProgress.resuming(80)
        TransferProgress.update("w", 81, true, "b.bin", 20, 1000)
        TransferProgress.cancel(81)
        assertEquals("a.bin", TransferProgress.visibleFor("w")?.title)
        TransferProgress.dropResuming("w")
        assertNull("nothing of an unpaired computer stays", TransferProgress.visibleFor("w"))
    }

    /** A send that waited goes on as a new job: no old "waiting" row stays behind it. */
    @Test
    fun aRetriedSendReplacesItsWaitingRow() {
        TransferProgress.update("r", 70, true, "a.bin", 10, 1000)
        TransferProgress.resuming(70)
        TransferProgress.update("r", 71, true, "a.bin", 20, 1000)
        TransferProgress.finish(71, "a.bin", false)
        assertNull(TransferProgress.visibleFor("r", now = SystemClock.elapsedRealtime() + 60_000))
    }
}
