package org.desklink.mobile.plugins.notes.editor

import androidx.compose.ui.text.TextRange
import androidx.compose.ui.text.input.TextFieldValue
import org.desklink.mobile.plugins.notes.editor.Block.*
import org.junit.Assert.*
import org.junit.Test

class EditorStateTest {
    private fun st(body: String, fits: (String) -> Boolean = { true }) = EditorState.fromBody(body, fits)
    private fun EditorState.key(i: Int) = blocks[i].key
    private fun EditorState.types() = blocks.map { it.type }
    private fun EditorState.texts() = blocks.map { it.value.text }
    private fun v(t: String, at: Int = t.length) = TextFieldValue(t, TextRange(at))

    /** After Enter the new line's field gets the cursor some frames later; what the old field is typed meanwhile belongs to the new line. */
    @Test fun typingBeforeTheCursorArrivesGoesToTheNewLine() {
        val s = st("abcd"); val c = EditorController(s); val old = s.key(0)
        c.arrived(old)
        c.onValue(old, v("ab\ncd", 3)) // Enter in the middle: "cd" is the new line
        c.onValue(old, v("ab\nxcd", 4)); c.onValue(old, v("ab\nxycd", 5)); c.onValue(old, v("ab\nxcd", 4))
        assertEquals(listOf("ab", "xcd"), s.texts())
        c.redrawn(old) // drawn again as "ab"
        c.onValue(old, v("abz"))
        assertEquals(listOf("ab", "xzcd"), s.texts())
        c.onValue(old, v("abz\n")); c.onValue(old, v("abz\nq")) // Enter again, still on the way
        assertEquals(listOf("ab", "xz", "qcd"), s.texts())
        c.arrived(s.key(2)); c.redrawn(old)
        c.onValue(old, v("ab!")) // a tap back into the first line
        assertEquals("ab!", s.texts()[0])
    }

    @Test fun bodyRoundTrip() {
        val b = "# T\n\n- a\n  - b\n- [ ] c\n\n```\nx\n```\n> q\n---\nend"
        assertEquals(b, st(b).toBody())
    }

    @Test fun splitParagraphAndHeading() {
        val s = st("hello world")
        val r = s.splitAt(s.key(0), 5) as EditResult.Focus
        assertEquals(listOf("hello", " world"), s.texts())
        assertEquals(s.key(1), r.key); assertEquals(TextRange(0), r.selection)
        val h = st("# Title"); h.splitAt(h.key(0), 5)
        assertEquals(listOf(BlockType.H1, BlockType.PARAGRAPH), h.types())
        val h0 = st("# Title"); val r0 = h0.splitAt(h0.key(0), 0) as EditResult.Focus
        assertEquals(listOf(BlockType.PARAGRAPH, BlockType.H1), h0.types()); assertEquals(h0.key(1), r0.key)
    }

    @Test fun splitContinuesLists() {
        val s = st("1. a\n2. b"); s.splitAt(s.key(1), 1)
        assertEquals("1. a\n2. b\n3. ", s.toBody())
        val t = st("- [x] done"); t.splitAt(t.key(0), 4)
        assertEquals("- [x] done\n- [ ] ", t.toBody())
        val b = st("  - a"); b.splitAt(b.key(0), 1); assertEquals("  - a\n  - ", b.toBody())
    }

    @Test fun enterOnEmptyListItemBecomesParagraph() {
        for (src in listOf("- ", "1. ", "- [ ] ", "> ")) {
            val s = st("x\n$src"); val r = s.splitAt(s.key(1), 0) as EditResult.Focus
            assertEquals(BlockType.PARAGRAPH, s.types()[1]); assertEquals(s.key(1), r.key); assertEquals(2, s.blocks.size)
        }
    }

    @Test fun enterInCodeInsertsNewlineAndExitsOnBlankLine() {
        val s = st("```\nab\n```")
        s.splitAt(s.key(0), 1)
        assertEquals("a\nb", s.texts()[0])
        val e = st("```\na\n\n```"); val r = e.splitAt(e.key(0), 2) as EditResult.Focus
        assertEquals(listOf(BlockType.CODE, BlockType.PARAGRAPH), e.types()); assertEquals("a", e.texts()[0]); assertEquals(e.key(1), r.key)
    }

    @Test fun enterOnDividerAddsParagraph() {
        val s = st("---"); s.splitAt(s.key(0), 0); assertEquals(listOf(BlockType.DIVIDER, BlockType.PARAGRAPH), s.types())
    }

