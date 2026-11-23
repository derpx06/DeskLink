/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.plugins.notes.editor

import androidx.compose.ui.text.TextRange
import org.desklink.mobile.plugins.notes.editor.Block.*

/**
 * A note as Markdown, plain text or an HTML page (for printing). Pure: nothing here touches Android, so every rule is a unit test.
 * The note body already IS markdown; [markdown] only puts the title in front.
 */
object NoteExport {
    /** The note as a Markdown document: `# title`, a blank line, then the body as it is (a note with no title is just the body). */
    fun markdown(title: String, body: String): String {
        val t = title.trim().replace(Regex("\\s+"), " ")
        return if (t.isEmpty()) body else if (body.isBlank()) "# $t\n" else "# $t\n\n$body"
    }

    /** A file name for the note: the title with what a file system dislikes replaced, at most 60 characters, never empty. */
    fun fileName(title: String, ext: String): String {
        val base = title.trim().replace(Regex("[\\\\/:*?\"<>|\\p{Cntrl}]+"), " ").replace(Regex("\\s+"), " ").trim().take(60).trim().trim('.')
        return (base.ifEmpty { "note" }) + "." + ext
    }

    // ---- plain text -----------------------------------------------------------------------------------------------

    /** The note as plain text: marks, link syntax and block markers become what a reader would see (`label (url)`, bullets, ticks). */
    fun plain(title: String, body: String): String {
        val out = StringBuilder()
        if (title.isNotBlank()) out.append(title.trim()).append("\n\n")
        val blocks = BlockParser.renumbered(BlockParser.parse(body))
        out.append(plainBlocks(blocks).joinToString("\n"))
        return out.toString().trimEnd('\n').let { if (it.isEmpty()) "" else it + "\n" }
    }

    private fun plainBlocks(blocks: List<Block>): List<String> = blocks.flatMap { b ->
        val pad = "  ".repeat(b.listLevel)
        when (b) {
            is Heading -> listOf(inlinePlain(b.text))
            is Paragraph -> b.text.split("\n").map { inlinePlain(it) }
            is Bullet -> listOf("$pad• ${inlinePlain(b.text)}")
            is Numbered -> listOf("$pad${b.number}. ${inlinePlain(b.text)}")
            is Todo -> listOf("$pad${if (b.checked) "[x]" else "[ ]"} ${inlinePlain(b.text)}")
            is Quote -> listOf("> ${inlinePlain(b.text)}")
            is Callout -> listOf("${b.kind.replaceFirstChar { it.uppercase() }}: ${inlinePlain(b.text)}")
            is Code -> b.body
            is Divider -> listOf("---")
            is Table -> b.rows.filterIndexed { i, _ -> i != 1 }.map { r -> r.joinToString("\t") { inlinePlain(it) } }
            is Toggle -> listOf(inlinePlain(b.summary)) + plainBlocks(BlockParser.renumbered(b.children)).map { "  $it" }
            is Raw -> b.raw
        }
    }

    private val LINK = Regex("""\[([^\]\n]+)]\(([^)\s]*)\)""")
    private val WIKI = Regex("""\[\[([^\]\n]+)]]""")

    private fun inlinePlain(t: String): String {
        val withLinks = LINK.replace(t) { m ->
            if (m.range.first > 0 && t[m.range.first - 1] == '[') m.value
            else if (m.groupValues[2].isEmpty() || m.groupValues[1] == m.groupValues[2]) m.groupValues[1] else "${m.groupValues[1]} (${m.groupValues[2]})"
        }
        val unwiki = WIKI.replace(withLinks) { it.groupValues[1] }
        return InlineMarks.clearFormatting(unwiki, TextRange(0)).text
    }

    // ---- HTML (print) ---------------------------------------------------------------------------------------------

    fun escape(s: String) = s.replace("&", "&amp;").replace("<", "&lt;").replace(">", "&gt;").replace("\"", "&quot;")

    private class Edit(val start: Int, val end: Int, val html: String)

    /** One line of inline markdown as HTML: marks become tags, links become anchors, everything else is escaped text. */
    fun inlineHtml(t: String): String {
        val edits = ArrayList<Edit>()
        for (sp in InlineMarks.spans(t)) {
            val (o, c) = when (val m = sp.mark) {
                Mark.Bold -> "<b>" to "</b>"; Mark.Italic -> "<i>" to "</i>"; Mark.Strike -> "<s>" to "</s>"
                Mark.Underline -> "<u>" to "</u>"; Mark.Highlight -> "<mark>" to "</mark>"; Mark.Code -> "<code>" to "</code>"
                is Mark.Colour -> "<span class=\"c-${m.name.filter { it.isLetter() }}\">" to "</span>"
            }
            edits += Edit(sp.open, sp.contentStart, o); edits += Edit(sp.contentEnd, sp.end, c)
        }
        for (m in LINK.findAll(t)) {
            if (m.range.first > 0 && t[m.range.first - 1] == '[') continue
            val l = m.groups[1]!!.range
            val url = m.groupValues[2]
            val safe = url.startsWith("http://", true) || url.startsWith("https://", true) || url.startsWith("mailto:", true)
            edits += Edit(m.range.first, l.first, if (safe) "<a href=\"${escape(url)}\">" else "<span>")
            edits += Edit(l.last + 1, m.range.last + 1, if (safe) "</a>" else "</span>")
        }
        for (m in WIKI.findAll(t)) { edits += Edit(m.range.first, m.range.first + 2, ""); edits += Edit(m.range.last - 1, m.range.last + 1, "") }
        // Edits that sit inside another edit (a mark's star inside a link address) are dropped; the outer one wins.
        val sb = StringBuilder()
        var at = 0
        for (e in edits.sortedWith(compareBy({ it.start }, { -(it.end - it.start) }))) {
            if (e.start < at) continue
            sb.append(escape(t.substring(at, e.start))).append(e.html)
            at = e.end
        }
        sb.append(escape(t.substring(at)))
        return sb.toString()
    }

