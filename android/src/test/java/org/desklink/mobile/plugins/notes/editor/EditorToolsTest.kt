/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.plugins.notes.editor

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class EditorToolsTest {
    @Test fun idsAreUniqueAndInStripOrder() {
        assertEquals(listOf("h1", "h2", "h3", "bold", "italic", "strike", "todo", "bullets", "numbers", "undo", "redo"), EditorTools.ids)
        assertEquals(EditorTools.ids.size, EditorTools.ids.toSet().size)
    }

    @Test fun everyToolHasAFaceANameAndATip() {
        val tools = EditorTools.of {}
        assertTrue(tools.all { it.name != 0 && it.tip != 0 && (it.icon != null || it.glyph.isNotEmpty()) })
        assertEquals(setOf("undo", "redo"), tools.filter { it.icon != null }.map { it.id }.toSet())
    }

    @Test fun stateAndActionsAreFilledFromTheCaller() {
        val ran = mutableListOf<String>()
        val tools = EditorTools.of(selected = setOf("bold"), disabled = setOf("redo")) { ran += it }
        assertEquals(listOf("bold"), tools.filter { it.selected }.map { it.id })
        assertEquals(listOf("redo"), tools.filter { !it.enabled }.map { it.id })
        tools.first { it.id == "italic" }.action()
        assertEquals(listOf("italic"), ran)
        assertFalse(tools.first().groupStart)
    }
}