    @Test fun backspaceConvertsThenMerges() {
        val s = st("a\n## b")
        val r1 = s.mergeWithPrevious(s.key(1)) as EditResult.Focus
        assertEquals(listOf(BlockType.PARAGRAPH, BlockType.PARAGRAPH), s.types()); assertEquals(2, s.blocks.size); assertEquals(s.key(1), r1.key)
        val r2 = s.mergeWithPrevious(s.key(1)) as EditResult.Focus
        assertEquals(listOf("ab"), s.texts()); assertEquals(TextRange(1), r2.selection)
        assertEquals(EditResult.NoOp, s.mergeWithPrevious(s.key(0)))
    }

    @Test fun backspaceAfterDividerAndCode() {
        val d = st("---\nx"); d.mergeWithPrevious(d.key(1)); assertEquals(listOf("x"), d.texts())
        val c = st("```\na\n```\nx"); assertEquals(EditResult.NoOp, c.mergeWithPrevious(c.key(1)))
        val c2 = st("```\na\n```\n"); c2.mergeWithPrevious(c2.key(1)); assertEquals(1, c2.blocks.size)
        val dv = st("x\n---"); dv.mergeWithPrevious(dv.key(1)); assertEquals(listOf("x"), dv.texts())
    }

    @Test fun setTypeKeepsTextAndLevel() {
        val s = st("  - item"); s.setType(s.key(0), BlockType.TODO)
        assertEquals("  - [ ] item", s.toBody())
        s.setType(s.key(0), BlockType.H2); assertEquals("## item", s.toBody())
        s.toggleType(s.key(0), BlockType.H2); assertEquals("item", s.toBody())
        s.setType(s.key(0), BlockType.CALLOUT); assertEquals("> [!note] item", s.toBody())
        s.setType(s.key(0), BlockType.CODE); assertEquals("```\nitem\n```", s.toBody())
        s.setType(s.key(0), BlockType.PARAGRAPH); assertEquals("item", s.toBody())
    }

    @Test fun dividerTableToggleOnTextAddsAfter() {
        val s = st("keep"); s.setType(s.key(0), BlockType.DIVIDER)
        assertEquals("keep\n---\n", s.toBody())
        val e = st(""); e.setType(e.key(0), BlockType.TABLE)
        assertEquals(BlockType.TABLE, e.types()[0])
        assertTrue(e.toBody().startsWith("| "))
        val t = st("x"); t.setType(t.key(0), BlockType.TOGGLE); assertEquals(BlockType.TOGGLE, t.types()[0])
        assertEquals(t.toBody(), EditorState.fromBody(t.toBody()).toBody())
    }

    @Test fun indentOutdent() {
        val s = st("- a\n- b\n- c")
        assertEquals(EditResult.NoOp, s.indent(s.key(0)))
        s.indent(s.key(1)); assertEquals("- a\n  - b\n- c", s.toBody())
        assertEquals(EditResult.NoOp, s.indent(s.key(1)))       // already one deeper than the one above
        s.indent(s.key(2)); assertEquals("- a\n  - b\n  - c", s.toBody())
        s.outdent(s.key(1)); s.outdent(s.key(2)); assertEquals("- a\n- b\n- c", s.toBody())
        assertEquals(EditResult.NoOp, s.outdent(s.key(2)))
        val p = st("a\nb"); assertEquals(EditResult.NoOp, p.indent(p.key(1)))
    }

    @Test fun numberedRenumbersOnSerialise() {
        val s = st("1. a\n2. b\n3. c")
        s.deleteBlock(s.key(1))
        assertEquals("1. a\n2. c", s.toBody())
        s.moveUp(s.key(1)); assertEquals("1. c\n2. a", s.toBody())
        assertEquals(listOf(1, 2), s.displayNumbers())
        val n = st("1. a\n2. b"); n.indent(n.key(1)); assertEquals("1. a\n   1. b", n.toBody())
    }

    @Test fun moves() {
        val s = st("a\nb\nc")
        s.moveDown(s.key(0)); assertEquals(listOf("b", "a", "c"), s.texts())
        s.moveTo(s.key(2), 0); assertEquals(listOf("c", "b", "a"), s.texts())
        assertEquals(EditResult.NoOp, s.moveUp(s.key(0)))
        assertEquals(EditResult.NoOp, s.moveDown(s.key(2)))
    }

