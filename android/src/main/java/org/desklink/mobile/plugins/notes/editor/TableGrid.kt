package org.desklink.mobile.plugins.notes.editor

/** What the table menu can do; each acts on the cell the caret is in. */
enum class TableOp { ADD_ROW, REMOVE_ROW, ADD_COLUMN, REMOVE_COLUMN }

/**
 * GFM table editing on the cell grid ([Block.Table.rows]: row 0 is the header, row 1 the `---` separator, the rest data).
 * The header and separator are never removed, so the result is always a table that parses back as one.
 */
object TableGrid {
    data class Cell(val row: Int, val col: Int)

    /** The cell the caret [offset] of the table's markdown [text] is in (a pipe escaped as `\|` is not a cell edge). */
    fun cellAt(text: String, offset: Int): Cell {
        val at = offset.coerceIn(0, text.length)
        val row = text.substring(0, at).count { it == '\n' }
        val lineStart = text.lastIndexOf('\n', at - 1) + 1
        val before = text.substring(lineStart, at)
        var pipes = 0
        for ((i, ch) in before.withIndex()) if (ch == '|' && (i == 0 || before[i - 1] != '\\')) pipes++
        return Cell(row, (pipes - 1).coerceAtLeast(0))
    }

    /** [rows] after [op] at [at], or null when it cannot apply (the header and separator stay, a table keeps a column and a data row). */
    fun apply(rows: List<List<String>>, op: TableOp, at: Cell): List<List<String>>? {
        val cols = rows.firstOrNull()?.size ?: return null
        val col = at.col.coerceIn(0, cols - 1)
        return when (op) {
            TableOp.ADD_ROW -> rows.toMutableList().also { it.add(maxOf(at.row + 1, 2).coerceAtMost(rows.size), List(cols) { "" }) }
            TableOp.REMOVE_ROW -> {
                val r = if (at.row < 2) rows.lastIndex else at.row.coerceAtMost(rows.lastIndex)
                if (rows.size <= 3 || r < 2) null else rows.filterIndexed { i, _ -> i != r }
            }
            TableOp.ADD_COLUMN -> rows.mapIndexed { i, r ->
                val blank = if (i == 1) "---" else ""
                // A row may be shorter than the header: filled up to the new column first.
                r.toMutableList().also { while (it.size <= col) it.add(blank); it.add(col + 1, blank) }
            }
            TableOp.REMOVE_COLUMN -> if (cols <= 1) null else rows.map { r -> r.filterIndexed { i, _ -> i != col } }
        }
    }
}
