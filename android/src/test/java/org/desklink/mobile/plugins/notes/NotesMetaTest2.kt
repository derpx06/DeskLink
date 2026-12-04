/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.plugins.notes

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner

/** Archive, trash, restore, purge and duplicate over notes meta (NotesMeta.kt), on a bare Shelf with an injected clock. */
@RunWith(RobolectricTestRunner::class)
class NotesMetaTest2 {
    private val day = 24L * 3600 * 1000
    private fun shelf(vararg n: Note) = Shelf().apply { n.forEach { notes[it.id] = it } }
    private val a = Note("a", title = "Plan", body = "hello #x", created = 1, modified = 100)

    @Test fun archiveRoundTrip() {
        val s = shelf(a)
        assertFalse(s.notes["a"]!!.isArchived)
        assertTrue(s.setArchived("a", true, 1000))
        assertTrue(s.notes["a"]!!.isArchived)
        assertFalse("unchanged is no edit", s.setArchived("a", true, 2000))
        assertTrue(s.setArchived("a", false, 3000))
        assertFalse(s.notes["a"]!!.isArchived)
        assertEquals("the chain does not move", 100L, s.notes["a"]!!.modified)
    }

    @Test fun trashAndRestoreRoundTrip() {
        val s = shelf(a)
        assertFalse("not in the trash: nothing to restore", s.restore("a", 500))
        assertTrue(s.moveToTrash("a", 1000))
        assertEquals(1000L, s.notes["a"]!!.trashedAt)
        assertFalse(s.notes["a"]!!.deleted)
        assertEquals("hello #x", s.notes["a"]!!.body)
        assertTrue(s.restore("a", 2000))
        assertNull(s.notes["a"]!!.trashedAt)
        assertEquals(0L to 2000L, s.notes["a"]!!.meta.f["trashed"])
        assertTrue("and can go again", s.moveToTrash("a", 3000))
        assertEquals(3000L, s.notes["a"]!!.trashedAt)
    }

    @Test fun editingATrashedNoteIsRefusedUntilRestored() {
        val s = shelf(a)
        s.moveToTrash("a", 1000)
        val (ids, modified) = s.applyEdit("a", null, 1500) { it.copy(body = "typed") }
        assertTrue(ids.isEmpty()); assertNull(modified)
        assertEquals("hello #x", s.notes["a"]!!.body)
        s.restore("a", 2000)
        assertNotNull(s.applyEdit("a", null, 2500) { it.copy(body = "typed") }.second)
        assertEquals("typed", s.notes["a"]!!.body)
    }

    @Test fun purgeTombstonesOnlyAfterThirtyDaysAndAnHour() {
        val s = shelf(a, a.copy(id = "b"), a.copy(id = "c"))
        s.moveToTrash("a", 1_000)
        s.moveToTrash("b", 1_000 + 2 * day)
        val edge = 1_000 + TRASH_KEEP_MS
        assertEquals(30 * day + 3_600_000, TRASH_KEEP_MS)
        assertTrue("exactly at the limit stays", s.purgeExpired(edge).isEmpty())
        assertEquals(listOf("a"), s.purgeExpired(edge + 1))
        val gone = s.notes["a"]!!
        assertTrue(gone.deleted); assertEquals("", gone.body); assertEquals("", gone.title); assertTrue(gone.meta.isEmpty)
        assertFalse(s.notes["b"]!!.deleted)
        assertFalse("never trashed", s.notes["c"]!!.deleted)
        assertTrue("again: nothing left", s.purgeExpired(edge + 1).isEmpty())
        assertEquals(listOf("b"), s.purgeExpired(1_000 + 2 * day + TRASH_KEEP_MS + 1))
    }

    @Test fun twoDevicesPurgingAtOnceAgree() {
        val x = shelf(a); val y = shelf(a)
        x.moveToTrash("a", 10); y.notes["a"] = x.notes["a"]!!
        val t = 10 + TRASH_KEEP_MS + 5
        x.purgeExpired(t); y.purgeExpired(t)
        assertTrue(x.notes["a"]!!.sameContent(y.notes["a"]!!))
        assertEquals(Merged.SAME, y.mergeNote(x.notes["a"]!!, "x"))
    }

    @Test fun deleteForeverIsAnImmediateTombstoneEvenFromTheTrash() {
        val s = shelf(a, a.copy(id = "b"))
        s.moveToTrash("a", 10)
        assertTrue(s.deleteForever("a", 20))
        assertTrue(s.notes["a"]!!.deleted); assertEquals("", s.notes["a"]!!.body)
        assertTrue("a live note too", s.deleteForever("b", 30))
        assertFalse("already gone", s.deleteForever("b", 40))
    }

    @Test fun duplicateCopiesBodyAndLookOnly() {
        val s = shelf(a.copy(pinned = true))
        s.applyMeta("a", "icon", "📌", 10); s.applyMeta("a", "small", true, 11); s.applyMeta("a", "archived", true, 12)
        s.applyMeta("a", "remind", mapOf("at" to 99L), 13)
        val id = s.duplicate("a", 5000, "(copy)", "new")!!
        val d = s.notes[id]!!
        assertEquals("Plan (copy)", d.title); assertEquals("hello #x", d.body)
        assertFalse(d.pinned); assertFalse(d.isArchived)
        assertEquals(setOf("icon", "small"), d.meta.f.keys)
        assertEquals(5000L, d.modified); assertEquals(0L, d.parent)
        assertEquals("untitled note: its label stands in", "hello #x (copy)", s.notes[s.duplicate("new", 6000, "(copy)", "n2")!!]!!.title.replace("Plan (copy)", "hello #x"))
        assertNull(s.duplicate("missing", 1, "(copy)"))
    }

    @Test fun aRemoteEditWhileTrashedMergesAndTheNoteStaysTrashed() {
        val s = shelf(a)
        s.moveToTrash("a", 1000)
        val remote = a.copy(body = "remote edit", modified = 500, parent = 100)
        assertEquals(Merged.TAKEN, s.mergeNote(remote, "desk"))
        val n = s.notes["a"]!!
        assertEquals("remote edit", n.body)
        assertEquals(1000L, n.trashedAt)
        assertTrue("still read-only here", s.applyEdit("a", null, 2000) { it.copy(body = "z") }.first.isEmpty())
    }

    @Test fun restoreOverARemoteTombstoneStaysDeletedOnBothSides() {
        // The desk purged (tombstone, content edit); the phone restored (meta only) without having heard of it.
        val desk = shelf(a); val phone = shelf(a)
        desk.moveToTrash("a", 10); phone.notes["a"] = desk.notes["a"]!!
        desk.purgeExpired(10 + TRASH_KEEP_MS + 1)
        phone.restore("a", 10 + TRASH_KEEP_MS + 2)
        val tomb = desk.notes["a"]!!
        assertEquals(Merged.TAKEN, phone.mergeNote(tomb, "desk"))
        assertTrue(phone.notes["a"]!!.deleted)
        assertTrue("a tombstone has no meta, so the restore leaves nothing to resurrect", phone.notes["a"]!!.meta.isEmpty)
        assertTrue(desk.notes["a"]!!.sameContent(phone.notes["a"]!!))
    }
}
