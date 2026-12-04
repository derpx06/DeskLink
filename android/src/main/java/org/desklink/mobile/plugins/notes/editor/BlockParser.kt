package org.desklink.mobile.plugins.notes.editor

import org.desklink.mobile.plugins.notes.editor.Block.*

/**
 * Lossless markdown <-> [Block] list. The one invariant (tested over a corpus and random strings):
 * `serialise(parse(x)) == x.replace("\r\n", "\n")` for every x, so `parse(serialise(parse(x))) == parse(x)`.
 * Every recognised construct is strict (exactly the form that re-serialises byte for byte); a near miss stays a
 * [Paragraph] line, and blocks the editor must not touch are [Raw].
 */
object BlockParser {
    fun serialise(blocks: List<Block>): String = blocks.flatMap { it.lines() }.joinToString("\n")

    fun parse(body: String): List<Block> = parseLines(body.replace("\r\n", "\n").split("\n"))

    private val SUMMARY = Regex("^<summary>(.*)</summary>$")
    private val HTML_BLOCK = Regex("^\\s{0,3}</?(div|p|table|thead|tbody|tr|td|th|img|br|hr|pre|iframe|script|style|center|section|article|figure|video|audio|ul|ol|li|h[1-6]|summary|details|!--)[\\s>/-]|^\\s{0,3}<!--", RegexOption.IGNORE_CASE)
    private val FOOTNOTE = Regex("^\\[\\^[^\\]]+]:")
    private val SEP_CELL = Regex("^:?-+:?$")

    private fun parseLines(lines: List<String>): List<Block> {
        val out = mutableListOf<Block>()
        var i = 0
        while (i < lines.size) {
            val line = lines[i]
            // fenced code
            if (line.startsWith("```") && !line.substring(3).contains('`')) {
                var j = i + 1
                while (j < lines.size && lines[j] != "```") j++
                val closed = j < lines.size
                out += Code(line.substring(3), lines.subList(i + 1, j).toList(), closed)
                i = if (closed) j + 1 else j
                continue
            }
            if (line == "<details>") {
                val end = matchingClose(lines, i)
                if (end > 0) {
                    val m = if (i + 1 < end) SUMMARY.matchEntire(lines[i + 1]) else null
                    out += if (m != null) {
                        val kids = lines.subList(i + 2, end)
                        Toggle(m.groupValues[1], if (kids.isEmpty()) emptyList() else parseLines(kids.toList()))
                    } else Raw(lines.subList(i, end + 1).toList())
                    i = end + 1
                    continue
                }
            }
            if (HTML_BLOCK.containsMatchIn(line)) {
                var j = i + 1
                while (j < lines.size && lines[j].isNotEmpty()) j++
                out += Raw(lines.subList(i, j).toList())
                i = j
                continue
            }
            if (line.startsWith("|") && i + 1 < lines.size) {
                val head = parseRow(line)
                val sep = if (lines[i + 1].startsWith("|")) parseRow(lines[i + 1]) else null
                if (sep != null && sep.size == head.size && sep.all { SEP_CELL.matches(it) }) {
                    var j = i + 2
                    while (j < lines.size && lines[j].startsWith("|")) j++
                    val src = lines.subList(i, j).toList()
                    out += Table(src.map { parseRow(it) }, src)
                    i = j
                    continue
                }
            }
            out += single(line)
            i++
        }
        return out
    }

    /** Index of the `</details>` closing the one at [open] (nesting counted on exact lines), or -1. */
    private fun matchingClose(lines: List<String>, open: Int): Int {
        var depth = 0
        for (j in open until lines.size) {
            if (lines[j] == "<details>") depth++
            else if (lines[j] == "</details>" && --depth == 0) return j
        }
        return -1
    }

    private fun single(line: String): Block {
        if (line == "---" || line == "***" || line == "___") return Divider(line)
        for (n in 3 downTo 1) if (line.startsWith("#".repeat(n) + " ")) return Heading(n, line.substring(n + 1))
        if (line.startsWith("> ")) {
            val rest = line.substring(2)
            if (rest.startsWith("> ") || rest == ">") return Raw(listOf(line))
            return callout(line) ?: Quote(rest)
        }
        if (FOOTNOTE.containsMatchIn(line)) return Raw(listOf(line))
        val sp = line.takeWhile { it == ' ' }.length
        val body = line.substring(sp)
        if (sp % 2 == 0 && sp / 2 <= Block.MAX_LEVEL) {
            val lv = sp / 2
            if (body.startsWith("- [ ] ")) return Todo(false, lv, body.substring(6))
            if (body.startsWith("- [x] ")) return Todo(true, lv, body.substring(6))
            if (body.startsWith("- ") || body.startsWith("* ")) return Bullet(lv, body.substring(2), body[0])
        }
        if (sp % 3 == 0 && sp / 3 <= Block.MAX_LEVEL) {
            val digits = body.takeWhile { it in '0'..'9' }
            if (digits.length in 1..9 && body.startsWith(". ", digits.length) && (digits == "0" || digits[0] != '0'))
                return Numbered(sp / 3, digits.toInt(), body.substring(digits.length + 2))
        }
        return Paragraph(line)
    }

    private fun callout(line: String): Block? {
        for (k in Block.CALLOUT_KINDS) {
            val tag = "> [!$k]"
            if (line == tag) return Callout(k, "")
            if (line.startsWith("$tag ") && line.length > tag.length + 1) return Callout(k, line.substring(tag.length + 1))
        }
        return null
    }

    /** Cells of one table row: edge pipes dropped, `\|` kept as a literal pipe, cells trimmed. */
    fun parseRow(line: String): List<String> {
        var s = line.trim()
        if (s.startsWith("|")) s = s.substring(1)
        if (s.endsWith("|") && !s.endsWith("\\|")) s = s.dropLast(1)
        val cells = mutableListOf<String>()
        val cur = StringBuilder()
        var i = 0
        while (i < s.length) {
            if (s[i] == '\\' && i + 1 < s.length && s[i + 1] == '|') { cur.append('|'); i += 2; continue }
            if (s[i] == '|') { cells += cur.toString().trim(); cur.clear() } else cur.append(s[i])
            i++
        }
        cells += cur.toString().trim()
        return cells
    }

    /** [t] as the same multi-line kind as [like] when it still parses as exactly that, else [Raw]. */
    internal fun reparse(t: String, like: Block): Block {
        val one = parse(t).singleOrNull()
        return if (one != null && one::class == like::class) one else Raw(t.split("\n"))
    }

    /** [blocks] with every numbered run renumbered 1, 2, 3 (every run restarts at 1, so moving the first item never leaves a list starting at 3). */
    fun renumbered(blocks: List<Block>): List<Block> {
        val next = HashMap<Int, Int>()
        return blocks.map { b ->
            when {
                b is Numbered -> {
                    next.keys.removeAll { it > b.level }
                    val n = next[b.level] ?: 1
                    next[b.level] = n + 1
                    if (n == b.number) b else b.copy(number = n)
                }
                b.isListItem -> { next.keys.removeAll { it > b.listLevel }; b }
                else -> { next.clear(); b }
            }
        }
    }
}
