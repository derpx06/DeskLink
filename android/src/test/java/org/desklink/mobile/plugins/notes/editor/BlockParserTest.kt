package org.desklink.mobile.plugins.notes.editor

import androidx.compose.ui.text.TextRange
import org.desklink.mobile.plugins.notes.editor.Block.*
import org.junit.Assert.*
import org.junit.Test
import kotlin.random.Random

class BlockParserTest {
    private val corpus: List<String> = listOf(
        "", "\n", "\n\n", "hello", "hello\n", "a\n\nb", "  indented", "\ttab", "trailing  ",
        "# One", "## Two", "### Three", "#### Four", "#nospace", "# ", "#", "###### Six", "####### Seven",
        "- a", "* a", "- ", "-", "  - nested", "    - deeper", " - odd indent", "- a\n  - b\n    - c\n- d",
        "-  two spaces", "* a\n- b", "1. one", "1. a\n2. b\n3. c", "   1. sub", "  1. two-space sub", "01. zero", "9999999999. big", "1.x", "1. ",
        "- [ ] todo", "- [x] done", "- [X] big x", "  - [ ] nested todo", "- [ ]", "- [ ] ",
        "> quote", ">tight", ">", "> ", "> > nested", "> >", "> a\n> b", "> [!note] hello", "> [!tip] t", "> [!warning] w", "> [!important] i",
        "> [!note]", "> [!note] ", "> [!NOTE] upper", "> [!bogus] unknown", "> [!danger] d",
        "```", "```kotlin\nfun x() {}\n```", "```\nunterminated", "```\n", "```kotlin\n# not a heading\n- not a bullet\n```\nafter", "```\n```", "``` x`y", "````",
        "---", "***", "___", "----", "--- ", "a\n---\nb",
        "| a | b |\n|---|---|\n| 1 | 2 |", "| a | b |\n| --- | :-: |\n| 1 | 2 |\ntext", "| a |\n| b |", "| a | b |\n|---|\n", "|a|b|\n|:--|--:|\n|x\\|y|z|", "|",
        "<details>\n<summary>S</summary>\nbody\n</details>", "<details>\n<summary>S</summary>\n\n- a\n\n```\nc\n```\n</details>\nafter",
        "<details>\n<summary>S</summary>\n</details>", "<details>\nno summary\n</details>", "<details>\n<summary>S</summary>\nunclosed",
        "<details>\n<summary>O</summary>\n<details>\n<summary>I</summary>\nx\n</details>\n</details>",
        "<div class=\"x\">\nhtml\n</div>\n\ntext", "<!-- comment -->", "<br>", "<img src=\"a.png\">", "<u>under</u> line", "<span data-c=\"red\">red</span>",
        "[^1]: footnote", "text[^1]\n\n[^1]: note",
        "line one\r\nline two\r\n", "mixed\r\nline\nend", "emoji 😀 text\n- 🎉 item", "مرحبا بالعالم\n- عنصر", "# עברית", "日本語のメモ #タグ",
        "**bold** *it* ~~s~~ ==h== `c` [t](u) [[l]] #tag", "- [ ] a\n- [x] b\n\n1. c\n2. d\n\n> q\n\n---\n\n```\ncode\n```",
        "# Title\n\nSee #todo and #work/2026. [[Plan B]]\n",
        "see [docs](https://a.io/x) or https://b.io/y. #todo [[Plan B]]",
        "\n\n\n# lots\n\n\n\n", "- a\n\n- b", "1. a\n1. a\n1. a", "3. start", "![img](desklink-attachment:abc)",
    )

    private fun lf(s: String) = s.replace("\r\n", "\n")

    @Test fun corpusIsAtLeastSixty() = assertTrue(corpus.size >= 60)

    @Test fun serialiseOfParseIsExactForEveryCorpusInput() {
        for (x in corpus) assertEquals("input: ${x.replace("\n", "\\n")}", lf(x), BlockParser.serialise(BlockParser.parse(x)))
    }

    @Test fun parseIsAFixedPoint() {
        for (x in corpus) {
            val p = BlockParser.parse(x)
            assertEquals(p, BlockParser.parse(BlockParser.serialise(p)))
        }
    }

