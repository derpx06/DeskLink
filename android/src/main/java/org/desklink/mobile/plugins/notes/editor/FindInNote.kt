package org.desklink.mobile.plugins.notes.editor

/** Find in note: every occurrence of a query in the blocks' text, in reading order. */
object FindInNote {
    /** A match in block [block] (an index into the editor's list), characters [start, end) of that block's text. */
    data class Match(val block: Int, val start: Int, val end: Int)

    /** The non-overlapping, case-insensitive hits of [query] in [text] (blank query: none). */
    fun inText(text: String, query: String): List<IntRange> {
        if (query.isEmpty() || query.isBlank()) return emptyList()
        val out = ArrayList<IntRange>()
        var i = 0
        while (i <= text.length - query.length) {
            if (text.regionMatches(i, query, 0, query.length, ignoreCase = true)) { out += i until i + query.length; i += query.length } else i++
        }
        return out
    }

    fun matches(texts: List<String>, query: String): List<Match> =
        texts.flatMapIndexed { b, t -> inText(t, query).map { Match(b, it.first, it.last + 1) } }

    /** The index after [from] one step in [dir] (+1 or -1), wrapping round the ends; 0 for no matches. */
    fun step(from: Int, count: Int, dir: Int): Int = if (count <= 0) 0 else ((from + dir) % count + count) % count
}
