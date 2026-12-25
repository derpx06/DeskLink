package org.desklink.mobile.plugins.notes.editor

import androidx.compose.ui.text.TextRange

/** Inline marks, kept in the text as markdown/HTML so the body stays plain markdown. */
sealed interface Mark {
    data object Bold : Mark
    data object Italic : Mark
    data object Strike : Mark
    data object Highlight : Mark
    data object Code : Mark
    data object Underline : Mark
    data class Colour(val name: String) : Mark
}

/**
 * v1 rules: marks of DIFFERENT kinds nest only when one lies wholly inside the other; a selection that cuts through
 * another mark's delimiters is a no-op (the text comes back unchanged). Wrapping over a same-kind mark merges them.
 * Selection edges are moved in past whitespace so the markers hug the words (`**a**`, never `** a**`).
 */
object InlineMarks {
    val COLOURS = listOf("red", "orange", "yellow", "green", "blue", "purple")

    data class Result(val text: String, val selection: TextRange)

    class Span(val mark: Mark, val open: Int, val contentStart: Int, val contentEnd: Int, val end: Int)

    private fun openOf(m: Mark) = when (m) {
        Mark.Bold -> "**"; Mark.Italic -> "*"; Mark.Strike -> "~~"; Mark.Highlight -> "=="; Mark.Code -> "`"
        Mark.Underline -> "<u>"; is Mark.Colour -> "<span data-c=\"${m.name}\">"
    }
    private fun closeOf(m: Mark) = when (m) {
        Mark.Underline -> "</u>"; is Mark.Colour -> "</span>"; else -> openOf(m)
    }

    private val COLOUR_TAG = Regex("<span data-c=\"([a-z]+)\">")

    /** Every well-formed mark span in [t]. */
    fun spans(t: String): List<Span> {
        val out = mutableListOf<Span>()
        val stack = ArrayList<Pair<Mark, Int>>()   // symmetric marks: mark and index of the opening token
        val html = ArrayList<Pair<Mark, Int>>()    // <u> and <span>
        fun ws(i: Int) = i < 0 || i >= t.length || t[i].isWhitespace()
        var i = 0
        while (i < t.length) {
            val c = t[i]
            if (c == '`') {
                val e = t.indexOf('`', i + 1)
                if (e > i + 1) { out += Span(Mark.Code, i, i + 1, e, e + 1); i = e + 1; continue }
                i++; continue
            }
            if (c == '<') {
                if (t.startsWith("<u>", i)) { html += Mark.Underline to i; i += 3; continue }
                if (t.startsWith("</u>", i)) {
                    val k = html.indexOfLast { it.first == Mark.Underline }
                    if (k >= 0) { val o = html.removeAt(k).second; out += Span(Mark.Underline, o, o + 3, i, i + 4) }
                    i += 4; continue
                }
                val m = COLOUR_TAG.matchAt(t, i)
                if (m != null) { html += Mark.Colour(m.groupValues[1]) to i; i += m.value.length; continue }
                if (t.startsWith("</span>", i)) {
                    val k = html.indexOfLast { it.first is Mark.Colour }
                    if (k >= 0) {
                        val (mk, o) = html.removeAt(k)
                        out += Span(mk, o, o + openOf(mk).length, i, i + 7)
                    }
                    i += 7; continue
                }
            }
            if (c == '*') {
                var n = 0
                while (i + n < t.length && t[i + n] == '*') n++
                var pos = i
                var left = n
                while (left > 0) {
                    val top = stack.lastOrNull()
                    val closer = !ws(pos - 1)
                    if (top?.first == Mark.Italic && closer) {
                        val o = stack.removeAt(stack.lastIndex).second; out += Span(Mark.Italic, o, o + 1, pos, pos + 1); pos++; left--
                    } else if (top?.first == Mark.Bold && left >= 2 && closer) {
                        val o = stack.removeAt(stack.lastIndex).second; out += Span(Mark.Bold, o, o + 2, pos, pos + 2); pos += 2; left -= 2
                    } else if (left >= 2 && !ws(pos + 2)) { stack += Mark.Bold to pos; pos += 2; left -= 2 }
                    else if (!ws(pos + 1)) { stack += Mark.Italic to pos; pos++; left-- }
                    else break
                }
                i += n; continue
            }
            if ((c == '~' || c == '=') && i + 1 < t.length && t[i + 1] == c) {
                val mk = if (c == '~') Mark.Strike else Mark.Highlight
                val top = stack.lastOrNull()
                if (top?.first == mk && !ws(i - 1)) { val o = stack.removeAt(stack.lastIndex).second; out += Span(mk, o, o + 2, i, i + 2) }
                else if (stack.none { it.first == mk } && !ws(i + 2)) stack += mk to i
                i += 2; continue
            }
            i++
        }
        return out
    }