    @Test fun randomLineSoupRoundTrips() {
        val atoms = listOf("#", "##", "###", "- ", "* ", "1. ", "[ ] ", "[x] ", "> ", "[!note] ", "```", "---", "|", "<details>", "</details>",
            "<summary>", "</summary>", "x", " ", "  ", "   ", "\n", "\n", "\n", "\r\n", "<div>", "[^1]:", "é", "😀", "-", ":", "\\|", "`")
        val rnd = Random(42)
        repeat(3000) {
            val x = buildString { repeat(rnd.nextInt(1, 30)) { append(atoms[rnd.nextInt(atoms.size)]) } }
            val p = BlockParser.parse(x)
            assertEquals("input: ${x.replace("\n", "\\n")}", lf(x), BlockParser.serialise(p))
            assertEquals(p, BlockParser.parse(BlockParser.serialise(p)))
        }
    }

    // ---- structure ----

    private fun one(s: String) = BlockParser.parse(s).single()

    @Test fun headings() {
        assertEquals(Heading(1, "One"), one("# One"))
        assertEquals(Heading(2, "Two"), one("## Two"))
        assertEquals(Heading(3, "Three"), one("### Three"))
        assertEquals(Paragraph("#### Four"), one("#### Four"))
        assertEquals(Paragraph("#nospace"), one("#nospace"))
        assertEquals(Heading(1, ""), one("# "))
    }

    @Test fun lists() {
        assertEquals(Bullet(0, "a", '-'), one("- a"))
        assertEquals(Bullet(0, "a", '*'), one("* a"))
        assertEquals(listOf(Bullet(0, "a"), Bullet(1, "b"), Bullet(2, "c"), Bullet(0, "d")), BlockParser.parse("- a\n  - b\n    - c\n- d"))
        assertEquals(Paragraph(" - odd"), one(" - odd"))
        assertEquals(Numbered(0, 12, "x"), one("12. x"))
        assertEquals(Numbered(1, 1, "sub"), one("   1. sub"))
        assertEquals(Paragraph("01. zero"), one("01. zero"))
    }

    @Test fun todos() {
        assertEquals(Todo(false, 0, "a"), one("- [ ] a"))
        assertEquals(Todo(true, 1, "b"), one("  - [x] b"))
        assertEquals(Bullet(0, "[X] big"), one("- [X] big"))
    }

    @Test fun quotesAndCallouts() {
        assertEquals(Quote("q"), one("> q"))
        assertEquals(Callout("note", "hi"), one("> [!note] hi"))
        assertEquals(Callout("warning", ""), one("> [!warning]"))
        assertEquals(Quote("[!bogus] x"), one("> [!bogus] x"))
        assertEquals(Quote("[!NOTE] x"), one("> [!NOTE] x"))
        assertEquals(Raw(listOf("> > nested")), one("> > nested"))
        assertEquals(Paragraph(">tight"), one(">tight"))
    }

    @Test fun code() {
        assertEquals(Code("kotlin", listOf("fun x() {}"), true), one("```kotlin\nfun x() {}\n```"))
        assertEquals(Code("", listOf("a", "b"), false), one("```\na\nb"))
        val p = BlockParser.parse("```\n# h\n```\nafter")
        assertEquals(2, p.size)
        assertEquals(Paragraph("after"), p[1])
        assertEquals("# h", (p[0] as Code).text)
    }

    @Test fun dividerAndTable() {
        assertEquals(Divider("---"), one("---"))
        assertEquals(Paragraph("----"), one("----"))
        val t = one("| a | b |\n|---|---|\n| 1 | 2 |") as Table
        assertEquals(listOf(listOf("a", "b"), listOf("---", "---"), listOf("1", "2")), t.rows)
        assertEquals("| a | b |\n|---|---|\n| 1 | 2 |", t.text)
        // an edited cell re-serialises canonically
        val edited = t.copy(rows = t.rows.toMutableList().also { it[2] = listOf("1", "x|y") })
        assertEquals("| a | b |\n| --- | --- |\n| 1 | x\\|y |", edited.text)
        assertEquals(listOf(Paragraph("| a |"), Paragraph("| b |")), BlockParser.parse("| a |\n| b |"))
    }