    @Test fun todoToggleAndInsertAndDelete() {
        val s = st("- [ ] a"); s.toggleTodo(s.key(0)); assertEquals("- [x] a", s.toBody())
        assertEquals(EditResult.NoOp, st("a").let { it.toggleTodo(it.key(0)) })
        s.insertBlockAfter(s.key(0), BlockType.TODO); assertEquals("- [x] a\n- [ ] ", s.toBody())
        s.insertBlockAfter(s.key(1), BlockType.DIVIDER); assertEquals(BlockType.DIVIDER, s.types()[2]); assertEquals(4, s.blocks.size)
        val d = st("only"); d.deleteBlock(d.key(0)); assertEquals(listOf(""), d.texts())
    }

    @Test fun shortcutsConvertAndStripTrigger() {
        val cases = listOf("# " to "# x", "## " to "## x", "### " to "### x", "- " to "- x", "* " to "- x", "1. " to "1. x",
            "[] " to "- [ ] x", "> " to "> x")
        for ((trig, out) in cases) {
            val s2 = st("")
            // the trigger is typed one character at a time, then the text
            var typed = ""
            for (c in trig) {
                typed += c
                assertTrue(s2.update(s2.key(0), v(typed)) !is EditResult.TooLong)
            }
            s2.update(s2.key(0), v(s2.blocks[0].value.text + "x"))
            assertEquals("trigger '$trig'", out, s2.toBody())
        }
    }

    @Test fun codeAndDividerShortcuts() {
        val c = st(""); for (t in listOf("`", "``", "```")) c.update(c.key(0), v(t))
        assertEquals(BlockType.CODE, c.types()[0]); assertEquals("", c.texts()[0])
        val d = st(""); for (t in listOf("-", "--", "---")) d.update(d.key(0), v(t))
        assertEquals(listOf(BlockType.DIVIDER, BlockType.PARAGRAPH), d.types())
    }

    @Test fun shortcutIgnoredDuringImeComposition() {
        val s = st("#")
        val composing = TextFieldValue("# ", TextRange(2), composition = TextRange(0, 2))
        s.update(s.key(0), composing)
        assertEquals(BlockType.PARAGRAPH, s.types()[0]); assertEquals("# ", s.texts()[0])
        // committing without the composition now would convert, but only for a one-char append
        val s2 = st("#"); s2.update(s2.key(0), v("# ")); assertEquals(BlockType.H1, s2.types()[0])
    }

    @Test fun shortcutNeedsASingleTypedCharacterAtTheCaret() {
        val s = st(""); s.update(s.key(0), v("# pasted text")); assertEquals(BlockType.PARAGRAPH, s.types()[0])
        val m = st("a # b"); m.update(m.key(0), v("a # bc")); assertEquals(BlockType.PARAGRAPH, m.types()[0])
        val h = st("# x"); h.update(h.key(0), v("# xy")); assertEquals(BlockType.H1, h.types()[0])
        val b = st("- a"); b.update(b.key(0), v("- ")); assertEquals(BlockType.BULLET, b.types()[0])
    }

    @Test fun sizeGuardRefusesGrowthOnly() {
        val s = st("abc") { it.length <= 6 }
        assertEquals(EditResult.TooLong, s.update(s.key(0), v("abcdefgh")))
        assertEquals("abc", s.toBody())
        assertTrue(s.update(s.key(0), v("abcdef")) is EditResult.Focus)
        assertEquals(EditResult.TooLong, s.splitAt(s.key(0), 3))
        assertEquals(EditResult.TooLong, s.setType(s.key(0), BlockType.H1))
        assertTrue(s.update(s.key(0), v("ab")) is EditResult.Focus)           // shrinking is always allowed
        assertTrue(s.wouldExceed(5, extra = 4)); assertFalse(s.wouldExceed(6, extra = 4))
    }

    @Test fun slashDetection() {
        fun q(t: String, at: Int = t.length) = SlashMenu.detect(v(t, at))
        assertEquals(SlashQuery(0, 1, ""), q("/"))
        assertEquals(SlashQuery(0, 5, "head"), q("/head"))
        assertEquals(SlashQuery(4, 6, "h"), q("abc /h"))
        assertNull(q("and/or")); assertNull(q("a /b c")); assertNull(q("http://x")); assertNull(q("1/2"))
        assertNull(SlashMenu.detect(TextFieldValue("/h", TextRange(2), composition = TextRange(0, 2))))
        assertEquals(SlashQuery(0, 2, "h"), q("/h tail", 2))
    }

