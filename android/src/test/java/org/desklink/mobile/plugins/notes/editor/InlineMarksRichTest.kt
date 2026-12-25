package org.desklink.mobile.plugins.notes.editor

import androidx.compose.ui.text.TextRange
import androidx.compose.ui.text.input.TextFieldValue
import org.junit.Assert.*
import org.junit.Test

/** Notes 2K: underline, colour, highlight, links, clear formatting and the format painter, as plain markdown/HTML in the text. */
class InlineMarksRichTest {
    private fun r(t: String, a: Int, b: Int = a) = TextRange(a, b)
    private fun tog(t: String, a: Int, b: Int, m: Mark) = InlineMarks.toggleMark(t, r(t, a, b), m)

    @Test fun underlineColourAndHighlightWrapAndUnwrap() {
        val u = tog("hello world", 0, 5, Mark.Underline); assertEquals("<u>hello</u> world", u.text)
        assertEquals("hello world", InlineMarks.toggleMark(u.text, u.selection, Mark.Underline).text)
        val c = tog("hello world", 6, 11, Mark.Colour("red")); assertEquals("hello <span data-c=\"red\">world</span>", c.text)
        val h = tog("hello world", 0, 5, Mark.Highlight); assertEquals("==hello== world", h.text)
    }

    /** Bold, a word, bold again: the word stays bold and what comes next is not. */
    @Test fun pressedAgainAtTheEndItLeavesTheMark() {
        assertEquals(InlineMarks.Result("a **b** c", r("", 7)), tog("a **b** c", 5, 5, Mark.Bold))
        assertEquals(InlineMarks.Result("<u>b</u>", r("", 8)), tog("<u>b</u>", 4, 4, Mark.Underline))
        assertEquals("inside the word it is taken off", "a bb c", tog("a **bb** c", 5, 5, Mark.Bold).text)
        // Nothing typed: the pair goes again.
        for (m in listOf(Mark.Bold, Mark.Italic, Mark.Code, Mark.Highlight, Mark.Underline)) {
            val empty = tog("ab", 1, 1, m)
            assertEquals("$m", InlineMarks.Result("ab", r("", 1)), InlineMarks.toggleMark(empty.text, empty.selection, m))
        }
    }

    @Test fun recolouringReplacesTheTagInsteadOfNesting() {
        val c = tog("a b", 2, 3, Mark.Colour("red"))
        val d = InlineMarks.toggleMark(c.text, c.selection, Mark.Colour("blue"))
        assertEquals("a <span data-c=\"blue\">b</span>", d.text)
        assertEquals("a b", InlineMarks.toggleMark(d.text, d.selection, Mark.Colour("blue")).text)
    }

    @Test fun marksNestWhenOneIsInsideTheOther() {
        var x = tog("big words here", 4, 9, Mark.Bold)
        x = InlineMarks.toggleMark(x.text, x.selection, Mark.Underline)
        x = InlineMarks.toggleMark(x.text, x.selection, Mark.Highlight)
        x = InlineMarks.toggleMark(x.text, x.selection, Mark.Colour("green"))
        assertEquals("big **<u>==<span data-c=\"green\">words</span>==</u>** here", x.text)
        val marks = InlineMarks.activeMarks(x.text, x.selection)
        assertEquals(setOf(Mark.Bold, Mark.Underline, Mark.Highlight, Mark.Colour("green")), marks)
        // the whole thing still parses as four spans around "words"
        assertEquals(4, InlineMarks.spans(x.text).size)
    }

    @Test fun aSelectionCuttingThroughADelimiterIsLeftAlone() {
        val t = "a <u>bc</u> d"
        val res = InlineMarks.toggleMark(t, r(t, 0, 7), Mark.Highlight)   // ends inside <u>..</u>
        assertEquals(t, res.text)
    }

    @Test fun malformedHtmlMarksAreNotSpans() {
        assertTrue(InlineMarks.spans("<u>open only").isEmpty())
        assertTrue(InlineMarks.spans("</u> close only <span data-c=\"red\">x").isEmpty())
        assertEquals(1, InlineMarks.spans("<span data-c=\"red\">x</span>").size)
    }

    // ---- links ----