    @Test fun toggles() {
        val t = one("<details>\n<summary>S</summary>\n- a\n\n```\nc\n```\n</details>") as Toggle
        assertEquals("S", t.summary)
        assertEquals(listOf(Bullet(0, "a"), Paragraph(""), Code("", listOf("c"))), t.children)
        val n = one("<details>\n<summary>O</summary>\n<details>\n<summary>I</summary>\nx\n</details>\n</details>") as Toggle
        assertTrue(n.children.single() is Toggle)
        assertEquals(Toggle("S", emptyList()), one("<details>\n<summary>S</summary>\n</details>"))
        assertTrue(one("<details>\nno summary\n</details>") is Raw)
        assertTrue(BlockParser.parse("<details>\n<summary>S</summary>\nunclosed").first() is Raw)
    }

    @Test fun unknownConstructsStayRaw() {
        assertEquals(Raw(listOf("<div class=\"x\">", "html", "</div>")), BlockParser.parse("<div class=\"x\">\nhtml\n</div>\n\ntext").first())
        assertEquals(Raw(listOf("[^1]: footnote")), one("[^1]: footnote"))
        assertEquals(Paragraph("<u>under</u> line"), one("<u>under</u> line"))
    }

    @Test fun crlfNormalisedOnce() {
        assertEquals(listOf(Paragraph("a"), Paragraph("b"), Paragraph("")), BlockParser.parse("a\r\nb\r\n"))
        assertEquals("mixed\nline\nend", BlockParser.serialise(BlockParser.parse("mixed\r\nline\nend")))
    }

    @Test fun emptyBodyIsOneEmptyParagraph() = assertEquals(listOf(Paragraph("")), BlockParser.parse(""))

    @Test fun renumberedRuns() {
        val r = BlockParser.renumbered(BlockParser.parse("1. a\n1. b\n   1. c\n   5. d\n7. e\n\n3. f"))
        assertEquals(listOf(1, 2, 1, 2, 3, null, 1), r.map { (it as? Numbered)?.number })
    }

    @Test fun blockKeysAreUniqueAndOutsideEquality() {
        val a = BlockParser.parse("x\nx")
        assertEquals(a[0], a[1]); assertNotEquals(a[0].key, a[1].key)
    }

    // ---- tags: parity cases from DeskLink notes_md.rs ----

    @Test fun tagsDesktopParity() {
        assertEquals(listOf("todo"), Tags.extract("see [docs](https://a.io/x) or https://b.io/y. #todo [[Plan B]]"))
        assertEquals(emptyList<String>(), Tags.extract("# Title\n## Two\n### Three"))
        assertEquals(listOf("nospace"), Tags.extract("#nospace"))
        assertEquals(listOf("a", "b"), Tags.extract("#A and (#b) #a"))
        assertEquals(emptyList<String>(), Tags.extract("#123 #2026 a#b http://x.io/#frag"))
        assertEquals(listOf("2026a", "work/2026", "end"), Tags.extract("#2026a #work/2026/ #end-"))
        assertEquals(emptyList<String>(), Tags.extract("```\n#in-fence\n```\n`#inline` [[#wiki]]"))
        assertEquals(listOf("after"), Tags.extract("```\n#in\n```\n#after"))
        assertEquals(listOf("タグ", "हिंदी"), Tags.extract("日本語 #タグ #हिंदी"))
        assertEquals(listOf("x".repeat(50)), Tags.extract("#" + "x".repeat(50)))
        assertEquals(emptyList<String>(), Tags.extract("#" + "x".repeat(51)))
        assertEquals(listOf("bold"), Tags.extract("**#bold**"))
    }

    // ---- inline marks ----

    private fun tog(t: String, a: Int, b: Int, m: Mark) = InlineMarks.toggleMark(t, TextRange(a, b), m)

