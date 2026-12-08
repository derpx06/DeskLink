/*
 * SPDX-License-Identifier: GPL-3.0-or-later
 */
package org.desklink.mobile.plugins.terminal

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class TerminalLinksTest {
    private val line = "see https://example.com/a?b=1 for more"

    @Test
    fun aTapAnywhereOnTheLinkFindsIt() {
        for (col in 4..28) assertEquals("col $col", "https://example.com/a?b=1", TerminalLinks.at(line, col))
    }

    @Test
    fun aTapOffTheLinkFindsNothing() {
        assertNull(TerminalLinks.at(line, 0))
        assertNull(TerminalLinks.at(line, 3))
        assertNull(TerminalLinks.at(line, 30))
        assertNull(TerminalLinks.at(line, 500))
    }

    @Test
    fun closingPunctuationIsNotPartOfTheLink() {
        assertEquals("https://a.b/c", TerminalLinks.at("(see https://a.b/c).", 8))
        assertEquals("https://a.b/c", TerminalLinks.at("go to https://a.b/c, then", 8))
    }

    @Test
    fun aBalancedParenthesisStaysInTheLink() {
        assertEquals("https://en.wikipedia.org/wiki/Foo_(bar)", TerminalLinks.at("https://en.wikipedia.org/wiki/Foo_(bar)", 5))
    }

    @Test
    fun wideCharactersBeforeTheLinkCountTwoCells() {
        // two wide chars = 4 cells, a space, then the link starting at cell 5
        assertEquals("http://x.io", TerminalLinks.at("日本 http://x.io", 5))
        assertNull(TerminalLinks.at("日本 http://x.io", 2))
    }

    @Test
    fun onlyWebLinksAreOffered() {
        assertNull(TerminalLinks.at("file:///etc/passwd and javascript:alert(1)", 10))
    }
}
