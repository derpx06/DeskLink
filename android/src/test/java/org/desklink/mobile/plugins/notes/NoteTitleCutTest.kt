/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.plugins.notes

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Test
import java.io.File

/** A title is cut at 200 characters as the shelf counts them (code points), never through an emoji. */
class NoteTitleCutTest {
    private val emoji = "😀"

    @Test
    fun aTitleWhoseLastCharacterIsAnEmojiKeepsItWhole() {
        val cut = ("a".repeat(Shelf.MAX_NOTE_TITLE_CHARS - 1) + emoji + "tail").takeCodePoints(Shelf.MAX_NOTE_TITLE_CHARS)
        assertEquals("a".repeat(Shelf.MAX_NOTE_TITLE_CHARS - 1) + emoji, cut)
        assertFalse("no lone high surrogate at the end", cut.last().isHighSurrogate())
        // The UTF-16 cut this replaces ends in half an emoji.
        val utf16 = ("a".repeat(Shelf.MAX_NOTE_TITLE_CHARS - 1) + emoji).take(Shelf.MAX_NOTE_TITLE_CHARS)
        assertEquals(true, utf16.last().isHighSurrogate())
    }

    @Test
    fun theEditorAndTheStoreCutTitlesTheSameWay() {
        val dir = File("src/main/java/org/desklink/mobile/plugins/notes")
        for (name in listOf("NoteEditor.kt", "NotesStore.kt")) {
            val text = File(dir, name).readText()
            assertFalse("$name cuts a title with take(), which counts UTF-16 units", text.contains(".take(Shelf.MAX_NOTE_TITLE_CHARS)"))
        }
    }
}
