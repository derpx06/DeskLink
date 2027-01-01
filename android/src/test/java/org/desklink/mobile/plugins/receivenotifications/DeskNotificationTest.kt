package org.desklink.mobile.plugins.receivenotifications

import androidx.test.ext.junit.runners.AndroidJUnit4
import org.desklink.mobile.NetworkPacket
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith

@RunWith(AndroidJUnit4::class)
class DeskNotificationTest {
    private fun packet(vararg fields: Pair<String, Any>) = NetworkPacket("desklink.notification").apply {
        fields.forEach { (k, v) -> when (v) {
            is String -> set(k, v)
            is Boolean -> set(k, v)
            is Long -> set(k, v)
            else -> error("unsupported")
        } }
    }

    @Test
    fun readsTheDeskForm() {
        val note = DeskNotification.parse(packet(
            "id" to "desk:42", "appName" to "Files", "title" to "Copy finished", "text" to "3 files",
            "time" to 1_700_000_000_000L, "isClearable" to false, "silent" to true,
        ))!!
        assertEquals("desk:42", note.id)
        assertEquals("Copy finished", note.title)
        assertEquals("3 files", note.text)
        assertEquals(1_700_000_000_000L, note.time)
        assertEquals(false, note.clearable)
        assertTrue(note.silent)
    }

    @Test
    fun readsTheKdeFormAndRefusesEmptyOnes() {
        val note = DeskNotification.parse(packet("id" to "7", "appName" to "Mail", "ticker" to "New mail"))!!
        assertEquals("Mail", note.title)
        assertEquals("New mail", note.text)
        assertNull(DeskNotification.parse(packet("appName" to "Mail", "ticker" to "x")))
        assertNull(DeskNotification.parse(packet("id" to "desk:1")))
        assertTrue(DeskNotification.parse(packet("id" to "desk:1", "isCancel" to true))!!.cancel)
    }

    /** A reconnect re-sends everything the desk shows: counted, the 61st and after were lost. */
    @Test
    fun onlyNewOnesCountAgainstTheLimit() {
        val note = DeskNotification.parse(packet("id" to "desk:1", "title" to "Hi"))!!
        val posted = listOf("deskA/desk:1")
        assertTrue(DeskNotification.counts(note, "deskA", emptyList()))
        assertEquals(false, DeskNotification.counts(note, "deskA", posted))
        assertTrue("another desk's", DeskNotification.counts(note, "deskB", posted))
        assertEquals(false, DeskNotification.counts(note.copy(silent = true), "deskA", emptyList()))
    }

    @Test
    fun aSnapshotDropsOnlyThatDesksMissingOnes() {
        val posted = listOf("deskA/desk:1", "deskA/desk:2", "deskB/desk:1", "other")
        assertEquals(listOf("deskA/desk:2"), DeskNotification.stale(posted, "deskA", setOf("desk:1")))
        assertEquals(listOf("deskA/desk:1", "deskA/desk:2"), DeskNotification.stale(posted, "deskA", emptySet()))
    }

    @Test
    fun aDeskNeverFillsTheShadeItsOldestGoFirst() {
        val shown = (1..30).map { "desk/$it" to it.toLong() } + ("other/1" to 0L)
        val (drop, post) = DeskNotification.overCap(shown, "desk/31" to 31L, "desk")
        assertEquals((1..7).map { "desk/$it" }, drop.sortedBy { it.removePrefix("desk/").toInt() })
        assertTrue(post)
        assertEquals(emptyList<String>() to true, DeskNotification.overCap(shown.take(10), "desk/31" to 31L, "desk"))
    }

    @Test
    fun aResyncOfTheSameNotificationsChangesNothingInTheShade() {
        // The newest 24 are shown; a resync re-posts all 30, oldest first: nothing comes down, the old ones are not posted.
        val all = (1..30).map { "desk/$it" to it.toLong() }
        val shown = all.drop(6)
        for (incoming in all) {
            val (drop, post) = DeskNotification.overCap(shown, incoming, "desk")
            assertEquals(emptyList<String>(), drop)
            assertEquals(incoming.second > 6, post)
        }
    }
}
