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

    /** A download cut by a lost link stays in sight, waiting, until the computer goes on with it or is back and does not. */
    @Test
    fun aReceiveCutByALostLinkWaitsInsteadOfVanishing() {
        TransferProgress.update("c", 90, false, "film.mkv", 34, 1000)
        TransferProgress.suspended(90)
        assertTrue(TransferProgress.visibleFor("c")!!.resuming)
        TransferProgress.update("c", 90, false, "film.mkv", 34, 1000)
        assertFalse("it moves on under the same row", TransferProgress.visibleFor("c")!!.resuming)
        TransferProgress.suspended(90)
        TransferProgress.dropResumingSends("c")
        assertEquals("a send that ended does not take it away", 90L, TransferProgress.visibleFor("c")!!.jobId)
        TransferProgress.dropWaitingReceives("c")
        assertNull(TransferProgress.visibleFor("c"))
    }

    @Test
    fun theOtherTransfersAndAFailureBesideARunningOneAreKnown() {
        TransferProgress.update("o", 95, true, "a.bin", 10, 1000)
        TransferProgress.update("o", 96, false, "b.bin", 10, 1000)
        assertEquals(listOf(96L), TransferProgress.othersFor("o").map { it.jobId })
        TransferProgress.finish(96, "b.bin", true)
        assertEquals(95L, TransferProgress.visibleFor("o")!!.jobId)
        assertEquals(96L, TransferProgress.failedFor("o")!!.jobId)
        assertTrue(TransferProgress.othersFor("o").isEmpty())
        assertEquals(listOf(95L), TransferProgress.liveIds("o").toList())
        assertNull("an old failure is not news", TransferProgress.failedFor("o", android.os.SystemClock.elapsedRealtime() + 60_000))
        TransferProgress.cancel(95)
        TransferProgress.cancel(96)
    }

    @Test
    fun aSpeedIsNotShownOnceNothingIsHeard() {
        TransferProgress.update("q", 97, true, "a.bin", 10, 1_000_000)
        SystemClock.sleep(1_000)
        TransferProgress.update("q", 97, true, "a.bin", 20, 1_000_000)
        val row = TransferProgress.visibleFor("q")!!
        assertTrue(TransferProgress.speed(row) > 0)
        SystemClock.sleep(2_500)
        TransferProgress.heard(97) // a big file: something crossed, the percent did not move
        SystemClock.sleep(1_000)
        assertTrue(TransferProgress.speed(row) > 0)
        SystemClock.sleep(3_000)
        assertEquals(0L, TransferProgress.speed(row))
        TransferProgress.cancel(97)
    }
}
