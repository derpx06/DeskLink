/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.plugins

import android.app.Application
import android.app.NotificationManager
import androidx.test.core.app.ApplicationProvider
import org.desklink.mobile.plugins.battery.DndSync
import org.desklink.mobile.plugins.clipboard.ClipboardListener
import org.desklink.mobile.plugins.folders.SafTree
import org.junit.Assert.assertEquals
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner

/** What one computer did is not passed on to another. */
@RunWith(RobolectricTestRunner::class)
class PairingSeparationTest {
    private val app = ApplicationProvider.getApplicationContext<Application>()

    @Test
    fun aDoNotDisturbOneComputerSetIsNotReportedToAnother() {
        val all = NotificationManager.INTERRUPTION_FILTER_ALL
        val priority = NotificationManager.INTERRUPTION_FILTER_PRIORITY
        DndSync.Restore.remember(app, "desk-a", all, priority)
        assertEquals(all, DndSync.Restore.beforeOthers(app, "desk-b", priority))
        assertEquals(priority, DndSync.Restore.beforeOthers(app, "desk-a", priority))
        assertEquals("a filter nobody asked for is the person's own", NotificationManager.INTERRUPTION_FILTER_NONE,
            DndSync.Restore.beforeOthers(app, "desk-b", NotificationManager.INTERRUPTION_FILTER_NONE))
        DndSync.Restore.restoreNow(app, "desk-a")
    }

    @Test
    fun aComputersCopyIsKnownAsItsOwnEvenAfterARestart() {
        val clipboard = app.getSystemService(android.content.ClipboardManager::class.java)
        clipboard.setPrimaryClip(android.content.ClipData.newPlainText(ClipboardListener.PEER_LABEL, "secret of a"))
        val listener = ClipboardListener.instance(app)
        listener.readNow()
        org.junit.Assert.assertTrue(listener.fromPeer)
        clipboard.setPrimaryClip(android.content.ClipData.newPlainText("text", "mine"))
        listener.readNow()
        org.junit.Assert.assertFalse(listener.fromPeer)
    }

    @Test
    fun twoComputersWithOneNameGetTwoBucketFolders() {
        assertEquals("manas-pc", SafTree.freeName("manas-pc", emptyList()))
        assertEquals("manas-pc 3", SafTree.freeName("manas-pc", listOf("Manas-PC", "manas-pc 2")))
    }
}
