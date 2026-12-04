/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.plugins.notes

import org.desklink.mobile.plugins.notes.att.AttRef

/** One `- [ ]` / `- [x]` line of a note: where it is (line index of the body), what it says, whether it is ticked. */
data class CheckLine(val line: Int, val label: String, val done: Boolean)

/** Pure helpers behind the Notes tab: checklists, search and the card layout. */
object NotesModel {
    private val CHECK = Regex("""^\s*[-*] \[([ xX])] ?(.*)$""")

    /** The ticked and unticked boxes with something written after them (an empty box has no words for TalkBack, so it is not listed). */
    fun checklist(body: String): List<CheckLine> =
        body.split('\n').mapIndexedNotNull { i, raw ->
            CHECK.matchEntire(raw.removeSuffix("\r"))?.let { CheckLine(i, it.groupValues[2].trim(), it.groupValues[1] != " ") }?.takeIf { it.label.isNotEmpty() }
        }

    /** [body] with the checkbox on [line] set to [done]; unchanged when that line is not a checkbox. */
    fun setChecked(body: String, line: Int, done: Boolean): String {
        val lines = body.split('\n').toMutableList()
        val raw = lines.getOrNull(line) ?: return body
        val m = Regex("""^(\s*[-*] \[)([ xX])(].*)$""", RegexOption.DOT_MATCHES_ALL).matchEntire(raw) ?: return body
        lines[line] = m.groupValues[1] + (if (done) "x" else " ") + m.groupValues[3]
        return lines.joinToString("\n")
    }

    /**
     * [item] ticked or unticked in [body], the newest version of the note: only when the box is still on that line with the same words.
     * The card was drawn from an older version; a line inserted above it since would otherwise tick another item.
     */
    fun tick(body: String, item: CheckLine, done: Boolean): String =
        if (checklist(body).any { it.line == item.line && it.label == item.label }) setChecked(body, item.line, done) else body

    /** A note with checkboxes reads as a checklist card; a lone `- [ ]` among prose does not. */
    fun isChecklist(note: Note) = checklist(note.body).size >= 2

    fun matches(note: Note, query: String) = query.isBlank() || note.title.contains(query, true) || note.body.contains(query, true)

    fun matches(snippet: Snippet, query: String) = query.isBlank() || snippet.title.contains(query, true) || snippet.text.contains(query, true)

    /** The list's layout: a checklist is a block of its own (tickable lines), other notes sit [columns] to a row (the flat list uses one). */
    sealed interface Block {
        data class Checklist(val note: Note) : Block
        data class Row(val notes: List<Note>) : Block
    }

    fun blocks(notes: List<Note>, columns: Int): List<Block> {
        val out = mutableListOf<Block>()
        val run = mutableListOf<Note>()
        fun flush() { run.chunked(columns.coerceAtLeast(1)).forEach { out += Block.Row(it) }; run.clear() }
        notes.forEach { n -> if (isChecklist(n)) { flush(); out += Block.Checklist(n) } else run += n }
        flush()
        return out
    }

    /** How long ago a note changed, as the list words it: a clock time today, then "Yesterday", a weekday for the week, a date. */
    enum class Day { TODAY, YESTERDAY, THIS_WEEK, OLDER }

    /** Calendar days (in [zone]) between [modified] and [now]: 0 today, 1 yesterday, up to 6 the weekday, else a date. */
    fun day(modified: Long, now: Long, zone: java.time.ZoneId = java.time.ZoneId.systemDefault()): Day {
        val ago = java.time.temporal.ChronoUnit.DAYS.between(
            java.time.Instant.ofEpochMilli(modified).atZone(zone).toLocalDate(), java.time.Instant.ofEpochMilli(now).atZone(zone).toLocalDate(),
        )
        return when {
            ago <= 0 -> Day.TODAY
            ago == 1L -> Day.YESTERDAY
            ago < 7 -> Day.THIS_WEEK
            else -> Day.OLDER
        }
    }

    /**
     * The one preview line of a note, as plain words: its first line with words (an attachment's line is no words), past the
     * title line when the title is the body's first line, without the block marker (`#`, `-`, `- [ ]`, `1.`, `>`) or the
     * inline marks (`**`, `~~`, ...) that the editor would hide.
     */
    fun preview(note: Note): String =
        note.body.lineSequence().map(String::trim).filter(String::isNotEmpty).filterNot { AttRef.parse(it) != null }
            .drop(if (note.title.isBlank()) 1 else 0).firstOrNull()?.let(::plain).orEmpty()

    private val BLOCK_MARKER = Regex("^(?:#{1,6}\\s+|>\\s?|[-*+]\\s+(?:\\[[ xX]]\\s+)?|\\d+[.)]\\s+)")

    /** [line] as the words a person reads: no block marker and no inline mark delimiters. */
    fun plain(line: String): String =
        org.desklink.mobile.plugins.notes.editor.InlineMarks
            .clearFormatting(line.replaceFirst(BLOCK_MARKER, ""), androidx.compose.ui.text.TextRange(0)).text.trim()

    /** What an Undo message calls the item: its title, else its first line, cut to a short whole phrase. */
    fun undoName(title: String, body: String, max: Int = 28): String {
        val text = title.trim().ifEmpty { body.lineSequence().map(String::trim).firstOrNull(String::isNotEmpty).orEmpty() }
        return if (text.length <= max) text else text.take(max - 1).trimEnd() + "…"
    }
}
