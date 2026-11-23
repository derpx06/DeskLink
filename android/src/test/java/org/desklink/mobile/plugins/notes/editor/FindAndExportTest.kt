package org.desklink.mobile.plugins.notes.editor

import org.junit.Assert.*
import org.junit.Test

/** Notes 2K: find in note, the outline and export (Markdown, plain text, the print page). */
class FindAndExportTest {
    // ---- find ----

    @Test fun findIsCaseInsensitiveNonOverlappingAndInReadingOrder() {
        assertEquals(listOf(0 until 2, 2 until 4), FindInNote.inText("abab", "AB"))
        assertEquals(listOf(1 until 3), FindInNote.inText("xAby", "aB"))
        assertEquals(listOf(0 until 2), FindInNote.inText("aaa", "aa"))
        assertTrue(FindInNote.inText("abc", "").isEmpty()); assertTrue(FindInNote.inText("abc", "  ").isEmpty())
        assertTrue(FindInNote.inText("ab", "abc").isEmpty())
    }

    @Test fun findAcrossBlocksGivesBlockIndexAndOffsets() {
        val m = FindInNote.matches(listOf("one two", "", "Two and two"), "two")
        assertEquals(listOf(FindInNote.Match(0, 4, 7), FindInNote.Match(2, 0, 3), FindInNote.Match(2, 8, 11)), m)
    }

    @Test fun stepWrapsBothWaysAndSurvivesNoMatches() {
        assertEquals(1, FindInNote.step(0, 3, 1)); assertEquals(0, FindInNote.step(2, 3, 1)); assertEquals(2, FindInNote.step(0, 3, -1))
        assertEquals(0, FindInNote.step(5, 0, 1))
    }

    @Test fun findHighlightsAreDrawnOverTheTextAndTheCurrentOneIsMarked() {
        val colours = InlineColours(
            faint = androidx.compose.ui.graphics.Color.Gray, accent = androidx.compose.ui.graphics.Color.Blue, codeBg = androidx.compose.ui.graphics.Color.LightGray,
            highlight = androidx.compose.ui.graphics.Color.Yellow, palette = emptyMap(), mono = androidx.compose.ui.text.font.FontFamily.Monospace,
            find = androidx.compose.ui.graphics.Color.Green, findCurrent = androidx.compose.ui.graphics.Color.Red,
        )
        val hits = FindInNote.inText("**bold** bold", "bold")
        val out = InlineTransformation(true, colours, find = hits, findCurrent = hits[1]).filter(androidx.compose.ui.text.AnnotatedString("**bold** bold"))
        assertEquals("bold bold", out.text.text)   // markers hidden, the matches mapped onto what is shown
        val bgs = out.text.spanStyles.filter { it.item.background != androidx.compose.ui.graphics.Color.Unspecified }
        assertTrue(bgs.any { it.item.background == androidx.compose.ui.graphics.Color.Green && it.start == 0 && it.end == 4 })
        assertTrue(bgs.any { it.item.background == androidx.compose.ui.graphics.Color.Red && it.start == 5 && it.end == 9 })
    }

    // ---- outline ----

    @Test fun theOutlineListsHeadingsWithTheirLevels() {
        val s = EditorState.fromBody("# One\ntext\n## Two\n- a\n### Three **b**\n#### four")
        assertEquals(listOf(1 to "One", 2 to "Two", 3 to "Three **b**"), s.outline().map { it.level to it.title })
        assertTrue(EditorState.fromBody("no headings").outline().isEmpty())
    }

    // ---- export ----

    @Test fun markdownPutsTheTitleInFront() {
        assertEquals("# T\n\nbody **x**", NoteExport.markdown("T", "body **x**"))
        assertEquals("# T\n", NoteExport.markdown("  T ", ""))
        assertEquals("only body", NoteExport.markdown("", "only body"))
        assertEquals("# a b\n\nx", NoteExport.markdown("a\n b", "x"))
    }

