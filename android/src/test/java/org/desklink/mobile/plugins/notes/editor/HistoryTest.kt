package org.desklink.mobile.plugins.notes.editor

import androidx.compose.ui.text.TextRange
import org.junit.Assert.*
import org.junit.Test

class HistoryTest {
    private var t = 0L
    private fun h(cap: Int = 100) = History({ t }, cap)
    private fun s(body: String) = Snapshot(body, 1, 0, TextRange(body.length))

    @Test fun typingWithin700msIsOneStep() {
        val h = h(); h.reset(s(""))
        for ((i, b) in listOf("a", "ab", "abc").withIndex()) { t = 1000L + i * 300; h.push(s(b), false) }
        assertEquals("", h.undo()?.body)
        assertFalse(h.canUndo)
        assertEquals("abc", h.redo()?.body)
    }

    @Test fun pauseStartsANewStep() {
        val h = h(); h.reset(s(""))
        t = 0; h.push(s("a"), false)
        t = 800; h.push(s("ab"), false)
        assertEquals("a", h.undo()?.body)
        assertEquals("", h.undo()?.body)
        assertNull(h.undo())
    }

    @Test fun structuralOpsAreBoundaries() {
        val h = h(); h.reset(s("x"))
        t = 0; h.push(s("xy"), false)
        t = 10; h.push(s("xy\nz"), true)      // split
        t = 20; h.push(s("xy\nzz"), false)    // typing right after a boundary is its own step
        t = 30; h.push(s("xy\nzzz"), false)   // ...and coalesces with later typing
        assertEquals("xy\nz", h.undo()?.body)
        assertEquals("xy", h.undo()?.body)
        assertEquals("x", h.undo()?.body)
        assertFalse(h.canUndo)
    }

    @Test fun twoStructuralPushesInARowAreTwoSteps() {
        val h = h(); h.reset(s("a"))
        h.push(s("a\nb"), true); h.push(s("a\nb\nc"), true)
        assertEquals("a\nb", h.undo()?.body); assertEquals("a", h.undo()?.body)
    }

    @Test fun newEditClearsRedo() {
        val h = h(); h.reset(s("a"))
        t = 0; h.push(s("ab"), false)
        h.undo()
        assertTrue(h.canRedo)
        t = 5000; h.push(s("ac"), false)
        assertFalse(h.canRedo)
    }

    @Test fun capDropsTheOldest() {
        val h = h(cap = 100); h.reset(s("0"))
        for (i in 1..150) h.push(s("$i"), true)
        var n = 0; var last = ""
        while (true) { last = h.undo()?.body ?: break; n++ }
        assertEquals(100, n); assertEquals("50", last)
    }

    @Test fun unchangedBodyIsNotAStep() {
        val h = h(); h.reset(s("a"))
        h.push(Snapshot("a", 1, 0, TextRange(0)), false)
        assertFalse(h.canUndo)
    }

    @Test fun undoRedoRoundTripKeepsFocus() {
        val h = h(); h.reset(Snapshot("a", 7, 2, TextRange(1)))
        h.push(Snapshot("ab", 7, 2, TextRange(2)), true)
        val u = h.undo()!!
        assertEquals(7L, u.focusKey); assertEquals(2, u.focusIndex); assertEquals(TextRange(1), u.selection)
        assertEquals("ab", h.redo()?.body)
    }
}
