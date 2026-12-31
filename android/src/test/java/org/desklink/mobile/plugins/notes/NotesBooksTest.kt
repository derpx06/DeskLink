/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.plugins.notes

import android.app.Application
import androidx.test.core.app.ApplicationProvider
import org.desklink.mobile.NetworkPacket
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner

/** Each computer has its own notebook: nothing of one is ever offered to another. */
@RunWith(RobolectricTestRunner::class)
class NotesBooksTest {
    private val app = ApplicationProvider.getApplicationContext<Application>()
    private val a = "aaaaaaaa-1111"
    private val b = "bbbbbbbb-2222"
    private val two = linkedMapOf(a to "Alpha", b to "Beta")

    @After
    fun tearDown() {
        NotesStore.computers = NotesStore::pairedComputers
    }

    private fun note(id: String, modified: Long = 10) = Note(id, id, "text of $id", created = 1, modified = modified)

    @Test
    fun anOldSingleShelfIsSplitByWhoHoldsEachNote() {
        val old = Shelf()
        listOf("fromA", "both", "mine").forEach { old.notes[it] = note(it) }
        old.held["fromA"] = java.util.TreeMap(mapOf(a to 10L))
        old.held["both"] = java.util.TreeMap(mapOf(a to 10L))
        old.sent["both"] = java.util.TreeMap(mapOf(b to 10L))
        val books = NotesBooks.fromStored(old.toStored())
        assertEquals(setOf("fromA", "both"), books.books.getValue(a).notes.keys)
        assertEquals(setOf("both"), books.books.getValue(b).notes.keys)
        assertEquals(setOf("mine"), books.books.getValue(NotesBooks.LOCAL).notes.keys)
        assertEquals(books.toStored().toString(), NotesBooks.fromStored(books.toStored()).toStored().toString())
    }

    @Test
    fun oneComputerTakesThisPhoneAndTwoDoNot() {
        val books = NotesBooks().apply { book(NotesBooks.LOCAL).notes["mine"] = note("mine") }
        books.resolve(two)
        assertEquals(setOf("mine"), books.books.getValue(NotesBooks.LOCAL).notes.keys)
        assertEquals("a new note goes to a computer, not nowhere", a, books.current(two))
        books.resolve(mapOf(a to "Alpha"))
        assertEquals(setOf("mine"), books.books.getValue(a).notes.keys)
        assertNull(books.books[NotesBooks.LOCAL])
    }

    @Test
    fun aComputerPairedAgainUnderANewIdGetsItsNotebookBackAndANamesakeDoesNot() {
        val books = NotesBooks().apply { book(a).notes["x"] = note("x") }
        books.resolve(two)
        books.resolve(linkedMapOf("new-id-9999" to "Gamma", b to "Beta"))
        assertNotNull(books.books[a])
        books.resolve(linkedMapOf("new-id-8888" to "Alpha", b to "Beta"))
        assertNotNull("only the name is the same: it is not sent the other computer's notes", books.books[a])
        assertEquals(true, books.adopt(a, "new-id-8888"))
        assertEquals(setOf("x"), books.books.getValue("new-id-8888").notes.keys)
        assertNull(books.books[a])
    }

    /** The first by name was shown whichever was picked, so a second computer's empty notebook hid the notes of the first. */
    @Test
    fun theNotebookOfTheComputerPickedInTheAppIsShown() {
        val devices = org.desklink.mobile.DeskLinkApplication.getInstance().devices
        val picked = app.getSharedPreferences("stored_menu_selection", android.content.Context.MODE_PRIVATE)
        for ((id, name) in two) devices[id] = io.mockk.mockk(relaxed = true) {
            io.mockk.every { deviceId } returns id
            io.mockk.every { this@mockk.name } returns name
            io.mockk.every { isPaired } returns true
            io.mockk.every { deviceType } returns org.desklink.mobile.DeviceType.LAPTOP
        }
        try {
            NotesStore.computers = NotesStore::pairedComputers
            NotesStore.select(app, null) // the store outlives a test: another one's pick may still be there
            assertEquals(a, NotesStore.notebooks(app).second)
            picked.edit().putString("selected_device", b).commit()
            assertEquals(b, NotesStore.notebooks(app).second)
            // One picked in Notes stays until another computer is picked in the app.
            NotesStore.select(app, a)
            assertEquals(a, NotesStore.notebooks(app).second)
            NotesStore.follow(app)
            val end = System.currentTimeMillis() + 5000
            while (NotesStore.notebooks(app).second != b && System.currentTimeMillis() < end) Thread.sleep(10)
            assertEquals(b, NotesStore.notebooks(app).second)
        } finally {
            two.keys.forEach(devices::remove)
            picked.edit().clear().commit()
        }
    }

    @Test
    fun aNoteFromOneComputerIsNeverIndexedToTheOther() {
        NotesStore.computers = { two }
        val fromA = Shelf.toJson(note("secret-of-a"), meta = false)
        val items = NetworkPacket(ShelfKind.NOTES.packetType).apply {
            this["op"] = "items"
            this["items"] = org.json.JSONArray().put(fromA)
        }
        NotesStore.onPacket(app, items, a)
        fun indexed(peer: String) = NotesStore.indexes(app, peer).joinToString { it.serialize() }
        assertTrue("secret-of-a" in indexed(a))
        assertTrue("the other computer hears nothing of it", "secret-of-a" !in indexed(b))
        NotesStore.select(app, b)
        assertTrue(NotesStore.notes(app).none { it.id == "secret-of-a" })
        NotesStore.select(app, a)
        assertNotNull(NotesStore.note(app, "secret-of-a"))
    }
}