    /**
     * [text] cut at [offset] for Enter: a mark open at the caret is closed at the end of the first half and opened again at the
     * start of the second, so neither half is left with a stray `**` (the phone hides the markers; the desktop shows them).
     * A caret inside a marker, or touching the content's edge, moves out of the mark: no empty pair is made.
     */
    fun splitAt(text: String, offset: Int): Pair<String, String> {
        var off = offset.coerceIn(0, text.length)
        val all = spans(text)
        // Out of a marker, and off the edge of the content, so the cut is whole on both sides.
        for (sp in all) {
            if (off > sp.open && off <= sp.contentStart) off = sp.open
            else if (off >= sp.contentEnd && off < sp.end) off = sp.end
        }
        val around = all.filter { it.open < off && off < it.end }.sortedBy { it.open }
        val head = text.substring(0, off) + around.reversed().joinToString("") { text.substring(it.contentEnd, it.end) }
        val tail = around.joinToString("") { text.substring(it.open, it.contentStart) } + text.substring(off)
        return head to tail
    }

    /** Marks that enclose the whole [sel] (a caret on an edge counts as inside). */
    fun activeMarks(text: String, sel: TextRange): Set<Mark> =
        spans(text).filter { sel.min >= it.contentStart && sel.max <= it.contentEnd }.map { it.mark }.toSet()