    @Test fun wrapAndUnwrap() {
        val r = tog("hello world", 0, 5, Mark.Bold)
        assertEquals("**hello** world", r.text); assertEquals(TextRange(2, 7), r.selection)
        val u = tog(r.text, r.selection.start, r.selection.end, Mark.Bold)
        assertEquals("hello world", u.text); assertEquals(TextRange(0, 5), u.selection)
        assertEquals("~~a~~", tog("a", 0, 1, Mark.Strike).text)
        assertEquals("==a==", tog("a", 0, 1, Mark.Highlight).text)
        assertEquals("`a`", tog("a", 0, 1, Mark.Code).text)
        assertEquals("<u>a</u>", tog("a", 0, 1, Mark.Underline).text)
        assertEquals("<span data-c=\"red\">a</span>", tog("a", 0, 1, Mark.Colour("red")).text)
        assertEquals("*a*", tog("a", 0, 1, Mark.Italic).text)
    }

    @Test fun collapsedInsertsMarkers() {
        val r = tog("ab", 1, 1, Mark.Bold)
        assertEquals("a****b", r.text); assertEquals(TextRange(3), r.selection)
    }

    @Test fun whitespaceEdgesMoveOutside() = assertEquals(" **a** ", tog(" a ", 0, 3, Mark.Bold).text)

    @Test fun boldAndItalicTogether() {
        val b = tog("x", 0, 1, Mark.Bold)
        val bi = tog(b.text, b.selection.start, b.selection.end, Mark.Italic)
        assertEquals("***x***", bi.text)
        assertEquals(setOf(Mark.Bold, Mark.Italic), InlineMarks.activeMarks(bi.text, bi.selection))
        val noBold = tog(bi.text, bi.selection.start, bi.selection.end, Mark.Bold)
        assertEquals("*x*", noBold.text)
        assertEquals("**x**", tog(bi.text, bi.selection.start, bi.selection.end, Mark.Italic).text)
    }

    @Test fun differentKindsNestWhenWhollyInside() {
        val r = tog("**a b** c", 0, 9, Mark.Strike)
        assertEquals("~~**a b** c~~", r.text)
        val inner = tog("**a b** c", 2, 3, Mark.Highlight)
        assertEquals("**==a== b** c", inner.text)
    }

    @Test fun partialOverlapIsNoOp() {
        val t = "**ab** cd"
        assertEquals(t, tog(t, 4, 8, Mark.Italic).text)
    }

    @Test fun wrapOverSameKindMerges() = assertEquals("**a b c**", tog("a **b** c", 0, 9, Mark.Bold).text)

    @Test fun selectionOfWholeSpanUnwraps() = assertEquals("a", tog("**a**", 0, 5, Mark.Bold).text)

    @Test fun colourReplaceAndRemove() {
        val t = "<span data-c=\"red\">a</span>"
        val b = tog(t, 19, 20, Mark.Colour("blue"))
        assertEquals("<span data-c=\"blue\">a</span>", b.text)
        assertEquals("a", tog(t, 19, 20, Mark.Colour("red")).text)
    }

    @Test fun activeMarksAtCaret() {
        assertEquals(setOf(Mark.Bold), InlineMarks.activeMarks("a **b** c", TextRange(4)))
        assertEquals(emptySet<Mark>(), InlineMarks.activeMarks("a **b** c", TextRange(0)))
        assertEquals(setOf(Mark.Code), InlineMarks.activeMarks("x `c` y", TextRange(3)))
        assertEquals(setOf(Mark.Underline, Mark.Colour("green")), InlineMarks.activeMarks("<u><span data-c=\"green\">z</span></u>", TextRange(25)))
        assertEquals(emptySet<Mark>(), InlineMarks.activeMarks("2 * 3 * 4", TextRange(4)))
    }

    @Test fun linkInsert() {
        val r = InlineMarks.insertLink("see here", TextRange(4, 8), "https://a.io/x (1)")
        assertEquals("see [here](https://a.io/x%20%281%29)", r.text)
        assertEquals(TextRange(5, 9), r.selection)
        assertEquals("[https://a.io](https://a.io)", InlineMarks.insertLink("", TextRange(0), "https://a.io").text)
    }
}
