package org.desklink.mobile.plugins.notes.editor

/**
 * `#tag` extraction, the SAME rule as the desktop (DeskLink/src/window/notes_md.rs, `parse()` arm `b'#'`, ~line 232):
 * a `#` at the start of a line or after whitespace or `(` (here also after a leading run of `*_~=` marks, which the
 * desktop reaches by recursing into emphasis); the name is the run of alphanumerics (Rust `is_alphanumeric`:
 * Alphabetic or Numeric) and `_ - /`, with trailing `-`/`/` trimmed; kept when non-empty, not all ASCII digits and at
 * most 50 characters; lower-cased. `# heading` and `## x` give an empty name, so headings are never tags.
 * Skipped as the desktop skips: inline code spans, `[[wiki]]` links, the `(url)` of a link and bare URLs; and, as a
 * block rule, fenced code. Order of first appearance, duplicates dropped.
 */
object Tags {
    fun extract(body: String): List<String> {
        val out = LinkedHashSet<String>()
        var fenced = false
        for (line in body.replace("\r\n", "\n").split("\n")) {
            if (line.startsWith("```")) { fenced = !fenced; continue }
            if (!fenced) scan(line, out)
        }
        return out.toList()
    }

    /** Tags of one line of text (no fence handling). */
    fun scan(line: String, out: MutableCollection<String>) {
        var i = 0
        while (i < line.length) {
            val c = line[i]
            when {
                c == '`' -> {
                    val end = line.indexOf('`', i + 1)
                    if (end > i + 1) { i = end + 1; continue }
                }
                c == '[' && line.startsWith("[[", i) -> {
                    val end = line.indexOf("]]", i + 2)
                    if (end > 0) { i = end + 2; continue }
                }
                c == ']' && line.startsWith("](", i) -> {
                    val end = line.indexOf(')', i + 2)
                    if (end > 0) { i = end + 1; continue }
                }
                (c == 'h' || c == 'H') && isBoundary(line, i) && (line.startsWith("http://", i, true) || line.startsWith("https://", i, true)) -> {
                    var e = i
                    while (e < line.length && !line[e].isWhitespace() && line[e] != '<' && line[e] != '>') e++
                    i = e; continue
                }
                c == '#' && isBoundary(line, i) -> {
                    val name = nameAt(line, i + 1)
                    if (name != null) { out += name.lowercase(); i += 1 + nameLen(line, i + 1); continue }
                }
            }
            i++
        }
    }

    private fun isBoundary(line: String, i: Int): Boolean {
        var k = i - 1
        while (k >= 0 && line[k] in "*_~=") k--
        return k < 0 || line[k].isWhitespace() || line[k] == '('
    }

    private fun isNameChar(cp: Int) = Character.isAlphabetic(cp) || when (Character.getType(cp).toByte()) {
        Character.DECIMAL_DIGIT_NUMBER, Character.LETTER_NUMBER, Character.OTHER_NUMBER -> true
        else -> false
    } || cp == '_'.code || cp == '-'.code || cp == '/'.code

    /** Length in UTF-16 units of the trimmed name starting at [from]. */
    private fun nameLen(line: String, from: Int): Int {
        var e = from
        while (e < line.length) {
            val cp = line.codePointAt(e)
            if (!isNameChar(cp)) break
            e += Character.charCount(cp)
        }
        while (e > from && (line[e - 1] == '-' || line[e - 1] == '/')) e--
        return e - from
    }

    private fun nameAt(line: String, from: Int): String? {
        val n = nameLen(line, from)
        if (n == 0) return null
        val name = line.substring(from, from + n)
        if (name.all { it in '0'..'9' }) return null
        if (name.codePointCount(0, name.length) > 50) return null
        return name
    }
}