    @Test fun fileNamesAreSafeAndNeverEmpty() {
        assertEquals("a b.md", NoteExport.fileName("a/b", "md"))
        assertEquals("note.md", NoteExport.fileName("  ...  ", "md"))
        assertEquals("note.md", NoteExport.fileName("", "md"))
        assertEquals(60 + 3, NoteExport.fileName("x".repeat(200), "md").length)
        assertFalse(NoteExport.fileName("a:b*c?\"d<e>|f\\g", "md").any { it in ":*?\"<>|\\/" })
    }

    private val sample = "# Plan\n\n**Bold** and <u>under</u> with [a link](https://a.io) and [[Other]]\n\n- one\n  - two\n1. first\n2. second\n- [x] done\n- [ ] open\n> quote\n> [!tip] hint\n\n```kotlin\nval x = 1 < 2\n```\n\n| A | B |\n| --- | --- |\n| 1 | 2 |\n\n<details>\n<summary>More</summary>\ninside\n</details>\n\n---\n<div>raw</div>"

    @Test fun plainTextShowsWhatAReaderSees() {
        val p = NoteExport.plain("My note", sample)
        assertTrue(p.startsWith("My note\n\nPlan\n"))
        assertTrue(p.contains("Bold and under with a link (https://a.io) and Other"))
        assertTrue(p.contains("• one\n  • two"))
        assertTrue(p.contains("1. first\n2. second"))
        assertTrue(p.contains("[x] done\n[ ] open"))
        assertTrue(p.contains("Tip: hint"))
        assertTrue(p.contains("val x = 1 < 2"))
        assertTrue(p.contains("A\tB\n1\t2"))
        assertTrue(p.contains("More\n  inside"))
        assertFalse(p.contains("**")); assertFalse(p.contains("<u>")); assertFalse(p.contains("[["))
        assertTrue(p.endsWith("<div>raw</div>\n"))
    }

    @Test fun htmlEscapesEverythingAndNeverRunsRawHtmlOrScriptLinks() {
        val h = NoteExport.html("<b>T</b>", "<script>alert(1)</script>\n\n[x](javascript:alert(1)) & <u>u</u>\n\n<div onclick=\"x\">raw</div>")
        assertFalse(h.contains("<script>")); assertFalse(h.contains("href=\"javascript"))
        assertTrue(h.contains("&lt;script&gt;")); assertTrue(h.contains("&lt;b&gt;T&lt;/b&gt;"))
        assertTrue(h.contains("&amp; <u>u</u>"))
        assertTrue(h.contains("<pre>&lt;div onclick=&quot;x&quot;&gt;raw&lt;/div&gt;</pre>"))
    }

    @Test fun htmlRendersEveryBlockKind() {
        val h = NoteExport.html("My note", sample, font = "serif", small = true)
        assertTrue(h.contains("<h1>My note</h1>")); assertTrue(h.contains("<h1>Plan</h1>"))
        assertTrue(h.contains("<b>Bold</b>")); assertTrue(h.contains("<a href=\"https://a.io\">a link</a>"))
        assertTrue(h.contains("margin-left:1.4em\">&bull; two"))
        assertTrue(h.contains("2. second")); assertTrue(h.contains("&#9745; <s>done</s>")); assertTrue(h.contains("&#9744; open"))
        assertTrue(h.contains("<blockquote>quote</blockquote>")); assertTrue(h.contains("class=\"callout tip\">hint"))
        assertTrue(h.contains("<pre>val x = 1 &lt; 2</pre>")); assertTrue(h.contains("<th>A</th>")); assertTrue(h.contains("<td>2</td>"))
        assertTrue(h.contains("<details open><summary>More</summary>")); assertTrue(h.contains("<hr>"))
        assertTrue(h.contains("Georgia")); assertTrue(h.contains("12pt"))
        assertFalse("no hex colour literal in the page", Regex("#[0-9a-fA-F]{6}").containsMatchIn(h))
    }

    @Test fun colourNamesBecomeClassesNotHex() {
        val h = NoteExport.inlineHtml("<span data-c=\"red\">r</span> ==h== `c`")
        assertEquals("<span class=\"c-red\">r</span> <mark>h</mark> <code>c</code>", h)
    }
}
