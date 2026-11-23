/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.plugins.notes

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class NotesModelTest {
    private fun note(id: String, body: String, title: String = id) = Note(id = id, title = title, body = body, created = 1, modified = 1)

    private val list = "Plan\n- [x] Ship\n- [ ] Tag\n* [X] Notes\nplain"

    @Test fun checklistReadsBoxesWithTheirLines() {
        assertEquals(
            listOf(CheckLine(1, "Ship", true), CheckLine(2, "Tag", false), CheckLine(3, "Notes", true)),
            NotesModel.checklist(list),
        )
    }

    @Test fun tickingOneLineChangesOnlyThatLine() {
        assertEquals("Plan\n- [x] Ship\n- [x] Tag\n* [X] Notes\nplain", NotesModel.setChecked(list, 2, true))
        assertEquals("Plan\n- [ ] Ship\n- [ ] Tag\n* [X] Notes\nplain", NotesModel.setChecked(list, 1, false))
        assertEquals("a line that is not a box is left alone", list, NotesModel.setChecked(list, 4, true))
        assertEquals("out of range is left alone", list, NotesModel.setChecked(list, 40, true))
    }

    @Test fun twoBoxesMakeAChecklistOneDoesNot() {
        assertTrue(NotesModel.isChecklist(note("a", list)))
        assertFalse(NotesModel.isChecklist(note("b", "- [ ] only one\nprose")))
    }

    @Test fun searchMatchesTitleBodyAndSnippetText() {
        assertTrue(NotesModel.matches(note("a", "hello World"), "world"))
        assertTrue(NotesModel.matches(note("a", "x"), ""))
        assertFalse(NotesModel.matches(note("a", "x"), "zzz"))
        assertTrue(NotesModel.matches(Snippet("s", "git push origin main", modified = 1), "PUSH"))
    }

    @Test fun checklistsAreFullWidthAndOthersPairUp() {
        val notes = listOf(note("p1", "x"), note("p2", "y"), note("c", list), note("p3", "z"))
        val blocks = NotesModel.blocks(notes, 2)
        assertEquals(3, blocks.size)
        assertEquals(listOf("p1", "p2"), (blocks[0] as NotesModel.Block.Row).notes.map { it.id })
        assertEquals("c", (blocks[1] as NotesModel.Block.Checklist).note.id)
        assertEquals(listOf("p3"), (blocks[2] as NotesModel.Block.Row).notes.map { it.id })
        assertEquals("one column at a large font", 4, NotesModel.blocks(notes, 1).size)
    }

    @Test fun anEmptyBoxIsNotListed() {
        val body = "- [ ] \n- [x] Real\n- [ ]\n- [ ] Also"
        assertEquals(listOf(CheckLine(1, "Real", true), CheckLine(3 + 0, "Also", false)).map { it.label }, NotesModel.checklist(body).map { it.label })
        assertEquals(3, NotesModel.checklist(body).last().line)
    }

    // 2026-11-19 12:00 in Kolkata, as epoch milliseconds, and some days before it.
    private val zone = java.time.ZoneId.of("Asia/Kolkata")
    private val now = java.time.ZonedDateTime.of(2026, 11, 19, 12, 0, 0, 0, zone).toInstant().toEpochMilli()
    private fun at(day: Int, hour: Int) = java.time.ZonedDateTime.of(2026, 11, day, hour, 0, 0, 0, zone).toInstant().toEpochMilli()

    @Test fun aNoteIsDatedByCalendarDayNotByTwentyFourHours() {
        assertEquals(NotesModel.Day.TODAY, NotesModel.day(at(19, 0), now, zone))
        assertEquals("23:00 yesterday is 13 hours ago and still yesterday", NotesModel.Day.YESTERDAY, NotesModel.day(at(18, 23), now, zone))
        assertEquals("00:30 on the 18th is yesterday although it is over 35 hours ago", NotesModel.Day.YESTERDAY, NotesModel.day(at(18, 0), now, zone))
        assertEquals(NotesModel.Day.THIS_WEEK, NotesModel.day(at(17, 9), now, zone))
        assertEquals(NotesModel.Day.THIS_WEEK, NotesModel.day(at(13, 9), now, zone))
        assertEquals("seven days back is a date", NotesModel.Day.OLDER, NotesModel.day(at(12, 9), now, zone))
        assertEquals("a note from the future (clock skew) reads as today", NotesModel.Day.TODAY, NotesModel.day(at(20, 9), now, zone))
    }

    @Test fun theListShowsOneLineOfBodyPastATitleThatIsNotThere() {
        assertEquals("Milk, eggs", NotesModel.preview(note("g", "\n  Milk, eggs\nrice", title = "Groceries")))
        assertEquals("no title: the first line is the name, the preview starts at the second", "second", NotesModel.preview(note("n", "first\n\nsecond", title = "")))
        assertEquals("", NotesModel.preview(note("e", "", title = "Empty")))
        assertEquals("a bold word and a list marker are not words", "hio", NotesModel.preview(note("b", "**hio**", title = "T")))
        assertEquals("Buy milk", NotesModel.preview(note("t", "- [ ] Buy ==milk==", title = "T")))
        assertEquals("Heading", NotesModel.preview(note("h", "## Heading", title = "T")))
        assertEquals("an attachment's line is not a preview", "after", NotesModel.preview(note("a", "![p](desklink-attachment:" + "a".repeat(64) + ")\nafter", title = "T")))
    }

    @Test fun aTickOnACardDrawnFromAnOlderVersionDoesNotLandOnAnotherLine() {
        val drawn = CheckLine(1, "Eggs", false)
        assertEquals("- [x] Eggs".let { "Plan\n$it" }, NotesModel.tick("Plan\n- [ ] Eggs", drawn, true))
        // A line was inserted above meanwhile: line 1 is now another item, so nothing is ticked.
        val moved = "Plan\n- [ ] Milk\n- [ ] Eggs"
        assertEquals(moved, NotesModel.tick(moved, drawn, true))
    }
}
