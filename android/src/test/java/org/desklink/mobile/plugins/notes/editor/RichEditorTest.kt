package org.desklink.mobile.plugins.notes.editor

import androidx.compose.ui.text.TextRange
import androidx.compose.ui.text.input.TextFieldValue
import org.desklink.mobile.plugins.notes.editor.Block.*
import org.junit.Assert.*
import org.junit.Test

/** Notes 2K: the structure operations (slash actions, turn into, duplicate, tables, nesting) and the markdown each one leaves. */
class RichEditorTest {
    private fun st(body: String) = EditorState.fromBody(body)
    private fun EditorState.key(i: Int) = blocks[i].key
    private fun slash(text: String) = SlashQuery(0, text.length, text.drop(1))

    // ---- slash menu ----

    @Test fun theMenuIsGroupedAndKeepsEveryItemOnce() {
        val g = SlashMenu.grouped(SlashMenu.ITEMS)
        assertEquals(listOf("basic", "advanced", "media"), g.map { it.first })
        assertEquals(SlashMenu.ITEMS.size, g.sumOf { it.second.size })
        assertEquals(SlashMenu.ITEMS.map { it.id }.toSet().size, SlashMenu.ITEMS.size)
        assertTrue(g[0].second.map { it.id }.containsAll(listOf("heading1", "heading2", "heading3", "bullet", "numbered", "todo", "quote", "code", "divider")))
        assertTrue(g[1].second.map { it.id }.containsAll(listOf("callout", "toggle", "table", "linknote", "date", "datepick")))
    }

    @Test fun searchFindsCalloutTonesAndLinksByTheirWords() {
        assertEquals("callout_warning", SlashMenu.filter("caution").first().id)
        assertEquals("callout_danger", SlashMenu.filter("danger").first().id)
        assertEquals("linknote", SlashMenu.filter("wiki").first().id)
        assertTrue(SlashMenu.filter("today").any { it.id == "date" })
        assertEquals("tip", SlashMenu.calloutKind(SlashMenu.filter("hint").first { it.id == "callout_tip" }))
    }

    @Test fun aCalloutItemMakesItsToneAndKeepsTheTextBeforeTheSlash() {
        val s = st("note /tip")
        val item = SlashMenu.ITEMS.first { it.id == "callout_danger" }
        s.applySlash(s.key(0), SlashQuery(5, 9, "tip"), item)
        assertEquals(Callout("danger", "note "), s.blocks[0].current)
        assertEquals("> [!danger] note ", s.toBody())
    }

    @Test fun dateAndLinkActionsInsertPlainTextAtTheSlash() {
        val s = st("due /d")
        s.insertAtSlash(s.key(0), SlashQuery(4, 6, "d"), "2026-11-23")
        assertEquals("due 2026-11-23", s.toBody())
        s.insertAtSlash(s.key(0), SlashQuery(0, 0, ""), "[[Plan B]]")
        assertEquals("[[Plan B]]due 2026-11-23", s.toBody())
        assertEquals("[[Plan B]]due 2026-11-23".length - "due 2026-11-23".length, s.blocks[0].value.selection.start)
    }

    // ---- block operations ----

    @Test fun duplicateCopiesTheBlockRightAfterIt() {
        val s = st("# Head\n- a")
        val r = s.duplicateBlock(s.key(0)) as EditResult.Focus
        assertEquals("# Head\n# Head\n- a", s.toBody())
        assertEquals(s.key(1), r.key)
        assertNotEquals(s.key(0), s.key(1))
        s.undo()
        assertEquals("# Head\n- a", s.toBody())
    }

    @Test fun turnIntoKeepsTheTextAcrossTypesAndTones() {
        val s = st("- hello")
        s.turnInto(s.key(0), BlockType.QUOTE); assertEquals("> hello", s.toBody())
        s.turnInto(s.key(0), BlockType.CALLOUT, "tip"); assertEquals("> [!tip] hello", s.toBody())
        s.turnInto(s.key(0), BlockType.CALLOUT, "warning"); assertEquals("> [!warning] hello", s.toBody())
        assertEquals(EditResult.NoOp, s.turnInto(s.key(0), BlockType.CALLOUT, "warning"))
        s.turnInto(s.key(0), BlockType.TODO); assertEquals("- [ ] hello", s.toBody())
        s.turnInto(s.key(0), BlockType.H2); assertEquals("## hello", s.toBody())
        s.turnInto(s.key(0), BlockType.PARAGRAPH); assertEquals("hello", s.toBody())
    }

    @Test fun calloutKindAndCodeLanguageChangeInPlace() {
        val s = st("> [!note] x\n```\ncode\n```")
        s.setCalloutKind(s.key(0), "danger"); assertEquals("> [!danger] x\n```\ncode\n```", s.toBody())
        assertEquals(EditResult.NoOp, s.setCalloutKind(s.key(0), "nonsense"))
        s.setCodeLanguage(s.key(1), " kotlin "); assertEquals("> [!danger] x\n```kotlin\ncode\n```", s.toBody())
        s.setCodeLanguage(s.key(1), "a b`c"); assertEquals("```abc", s.toBody().lines()[1])
        s.setCodeLanguage(s.key(1), ""); assertEquals("```", s.toBody().lines()[1])
    }

    @Test fun nestingStopsAtFourLevelsAndOutdentUndoesIt() {
        val s = st("- a\n- b\n- c\n- d\n- e\n- f")
        for (i in 1..5) { for (n in 1..5) s.indent(s.key(i)) }
        // each item can sit one level under the one above: a, then 1, 2, 3, 3 (the cap), 3
        assertEquals(listOf(0, 1, 2, 3, 3, 3), s.blocks.map { it.current.listLevel })
        assertEquals(EditResult.NoOp, s.indent(s.key(4)))
        s.outdent(s.key(5)); assertEquals(2, s.blocks[5].current.listLevel)
        assertEquals(EditResult.NoOp, s.outdent(s.key(0)))
    }