    /** A whole printable page. [font] and [small] are the note's page look (`sans`/`serif`/`mono`). */
    fun html(title: String, body: String, font: String = "sans", small: Boolean = false): String {
        val sb = StringBuilder()
        sb.append("<!doctype html><html><head><meta charset=\"utf-8\"><title>").append(escape(title.ifBlank { "Note" })).append("</title><style>")
        val family = when (font) { "serif" -> "Georgia, 'Times New Roman', serif"; "mono" -> "ui-monospace, Menlo, Consolas, monospace"; else -> "-apple-system, 'Segoe UI', Roboto, Helvetica, Arial, sans-serif" }
        sb.append("body{font-family:").append(family).append(";font-size:").append(if (small) "12pt" else "14pt")
            .append(";line-height:1.5;color:black;margin:0}h1,h2,h3{line-height:1.25;margin:1em 0 .3em}p,div.l{margin:.25em 0}")
            .append("blockquote{margin:.5em 0;padding-left:.8em;border-left:3px solid gray;color:dimgray}pre{background:whitesmoke;padding:.6em;border-radius:6px;white-space:pre-wrap;font-size:90%}")
            .append("code{font-family:monospace;background:whitesmoke}mark{background:khaki}hr{border:0;border-top:1px solid silver}table{border-collapse:collapse;margin:.5em 0}")
            .append("td,th{border:1px solid silver;padding:.25em .6em}th{background:whitesmoke}.callout{margin:.5em 0;padding:.5em .8em;border-radius:6px;border:1px solid silver}")
            .append(".callout.tip{background:honeydew}.callout.warning{background:lightyellow}.callout.danger,.callout.important{background:mistyrose}.callout.note{background:aliceblue}")
            .append(".c-red{color:crimson}.c-orange{color:darkorange}.c-yellow{color:goldenrod}.c-green{color:seagreen}.c-blue{color:royalblue}.c-purple{color:rebeccapurple}</style></head><body>")
        if (title.isNotBlank()) sb.append("<h1>").append(escape(title.trim())).append("</h1>")
        htmlBlocks(BlockParser.renumbered(BlockParser.parse(body)), sb)
        return sb.append("</body></html>").toString()
    }

    private fun htmlBlocks(blocks: List<Block>, sb: StringBuilder) {
        for (b in blocks) {
            val ml = "margin-left:${b.listLevel * 1.4}em"
            when (b) {
                is Heading -> sb.append("<h${b.level}>").append(inlineHtml(b.text)).append("</h${b.level}>")
                is Paragraph -> if (b.text.isNotEmpty()) sb.append("<p>").append(b.text.split("\n").joinToString("<br>") { inlineHtml(it) }).append("</p>")
                is Bullet -> sb.append("<div class=\"l\" style=\"$ml\">&bull; ").append(inlineHtml(b.text)).append("</div>")
                is Numbered -> sb.append("<div class=\"l\" style=\"$ml\">${b.number}. ").append(inlineHtml(b.text)).append("</div>")
                is Todo -> sb.append("<div class=\"l\" style=\"$ml\">").append(if (b.checked) "&#9745; " else "&#9744; ")
                    .append(if (b.checked) "<s>" else "").append(inlineHtml(b.text)).append(if (b.checked) "</s>" else "").append("</div>")
                is Quote -> sb.append("<blockquote>").append(inlineHtml(b.text)).append("</blockquote>")
                is Callout -> sb.append("<div class=\"callout ${b.kind.filter { it.isLetter() }}\">").append(inlineHtml(b.text)).append("</div>")
                is Code -> sb.append("<pre>").append(escape(b.body.joinToString("\n"))).append("</pre>")
                is Divider -> sb.append("<hr>")
                is Table -> {
                    sb.append("<table>")
                    b.rows.forEachIndexed { i, r ->
                        if (i == 1) return@forEachIndexed
                        val tag = if (i == 0) "th" else "td"
                        sb.append("<tr>"); r.forEach { sb.append("<$tag>").append(inlineHtml(it)).append("</$tag>") }; sb.append("</tr>")
                    }
                    sb.append("</table>")
                }
                is Toggle -> { sb.append("<details open><summary>").append(inlineHtml(b.summary)).append("</summary>"); htmlBlocks(BlockParser.renumbered(b.children), sb); sb.append("</details>") }
                // Raw HTML from another app is shown as text, never run in the print view.
                is Raw -> sb.append("<pre>").append(escape(b.raw.joinToString("\n"))).append("</pre>")
            }
            sb.append('\n')
        }
    }
}
