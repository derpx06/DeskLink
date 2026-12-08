/*
 * SPDX-License-Identifier: GPL-3.0-or-later
 */
package org.desklink.mobile.plugins.terminal

import com.termux.terminal.WcWidth

/** Finds a web link under a tapped cell of one screen row. A link wrapped over two rows is found on the row tapped, up to the wrap. */
object TerminalLinks {
    private val url = Regex("""https?://[^\s<>"'`\u0000-\u001f]+""")
    private const val TRAILING = ".,;:!?)]}>'\""

    /** The URL covering terminal column [col] of [line] (cells counted by display width), or null. */
    fun at(line: String, col: Int): String? {
        // The char index of the cell [col] starts at.
        var cell = 0
        var index = 0
        while (index < line.length) {
            val cp = line.codePointAt(index)
            val width = if (cp == ' '.code) 1 else WcWidth.width(cp).coerceIn(0, 2)
            if (col < cell + maxOf(width, 1)) break
            cell += width
            index += Character.charCount(cp)
        }
        if (index >= line.length) return null
        for (m in url.findAll(line)) {
            if (index !in m.range) continue
            var s = m.value
            // "(see https://a.b/c)." : the closing punctuation is not part of the link, unless it balances a "(" inside.
            while (s.isNotEmpty() && s.last() in TRAILING && !(s.last() == ')' && s.count { it == '(' } >= s.count { it == ')' })) {
                s = s.dropLast(1)
            }
            return if (index < m.range.first + s.length) s else null
        }
        return null
    }
}