    @Test fun slashFilterRanking() {
        assertEquals(SlashMenu.ITEMS, SlashMenu.filter(""))
        assertEquals(listOf("heading1", "heading2", "heading3"), SlashMenu.filter("head").map { it.id })
        assertEquals("todo", SlashMenu.filter("task").first().id)
        assertEquals("heading1", SlashMenu.filter("h1").first().id)
        assertEquals(listOf("numbered"), SlashMenu.filter("numb").map { it.id })
        assertTrue(SlashMenu.filter("zzzz").isEmpty())
        assertTrue("attachments are slash entries that are not block types", SlashMenu.ITEMS.filter { it.type == null }.map { it.id }.containsAll(listOf("image", "file", "camera")))
        assertTrue(SlashMenu.ITEMS.filter { it.type == null }.all { it.enabled })
    }

    @Test fun insertLinesPutsAttachmentLinesAfterTheBlockOrInPlaceOfAnEmptyOne() {
        val h = "ab".repeat(32)
        val l1 = "![a](desklink-attachment:$h)"
        val l2 = "[b.pdf](desklink-attachment:${"cd".repeat(32)})"
        val s = st("")
        s.insertLines(s.key(0), listOf(l1, l2))
        assertEquals("$l1\n$l2\n", s.toBody())
        val t = st("hello")
        t.insertLines(t.key(0), listOf(l1))
        assertEquals("hello\n$l1\n", t.toBody())
        assertEquals(EditResult.NoOp, t.insertLines(t.key(0), emptyList()))
        assertEquals(BlockType.PARAGRAPH, t.types().last())
    }

    @Test fun applySlash() {
        val s = st("")
        s.update(s.key(0), v("ab /todo"))
        val q = s.slashQuery(s.key(0))!!
        assertEquals("not a block type: the controller opens a picker", EditResult.NoOp, s.applySlash(s.key(0), q, SlashMenu.ITEMS.first { it.id == "image" }))
        s.applySlash(s.key(0), q, SlashMenu.filter("todo").first())
        assertEquals("- [ ] ab ", s.toBody())
        val e = st(""); e.update(e.key(0), v("/")); val eq = e.slashQuery(e.key(0))!!
        e.applySlash(e.key(0), eq, SlashMenu.ITEMS.first { it.id == "divider" })
        assertEquals(listOf(BlockType.DIVIDER, BlockType.PARAGRAPH), e.types())
        val code = st("```\n/x\n```"); assertNull(code.slashQuery(code.key(0)))
    }

    @Test fun outlineCountsTags() {
        val s = st("# A\ntext #todo here\n## B\n```\n#no\n```\n### C #x\n- two words")
        assertEquals(listOf(1 to "A", 2 to "B", 3 to "C #x"), s.outline().map { it.level to it.title })
        assertEquals(listOf("todo", "x"), s.tags())
        assertEquals(s.blocks[0].key, s.outline()[0].key)
        val c = st("hello  big world\n---\n- a b\n\n日本語 é")
        assertEquals(7, c.wordCount)
        assertEquals("hello  big world".length + "a b".length + "日本語 é".length, c.charCount)
    }

    @Test fun undoRedoRestoresBody() {
        val s = st("a\nb")
        s.splitAt(s.key(0), 1)
        assertEquals("a\n\nb", s.toBody())
        assertTrue(s.undo() is EditResult.Focus); assertEquals("a\nb", s.toBody())
        assertTrue(s.redo() is EditResult.Focus); assertEquals("a\n\nb", s.toBody())
        assertEquals(EditResult.NoOp, s.redo())
    }

    @Test fun typingCoalescesIntoOneUndo() {
        var t = 0L
        val s = EditorState.fromBody("x", history = History({ t }))
        for (c in listOf("xa", "xab", "xabc")) { t += 100; s.update(s.key(0), v(c)) }
        s.undo(); assertEquals("x", s.toBody())
    }

    // ---- paste, gesture, history, sentinel ---------------------------------------------------------------------

    @Test fun aMultiLinePasteBecomesBlocksAndJoinsTheTextAroundIt() {
        val s = st("hello world")
        val r = s.paste(s.key(0), v("hello a\nb\n- cworld", 13)) as EditResult.Focus
        assertEquals(listOf("hello a", "b", "cworld"), s.texts())
        assertEquals(listOf(BlockType.PARAGRAPH, BlockType.PARAGRAPH, BlockType.BULLET), s.types())
        assertEquals("hello a\nb\n- cworld", s.toBody())
        assertEquals(s.key(2), r.key); assertEquals(TextRange(1), r.selection) // the caret is right after the pasted "c"
        assertEquals(TextRange(1), s.blocks[2].value.selection)
    }