    @Test fun tabOnAFirstItemOrAParagraphChangesNothing() {
        val s = st("- a\ntext")
        assertEquals(EditResult.NoOp, s.indent(s.key(0)))
        assertEquals(EditResult.NoOp, s.indent(s.key(1)))
    }

    // ---- tables ----

    private val table = "| A | B |\n| --- | --- |\n| 1 | 2 |"

    @Test fun cellAtReadsTheCaretIntoRowAndColumn() {
        assertEquals(TableGrid.Cell(0, 0), TableGrid.cellAt(table, 3))
        assertEquals(TableGrid.Cell(0, 1), TableGrid.cellAt(table, 7))
        assertEquals(TableGrid.Cell(2, 1), TableGrid.cellAt(table, table.length - 2))
        assertEquals(TableGrid.Cell(0, 0), TableGrid.cellAt("", 5))
    }

    @Test fun tableRowsAndColumnsAddAndRemove() {
        val s = st(table)
        s.tableOp(s.key(0), TableOp.ADD_ROW, 0)
        assertEquals("| A | B |\n| --- | --- |\n|  |  |\n| 1 | 2 |", s.toBody())
        s.tableOp(s.key(0), TableOp.ADD_COLUMN, 3)
        assertEquals("| A |  | B |\n| --- | --- | --- |\n|  |  |  |\n| 1 |  | 2 |", s.toBody())
        s.tableOp(s.key(0), TableOp.REMOVE_COLUMN, 6)
        s.tableOp(s.key(0), TableOp.REMOVE_ROW, s.toBody().length - 1)
        assertEquals("| A | B |\n| --- | --- |\n|  |  |", s.toBody())
        assertEquals("a table that is only a header keeps its one data row", EditResult.NoOp, s.tableOp(s.key(0), TableOp.REMOVE_ROW, 0))
        assertEquals(1, s.blocks.size); assertTrue(s.blocks[0].current is Table)
        repeat(4) { s.undo() }
        assertEquals(table, s.toBody())
    }

    @Test fun aSingleColumnTableCannotLoseItsLastColumn() {
        val s = st("| A |\n| --- |\n| 1 |")
        assertEquals(EditResult.NoOp, s.tableOp(s.key(0), TableOp.REMOVE_COLUMN, 2))
    }

    @Test fun everyTableOperationLeavesATableThatParsesBack() {
        for (op in TableOp.entries) for (off in listOf(0, 5, 12, 30)) {
            val s = st(table)
            s.tableOp(s.key(0), op, off)
            val body = s.toBody()
            assertEquals("$op@$off", body, BlockParser.serialise(BlockParser.parse(body)))
            assertTrue("$op@$off", BlockParser.parse(body).single() is Table)
        }
    }

    // ---- markdown round trip of the new constructs ----

    private val newCorpus = listOf(
        "> [!danger] careful", "> [!danger]", "> [!tip] t\n> [!warning] w", "```kotlin\nval x = 1\n```", "```c++\nint x;\n```",
        "| A | B |\n| --- | --- |\n|  |  |", "<details>\n<summary>S</summary>\n\n- a\n  - b\n</details>",
        "[[Plan B]] on 2026-11-23", "- a\n  - b\n    - c\n      - d", "1. a\n   1. b\n      1. c",
        "<u>u</u> ==h== <span data-c=\"red\">r</span> [t](https://a.io) ~~s~~ `c`", "<span data-c=\"blue\">**<u>x</u>**</span>",
        "<unknown-tag>x</unknown-tag>", "<details>\nnot a toggle", "<div>raw</div>", ":::note\nfence\n:::", "<span data-c=\"teal\">odd</span> kept",
    )

    @Test fun everyNewConstructRoundTripsExactly() {
        for (x in newCorpus) assertEquals(x, BlockParser.serialise(BlockParser.parse(x)))
    }

    @Test fun unknownConstructsStayAsTextOrRawNeverLost() {
        for (x in listOf("<unknown-tag>x</unknown-tag>", ":::note\nfence\n:::", "<details>\nnot a toggle")) {
            val s = st(x)
            assertEquals(x, s.toBody())
            assertTrue(s.blocks.all { it.current is Paragraph || it.current is Raw })
        }
    }

    @Test fun anEditedNoteStillSerialisesLikeTheOriginalWhenNothingChanged() {
        val body = "# T\n\n> [!danger] hot\n\n| A |\n| --- |\n| x |\n\n<details>\n<summary>S</summary>\nz\n</details>\n\n- a\n  - b"
        val s = st(body)
        s.duplicateBlock(s.key(0)); s.undo()
        assertEquals(body, s.toBody())
    }

    @Test fun softKeyboardCompositionNeverConvertsAShortcut() {
        val s = st("")
        s.update(s.key(0), TextFieldValue("#", TextRange(1), composition = TextRange(0, 1)))
        s.update(s.key(0), TextFieldValue("# ", TextRange(2), composition = TextRange(0, 2)))
        assertTrue(s.blocks[0].current is Paragraph)
    }

    @Test fun aColumnIsAddedToATableWithAShortRow() {
        val rows = listOf(listOf("a", "b"), listOf("---", "---"), listOf("x"))
        assertEquals(
            listOf(listOf("a", "b", ""), listOf("---", "---", "---"), listOf("x", "", "")),
            TableGrid.apply(rows, TableOp.ADD_COLUMN, TableGrid.Cell(0, 1)),
        )
    }
}