    fun toggleMark(text: String, selection: TextRange, mark: Mark): Result {
        val sel = TextRange(selection.min.coerceIn(0, text.length), selection.max.coerceIn(0, text.length))
        val all = spans(text)
        val same = { sp: Span -> sp.mark == mark || (mark is Mark.Colour && sp.mark is Mark.Colour) }
        // 1. already marked: unwrap (or recolour), innermost span first; or the selection IS a whole span
        val covering = all.filter { same(it) && sel.min >= it.contentStart && sel.max <= it.contentEnd }
            .maxByOrNull { it.contentStart }
            ?: all.firstOrNull { same(it) && sel.min == it.open && sel.max == it.end && !sel.collapsed }
        if (covering != null) {
            if (mark is Mark.Colour && covering.mark != mark) {
                val tag = openOf(mark)
                val oldLen = covering.contentStart - covering.open
                val nt = text.substring(0, covering.open) + tag + text.substring(covering.contentStart)
                val d = tag.length - oldLen
                return Result(nt, TextRange(sel.min + d, sel.max + d))
            }
            // Pressed again at the end of what was just typed: what comes next is outside it, the words keep their mark.
            if (sel.collapsed && sel.min == covering.contentEnd && sel.min > covering.contentStart) return Result(text, TextRange(covering.end))
            val sb = StringBuilder(text)
            sb.delete(covering.contentEnd, covering.end)
            sb.delete(covering.open, covering.contentStart)
            val ol = covering.contentStart - covering.open
            val cl = covering.end - covering.contentEnd
            fun adj(p: Int) = when {
                p <= covering.open -> p
                p < covering.contentStart -> covering.open
                p <= covering.contentEnd -> p - ol
                p < covering.end -> covering.contentEnd - ol
                else -> p - ol - cl
            }
            return Result(sb.toString(), TextRange(adj(sel.min), adj(sel.max)))
        }
        // 2. wrap
        val open = openOf(mark)
        val close = closeOf(mark)
        if (sel.collapsed) {
            val p = sel.min
            // Nothing was typed in the pair: it goes. "**|**" is not an empty italic pair.
            val star = mark == Mark.Italic && (text.startsWith("**", p) || text.startsWith("**", p - 2))
            if (text.startsWith(open, p - open.length) && text.startsWith(close, p) && !star)
                return Result(text.removeRange(p - open.length, p + close.length), TextRange(p - open.length))
            return Result(text.substring(0, p) + open + close + text.substring(p), TextRange(p + open.length))
        }
        var s = sel.min
        var e = sel.max
        while (s < e && text[s].isWhitespace()) s++
        while (e > s && text[e - 1].isWhitespace()) e--
        if (s == e) return Result(text, selection)
        if (mark == Mark.Code && text.substring(s, e).contains('`')) return Result(text, selection)
        // a span that cuts through the selection edge: no-op
        for (sp in all) {
            val inside = sp.open >= s && sp.end <= e
            val around = sp.contentStart <= s && sp.contentEnd >= e
            val apart = sp.end <= s || sp.open >= e
            if (!inside && !around && !apart) return Result(text, selection)
        }
        // merge: drop same-kind spans wholly inside, right to left
        val sb = StringBuilder(text)
        var shiftEnd = 0
        for (sp in all.filter { same(it) && it.open >= s && it.end <= e }.sortedByDescending { it.open }) {
            sb.delete(sp.contentEnd, sp.end)
            sb.delete(sp.open, sp.contentStart)
            shiftEnd += (sp.end - sp.contentEnd) + (sp.contentStart - sp.open)
        }
        e -= shiftEnd
        sb.insert(e, close)
        sb.insert(s, open)
        return Result(sb.toString(), TextRange(s + open.length, e + open.length))
    }

    /** `[label](url)`: a selection becomes the label, a caret inserts the url as its own label. Spaces and `)` in [url] are escaped. */
    fun insertLink(text: String, selection: TextRange, url: String): Result {
        val u = url.trim().replace(" ", "%20").replace(")", "%29").replace("(", "%28")
        val s = selection.min.coerceIn(0, text.length)
        val e = selection.max.coerceIn(0, text.length)
        val label = if (s == e) url.trim() else text.substring(s, e)
        val ins = "[$label]($u)"
        return Result(text.substring(0, s) + ins + text.substring(e), TextRange(s + 1, s + 1 + label.length))
    }

    // ---- links, clearing, the format painter --------------------------------------------------------------------

    private val LINK = Regex("""\[([^\]\n]+)]\(([^)\s]*)\)""")
    private val URL = Regex("""^https?://\S+$""", RegexOption.IGNORE_CASE)

    /** A `[label](url)` in a text: its whole range, the label's range and the address as written. */
    class LinkSpan(val start: Int, val end: Int, val labelStart: Int, val labelEnd: Int, val url: String)

    fun isUrl(s: String) = URL.matches(s.trim())

    /** The link the [sel] lies in (a caret on an edge counts), not a `[[note link]]`. */
    fun linkAt(text: String, sel: TextRange): LinkSpan? = LINK.findAll(text).firstNotNullOfOrNull { m ->
        if (m.range.first > 0 && text[m.range.first - 1] == '[') return@firstNotNullOfOrNull null
        val label = m.groups[1]!!.range
        if (sel.min >= m.range.first && sel.max <= m.range.last + 1) LinkSpan(m.range.first, m.range.last + 1, label.first, label.last + 1, m.groupValues[2]) else null
    }

    private fun escapeUrl(url: String) = url.trim().replace(" ", "%20").replace(")", "%29").replace("(", "%28")