    @Test fun aPasteIntoAnEmptyParagraphIsExactlyTheBlocks() {
        val s = st("")
        val r = s.paste(s.key(0), v("# T\n\n- a\n- b")) as EditResult.Focus
        assertEquals("# T\n\n- a\n- b", s.toBody())
        assertEquals(s.key(3), r.key); assertEquals(TextRange(1), r.selection)
    }

    @Test fun aPasteIsOneUndoStepAndIsRefusedPastTheGuard() {
        val s = st("x")
        s.paste(s.key(0), v("a\nb"))
        assertEquals("a\nb", s.toBody())
        s.undo()
        assertEquals("x", s.toBody())
        val g = st("abc") { it.length <= 4 }
        assertEquals(EditResult.TooLong, g.paste(g.key(0), v("abc\n- zzz")))
        assertEquals("abc", g.toBody())
    }

    @Test fun aWholeDragIsOneUndoStep() {
        val s = st("a\nb\nc")
        val k = s.key(0)
        s.moveTo(k, 1, record = false); s.moveTo(k, 2, record = false)
        s.endGesture(k)
        assertEquals("b\nc\na", s.toBody())
        s.undo()
        assertEquals("a\nb\nc", s.toBody())
        s.endGesture(s.key(0)) // nothing moved: not a step
        assertFalse(s.history.canUndo)
    }

    @Test fun aStateBuiltAgainFromEditedSourceKeepsTheHistory() {
        val s = st("a")
        s.update(s.key(0), v("ab"))
        val again = EditorState.fromBody("ab\nsource edit", { true }, s.history, keepHistory = true)
        assertEquals("ab\nsource edit", again.toBody())
        again.undo()
        assertEquals("ab", again.toBody())
        again.undo()
        assertEquals("a", again.toBody())
    }

    @Test fun theSentinelIsAddedAndStrippedWithOffsetsMapped() {
        val shown = Sentinel.show(TextFieldValue("ab", TextRange(1, 2), TextRange(0, 1)))
        assertEquals("\u200Bab", shown.text); assertEquals(TextRange(2, 3), shown.selection); assertEquals(TextRange(1, 2), shown.composition)
        val back = Sentinel.strip(shown)
        assertEquals("ab", back.text); assertEquals(TextRange(1, 2), back.selection); assertEquals(TextRange(0, 1), back.composition)
        // typed before the sentinel, and a caret in front of it
        val odd = Sentinel.strip(TextFieldValue("x\u200Bab", TextRange(1)))
        assertEquals("xab", odd.text); assertEquals(TextRange(1), odd.selection)
        assertEquals(TextRange(0), Sentinel.strip(TextFieldValue("\u200Bab", TextRange(0))).selection)
        assertEquals("ab", Sentinel.strip(androidx.compose.ui.text.AnnotatedString("\u200Bab")).text)
    }

    @Test fun enterInsideAMarkKeepsBothHalvesWhole() {
        assertEquals("**jhe**" to "**llo**", InlineMarks.splitAt("**jhello**", 5))
        // Outside the mark, or touching its edge: nothing is closed or opened.
        assertEquals("hi " to "**bold**", InlineMarks.splitAt("hi **bold**", 3))
        assertEquals("**bold**" to "", InlineMarks.splitAt("**bold**", 8))
        assertEquals("**bold**" to " after", InlineMarks.splitAt("**bold** after", 8))
        assertEquals("**bold**" to "", InlineMarks.splitAt("**bold**", 6))
        // Inside a marker itself: out of the mark, no stray stars.
        assertEquals("" to "**bold**", InlineMarks.splitAt("**bold**", 1))
        // Nested marks of different kinds: the inner closes first and opens last.
        assertEquals("**a~~b~~**" to "**~~c~~d**", InlineMarks.splitAt("**a~~bc~~d**", 6))
        // Plain text is cut as before.
        assertEquals("ab" to "cd", InlineMarks.splitAt("abcd", 2))
        val s = st("**jhello**"); s.splitAt(s.key(0), 5)
        assertEquals("**jhe**\n**llo**", s.toBody())
    }

    @Test fun backspaceNeverJoinsWordsOntoAnAttachment() {
        val line = org.desklink.mobile.plugins.notes.att.AttRef(true, "a.jpg", "ab".repeat(32)).line()
        val s = st("$line\nwords")
        assertEquals(EditResult.NoOp, s.mergeWithPrevious(s.key(1)))
        assertEquals("$line\nwords", s.toBody())
        val e = st("$line\n")
        e.mergeWithPrevious(e.key(1)); assertEquals("an empty line below still goes", line, e.toBody())
    }
}