    @Test fun insertLinkTurnsTheSelectionIntoTheLabel() {
        val x = InlineMarks.insertLink("see docs now", r("", 4, 8), "https://a.io/x (y)")
        assertEquals("see [docs](https://a.io/x%20%28y%29) now", x.text)
    }

    @Test fun pastingAnAddressOverASelectionMakesALink() {
        val old = TextFieldValue("see docs now", TextRange(4, 8))
        val new = TextFieldValue("see https://a.io/x now", TextRange(4 + "https://a.io/x".length))
        assertEquals("see [docs](https://a.io/x) now", InlineMarks.pasteOverSelection(old, new)!!.text)
    }

    @Test fun otherPastesAndTypingAreNotLinks() {
        val old = TextFieldValue("see docs now", TextRange(4, 8))
        fun pasted(s: String) = TextFieldValue("see $s now", TextRange(4 + s.length))
        assertNull(InlineMarks.pasteOverSelection(old, pasted("plain words")))
        assertNull(InlineMarks.pasteOverSelection(old, pasted("https://a.io two")))
        assertNull(InlineMarks.pasteOverSelection(old, pasted("x")))
        assertNull(InlineMarks.pasteOverSelection(TextFieldValue("see docs now", TextRange(5)), pasted("https://a.io")))
        assertNull(InlineMarks.pasteOverSelection(old, TextFieldValue("see https://a.io now", TextRange(4, 8), composition = TextRange(4, 8))))
        assertNull(InlineMarks.pasteOverSelection(TextFieldValue("see   now", TextRange(4, 6)), pasted("https://a.io")))
    }

    @Test fun aLinkIsFoundEditedAndRemoved() {
        val t = "go [docs](https://a.io) and [[Plan]]"
        assertEquals("https://a.io", InlineMarks.linkAt(t, r(t, 5))!!.url)
        assertNull("a note link is not a web link", InlineMarks.linkAt(t, r(t, 30)))
        assertNull(InlineMarks.linkAt(t, r(t, 0)))
        assertEquals("go [docs](https://b.io) and [[Plan]]", InlineMarks.editLink(t, r(t, 5), "https://b.io")!!.text)
        assertEquals("go docs and [[Plan]]", InlineMarks.editLink(t, r(t, 5), "")!!.text)
        assertNull(InlineMarks.editLink(t, r(t, 0), "x"))
    }

    // ---- clear formatting and the painter ----

    @Test fun clearFormattingKeepsTheWordsAndMovesTheSelection() {
        val t = "a **b** <u>c</u> [d](https://x.io) ==e== <span data-c=\"red\">f</span> `g`"
        val all = InlineMarks.clearFormatting(t, r(t, 0, 0))
        assertEquals("a b c d e f g", all.text)
        val part = InlineMarks.clearFormatting(t, r(t, 2, 7))
        assertEquals("a b <u>c</u> [d](https://x.io) ==e== <span data-c=\"red\">f</span> `g`", part.text)
        assertEquals(TextRange(2, 3), part.selection)
    }

    @Test fun clearingAnUnformattedTextChangesNothing() {
        val x = InlineMarks.clearFormatting("plain text", r("", 2, 5))
        assertEquals("plain text", x.text); assertEquals(TextRange(2, 5), x.selection)
    }

    @Test fun theFormatPainterCopiesMarksAndAppliesThemInPlaceOfTheOldOnes() {
        val src = "**<u>one</u>** two ==three=="
        val copied = InlineMarks.formatOf(src, r(src, 5, 8))
        assertEquals(setOf(Mark.Bold, Mark.Underline), copied.toSet())
        val x = InlineMarks.paintFormat("alpha beta", r("", 6, 10), copied)
        assertEquals(setOf(Mark.Bold, Mark.Underline), InlineMarks.activeMarks(x.text, x.selection))
        assertTrue(x.text.startsWith("alpha ")); assertTrue(x.text.contains("beta"))
        // painting over a marked word replaces its marks
        val y = InlineMarks.paintFormat("==hl== z", r("", 2, 4), listOf(Mark.Italic))
        assertEquals("*hl* z", y.text.replace("====", ""))
        // a caret paints nothing
        assertEquals("abc", InlineMarks.paintFormat("abc", r("", 1), listOf(Mark.Bold)).text)
    }
}
