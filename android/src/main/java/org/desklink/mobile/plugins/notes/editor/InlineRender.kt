/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.plugins.notes.editor

import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.font.FontStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.OffsetMapping
import androidx.compose.ui.text.input.TransformedText
import androidx.compose.ui.text.input.VisualTransformation
import androidx.compose.ui.text.style.TextDecoration

/** The colours the inline renderer paints with, all from tokens (the caller fills them). */
class InlineColours(
    val faint: Color,
    val accent: Color,
    val codeBg: Color,
    val highlight: Color,
    val palette: Map<String, Color>,
    val mono: androidx.compose.ui.text.font.FontFamily,
    /** Find in note: a match, and the one the person is on. */
    val find: Color = Color.Transparent,
    val findCurrent: Color = Color.Transparent,
)

/**
 * One block's inline marks as styles over the raw text. [hide] cuts the markers out of what is shown (the focused block too: the text looks
 * finished while it is typed), with an [OffsetMapping] for the caret.
 */
class InlineTransformation(
    private val hide: Boolean,
    private val c: InlineColours,
    /** False for raw blocks (code, tables): no marks are read there, only the find highlight is drawn. */
    private val marks: Boolean = true,
    /** Find matches in this block's text, and the one that is current (a range of [find]), if any. */
    private val find: List<IntRange> = emptyList(),
    private val findCurrent: IntRange? = null,
) : VisualTransformation {
    private class Cut(val start: Int, val end: Int)

    private val link = Regex("""\[([^\]\n]+)]\(([^)\s]*)\)""")
    private val wiki = Regex("""\[\[([^\]\n]+)]]""")
    private val tag = Regex("""(?<=^|\s)#[\p{L}\p{N}_][\p{L}\p{N}_/-]*""")

    override fun filter(text: AnnotatedString): TransformedText {
        val raw = text.text
        val styles = ArrayList<Triple<SpanStyle, Int, Int>>()
        val markers = ArrayList<Cut>()
        if (marks) for (sp in InlineMarks.spans(raw)) {
            val s: SpanStyle = when (val m = sp.mark) {
                Mark.Bold -> SpanStyle(fontWeight = FontWeight.Bold)
                Mark.Italic -> SpanStyle(fontStyle = FontStyle.Italic)
                Mark.Strike -> SpanStyle(textDecoration = TextDecoration.LineThrough)
                Mark.Underline -> SpanStyle(textDecoration = TextDecoration.Underline)
                Mark.Highlight -> SpanStyle(background = c.highlight)
                Mark.Code -> SpanStyle(fontFamily = c.mono, background = c.codeBg)
                is Mark.Colour -> SpanStyle(color = c.palette[m.name] ?: c.accent)
            }
            styles += Triple(s, sp.contentStart, sp.contentEnd)
            markers += Cut(sp.open, sp.contentStart); markers += Cut(sp.contentEnd, sp.end)
        }
        val linkStyle = SpanStyle(color = c.accent, textDecoration = TextDecoration.Underline)
        if (marks) for (m in wiki.findAll(raw)) {
            styles += Triple(linkStyle, m.range.first + 2, m.range.last - 1)
            markers += Cut(m.range.first, m.range.first + 2); markers += Cut(m.range.last - 1, m.range.last + 1)
        }
        if (marks) for (m in link.findAll(raw)) {
            if (raw.startsWith("[[", m.range.first) || (m.range.first > 0 && raw[m.range.first - 1] == '[')) continue
            val label = m.groups[1]!!.range
            styles += Triple(linkStyle, label.first, label.last + 1)
            markers += Cut(m.range.first, label.first); markers += Cut(label.last + 1, m.range.last + 1)
        }
        if (marks) for (m in tag.findAll(raw)) styles += Triple(SpanStyle(color = c.accent, fontWeight = FontWeight.SemiBold), m.range.first, m.range.last + 1)

        // Merge overlapping cuts (a marker inside a link's address) into disjoint, ordered ranges.
        val cuts = ArrayList<Cut>()
        if (hide) for (k in markers.sortedBy { it.start }) {
            val last = cuts.lastOrNull()
            if (last != null && k.start <= last.end) { if (k.end > last.end) cuts[cuts.lastIndex] = Cut(last.start, k.end) } else cuts += k
        }
        fun toT(o: Int): Int { var r = o; for (k in cuts) { if (k.start >= o) break; r -= minOf(k.end, o) - k.start }; return r }

        val b = AnnotatedString.Builder()
        var from = 0
        for (k in cuts) { b.append(raw.substring(from, k.start)); from = k.end }
        b.append(raw.substring(from))
        if (!hide) for (k in markers) b.addStyle(SpanStyle(color = c.faint), k.start, k.end)
        for ((s, a, z) in styles) { val ta = toT(a); val tz = toT(z); if (tz > ta) b.addStyle(s, ta, tz) }
        for (r in find) {
            val ta = toT(r.first); val tz = toT(r.last + 1)
            if (tz > ta) b.addStyle(SpanStyle(background = if (r == findCurrent) c.findCurrent else c.find), ta, tz)
        }

        val mapping = if (cuts.isEmpty()) OffsetMapping.Identity else object : OffsetMapping {
            override fun originalToTransformed(offset: Int) = toT(offset.coerceIn(0, raw.length))
            override fun transformedToOriginal(offset: Int): Int {
                var o = offset
                var removed = 0
                for (k in cuts) { if (k.start - removed < offset) { o += k.end - k.start; removed += k.end - k.start } else break }
                return o.coerceIn(0, raw.length)
            }
        }
        return TransformedText(b.toAnnotatedString(), mapping)
    }
}
