/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.plugins.notes.att

import android.app.Application
import androidx.test.core.app.ApplicationProvider
import androidx.test.ext.junit.runners.AndroidJUnit4
import org.desklink.mobile.plugins.notes.NoteMeta
import org.desklink.mobile.plugins.notes.NotesStore
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.annotation.Config

/** The manifest follows the body: a removed line is tombstoned, a line that comes back (Undo) is live again, a copy keeps its attachments. */
@RunWith(AndroidJUnit4::class)
@Config(sdk = [34])
class AttReconcileTest {
    private val ctx = ApplicationProvider.getApplicationContext<Application>()
    private val h = "cd".repeat(32)
    private val line = AttRef(true, "pic.jpg", h).line()
    private val entry = mapOf<String, Any?>("n" to "pic.jpg", "s" to 1000L, "m" to "image/jpeg")

    private fun noteWithAttachment(): String {
        NotesStore.with(ctx) { s -> s.notes.clear(); Unit to true }
        val id = NotesStore.newNote(ctx, "T", "intro\n$line")!!
        assertTrue(NotesStore.editMetaWith(ctx, id) { it.withAttachment(h, entry) })
        return id
    }
    private fun live(id: String) = AttManifest.isLive(NotesStore.note(ctx, id)!!.meta, h)

    @Test fun aLineDeletedWithItsHandleIsTombstonedAndComesBackWithUndo() {
        val id = noteWithAttachment()
        assertTrue(live(id))
        Attachments.reconcile(ctx, id, "intro\n$line", "intro")
        assertFalse("the body no longer points at it", live(id))
        Attachments.reconcile(ctx, id, "intro", "intro\n$line")
        assertTrue("Undo brought the line back", live(id))
    }

    @Test fun anEditThatKeepsTheLineChangesNothing() {
        val id = noteWithAttachment()
        val before = NotesStore.note(ctx, id)!!.meta
        Attachments.reconcile(ctx, id, "intro\n$line", "intro, longer\n$line")
        assertEquals(before, NotesStore.note(ctx, id)!!.meta)
    }

    @Test fun aCopyKeepsTheAttachmentsItsBodyPointsAt() {
        val id = noteWithAttachment()
        val copy = NotesStore.duplicate(ctx, id, "(copy)")!!
        assertTrue(live(copy))
    }

    @Test fun carryBringsTheLiveEntriesOfAnotherNote() {
        val from = NoteMeta.EMPTY.withAttachment(h, entry)!!
        assertTrue(AttManifest.isLive(AttManifest.carry(from, NoteMeta.EMPTY), h))
    }

    @Test fun aReplacementThatTheTrashedNoteCannotTakeLeavesTheOldAttachment() {
        val id = noteWithAttachment()
        val new = "ef".repeat(32)
        assertTrue(NotesStore.editMetaWith(ctx, id) { it.withAttachment(new, entry) })
        NotesStore.moveToTrash(ctx, id)
        assertFalse(Attachments.nameIn(ctx, id, listOf(AttRef(true, "pic.jpg", new).line()), replacing = h))
        assertTrue("the old one stays", live(id))
        assertFalse("the new one is not left behind unnamed", AttManifest.isLive(NotesStore.note(ctx, id)!!.meta, new))
        NotesStore.restore(ctx, id)
        assertTrue(NotesStore.editMetaWith(ctx, id) { m -> AttManifest.add(m, new, entry, System.currentTimeMillis() + 5) })
        assertTrue(Attachments.nameIn(ctx, id, listOf(AttRef(true, "pic.jpg", new).line()), replacing = h))
        assertFalse(live(id))
        assertEquals("intro\n" + AttRef(true, "pic.jpg", new).line(), NotesStore.note(ctx, id)!!.body)
    }

    @Test fun replacingAnAttachmentByTheSameFileKeepsIt() {
        val id = noteWithAttachment()
        assertTrue(Attachments.nameIn(ctx, id, listOf(line), replacing = h))
        assertTrue("same name", live(id))
        assertTrue(Attachments.nameIn(ctx, id, listOf(AttRef(true, "renamed.jpg", h).line()), replacing = h))
        assertTrue("another name", live(id))
    }
}