    /** The link under [sel] pointing at [url] (blank [url] removes it, keeping the label). Null when there is no link there. */
    fun editLink(text: String, sel: TextRange, url: String): Result? {
        val l = linkAt(text, sel) ?: return null
        val label = text.substring(l.labelStart, l.labelEnd)
        if (url.isBlank()) return Result(text.substring(0, l.start) + label + text.substring(l.end), TextRange(l.start, l.start + label.length))
        return Result(text.substring(0, l.start) + "[$label](${escapeUrl(url)})" + text.substring(l.end), TextRange(l.start + 1, l.start + 1 + label.length))
    }

    /**
     * A URL pasted over a selection makes the selection a link instead of replacing it: [old] is the field before the paste, [new] after
     * (the caret right behind the pasted text). Null when this was anything else (typing, composing, a paste that is not one address).
     */
    fun pasteOverSelection(old: androidx.compose.ui.text.input.TextFieldValue, new: androidx.compose.ui.text.input.TextFieldValue): Result? {
        if (old.selection.collapsed || new.composition != null || old.composition != null || !new.selection.collapsed) return null
        val a = old.selection.min
        val b = old.selection.max
        val tail = old.text.substring(b)
        if (new.text.length <= a + tail.length || !new.text.startsWith(old.text.substring(0, a)) || !new.text.endsWith(tail)) return null
        val pasted = new.text.substring(a, new.text.length - tail.length)
        if (new.selection.start != a + pasted.length || !isUrl(pasted) || pasted != pasted.trim()) return null
        if (old.text.substring(a, b).isBlank()) return null
        return insertLink(old.text, old.selection, pasted)
    }

    /**
     * Removes every mark and link that touches [sel] (the whole text for a caret), keeping the words. The selection follows the text.
     * A mark only partly inside is removed whole: the delimiters are the one thing that goes.
     */
    fun clearFormatting(text: String, sel: TextRange): Result {
        val s = if (sel.collapsed) 0 else sel.min.coerceIn(0, text.length)
        val e = if (sel.collapsed) text.length else sel.max.coerceIn(0, text.length)
        val cuts = ArrayList<IntRange>()   // half-open as [first, last+1)
        for (sp in spans(text)) if (sp.end > s && sp.open < e) { cuts += sp.open until sp.contentStart; cuts += sp.contentEnd until sp.end }
        for (m in LINK.findAll(text)) {
            if (m.range.first > 0 && text[m.range.first - 1] == '[') continue
            if (m.range.last + 1 > s && m.range.first < e) { val l = m.groups[1]!!.range; cuts += m.range.first until l.first; cuts += (l.last + 1)..m.range.last }
        }
        val merged = ArrayList<IntRange>()
        for (c in cuts.filter { !it.isEmpty() }.sortedBy { it.first }) {
            val last = merged.lastOrNull()
            if (last != null && c.first <= last.last + 1) merged[merged.lastIndex] = last.first..maxOf(last.last, c.last) else merged += c
        }
        if (merged.isEmpty()) return Result(text, sel)
        val sb = StringBuilder(text)
        for (c in merged.asReversed()) sb.delete(c.first, c.last + 1)
        fun adj(p: Int): Int { var r = p; for (c in merged) { if (c.first >= p) break; r -= minOf(c.last + 1, p) - c.first }; return r }
        return Result(sb.toString(), TextRange(adj(sel.min), adj(sel.max)))
    }

    /** The marks the whole [sel] has, as the format painter copies them (a link is not copied). */
    fun formatOf(text: String, sel: TextRange): List<Mark> = activeMarks(text, sel).toList()

    /** [marks] on [sel] in place of whatever it had: clear, then wrap once per mark. A caret does nothing. */
    fun paintFormat(text: String, sel: TextRange, marks: List<Mark>): Result {
        if (sel.collapsed) return Result(text, sel)
        var r = clearFormatting(text, sel)
        for (m in marks) r = toggleMark(r.text, r.selection, m)
        return r
    }
}
