package org.desklink.mobile.plugins.notes.editor

import java.util.concurrent.atomic.AtomicLong

/**
 * The editor's view-model of a note body. The body itself stays plain markdown: [BlockParser.parse] and
 * [BlockParser.serialise] are lossless for EVERY input (after CRLF -> LF), so `serialise(parse(x)) == x`.
 *
 * One block per source line, except the multi-line kinds ([Code], [Table], [Toggle], [Raw]). Anything the parser does
 * not recognise strictly stays text (a [Paragraph] line) or a [Raw] block holding the original lines.
 * [key] is a process-wide counter, deliberately outside equals/hashCode so structure tests compare by content.
 */
sealed class Block {
    val key: Long = nextKey()

    /** The editable text of this block (for the multi-line kinds the markdown lines, joined with `\n`). */
    abstract val text: String
    abstract val type: BlockType

    /** The exact source lines of this block. */
    abstract fun lines(): List<String>

    /** This block with [t] as its text; the multi-line kinds re-detect their kind from [t]. */
    abstract fun withText(t: String): Block

    data class Heading(val level: Int, override val text: String) : Block() {
        override val type get() = when (level) { 1 -> BlockType.H1; 2 -> BlockType.H2; else -> BlockType.H3 }
        override fun lines() = listOf("#".repeat(level) + " " + text)
        override fun withText(t: String) = copy(text = t)
    }

    data class Paragraph(override val text: String) : Block() {
        override val type get() = BlockType.PARAGRAPH
        override fun lines() = text.split("\n")
        override fun withText(t: String) = copy(text = t)
    }

    /** [marker] is `-` or `*`, kept so a desktop note is never rewritten. [level] is 2 spaces of indent each. */
    data class Bullet(val level: Int, override val text: String, val marker: Char = '-') : Block() {
        override val type get() = BlockType.BULLET
        override fun lines() = listOf("  ".repeat(level) + marker + " " + text)
        override fun withText(t: String) = copy(text = t)
    }

    /** [number] is as parsed; [EditorState.toBody] renumbers runs. [level] is 3 spaces of indent each. */
    data class Numbered(val level: Int, val number: Int, override val text: String) : Block() {
        override val type get() = BlockType.NUMBERED
        override fun lines() = listOf("   ".repeat(level) + number + ". " + text)
        override fun withText(t: String) = copy(text = t)
    }

    data class Todo(val checked: Boolean, val level: Int, override val text: String) : Block() {
        override val type get() = BlockType.TODO
        override fun lines() = listOf("  ".repeat(level) + (if (checked) "- [x] " else "- [ ] ") + text)
        override fun withText(t: String) = copy(text = t)
    }

    /** One `> ` line (consecutive lines are consecutive blocks). */
    data class Quote(override val text: String) : Block() {
        override val type get() = BlockType.QUOTE
        override fun lines() = listOf("> $text")
        override fun withText(t: String) = copy(text = t)
    }

    /** [language] is the raw text after the opening fence; [closed] false for a fence the file ends inside. */
    data class Code(val language: String, val body: List<String>, val closed: Boolean = true) : Block() {
        override val text get() = body.joinToString("\n")
        override val type get() = BlockType.CODE
        override fun lines() = listOf("```$language") + body + (if (closed) listOf("```") else emptyList())
        override fun withText(t: String) = copy(body = if (t.isEmpty() && body.isEmpty()) body else t.split("\n"))
    }

    /** [raw] is the exact line: `---`, `***` or `___`. */
    data class Divider(val raw: String = "---") : Block() {
        override val text get() = ""
        override val type get() = BlockType.DIVIDER
        override fun lines() = listOf(raw)
        override fun withText(t: String) = this
    }

    /** `> [!kind] text`, kind one of [CALLOUT_KINDS]. */
    data class Callout(val kind: String, override val text: String) : Block() {
        override val type get() = BlockType.CALLOUT
        override fun lines() = listOf(if (text.isEmpty()) "> [!$kind]" else "> [!$kind] $text")
        override fun withText(t: String) = copy(text = t)
    }

    /** [rows] are the cells (row 1 is the separator); [source] the exact lines, used while they still describe [rows]. */
    data class Table(val rows: List<List<String>>, val source: List<String>? = null) : Block() {
        override val text get() = lines().joinToString("\n")
        override val type get() = BlockType.TABLE
        override fun lines(): List<String> {
            if (source != null && source.size == rows.size && source.indices.all { BlockParser.parseRow(source[it]) == rows[it] }) return source
            return rows.map { r -> "| " + r.joinToString(" | ") { it.replace("|", "\\|") } + " |" }
        }
        override fun withText(t: String) = BlockParser.reparse(t, this)
    }

    /** `<details><summary>`; [children] parsed recursively. Empty [children] means no lines at all. */
    data class Toggle(val summary: String, val children: List<Block>) : Block() {
        override val text get() = lines().joinToString("\n")
        override val type get() = BlockType.TOGGLE
        override fun lines(): List<String> =
            listOf("<details>", "<summary>$summary</summary>") + children.flatMap { it.lines() } + "</details>"
        override fun withText(t: String) = BlockParser.reparse(t, this)

        companion object {
            /** Where the summary text starts in [text]: just behind `<details>` and `<summary>`. */
            const val SUMMARY_AT = "<details>\n<summary>".length
        }
    }

    /** Anything unrecognised (HTML, footnotes, nested quotes, ...): the original lines, never rewritten. */
    data class Raw(val raw: List<String>) : Block() {
        override val text get() = raw.joinToString("\n")
        override val type get() = BlockType.RAW
        override fun lines() = raw
        override fun withText(t: String) = BlockParser.reparse(t, this)
    }

    /** Plain-text kinds a person types into (the others are edited as raw lines or have no text). */
    val isMultiLine get() = this is Code || this is Table || this is Toggle || this is Raw
    val isListItem get() = this is Bullet || this is Numbered || this is Todo
    val listLevel: Int get() = when (this) { is Bullet -> level; is Numbered -> level; is Todo -> level; else -> 0 }

    companion object {
        private val counter = AtomicLong()
        fun nextKey() = counter.incrementAndGet()
        val CALLOUT_KINDS = listOf("note", "tip", "warning", "important", "danger")
        const val MAX_LEVEL = 8

        /** The deepest level the editor nests a list to (4 levels: 0..3); a desktop note may already go deeper and is kept. */
        const val NEST_MAX = 3
    }
}

/** What a block is, for `setType` and the slash menu. */
enum class BlockType { H1, H2, H3, PARAGRAPH, BULLET, NUMBERED, TODO, QUOTE, CODE, DIVIDER, CALLOUT, TABLE, TOGGLE, RAW }
