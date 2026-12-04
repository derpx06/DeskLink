/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.ui.shots

import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.runtime.Composable
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.TextRange
import androidx.compose.ui.text.input.TextFieldValue
import androidx.compose.ui.unit.dp
import org.desklink.mobile.plugins.notes.NotesActivity
import org.desklink.mobile.plugins.notes.NotesStore
import org.desklink.mobile.plugins.notes.NotesUi
import org.desklink.mobile.plugins.notes.editor.BlockEditor
import org.desklink.mobile.plugins.notes.editor.EditorController
import org.desklink.mobile.plugins.notes.editor.EditorState
import org.desklink.mobile.plugins.notes.editor.EditorToolbar
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/** The block editor: empty, a typical note, a long one, a trashed one, the slash menu open and the strip with a block focused. */
abstract class NoteBlockEditorShots : ShotTest() {
    private val ctx get() = compose.activity
    open val pane = false

    private fun clearStore() = NotesStore.with(ctx) { s -> s.notes.clear(); s.snippets.clear(); Unit to true }
    private fun editor(id: String?) = @Composable {
        remember { NotesUi(ctx, mutableStateOf(id)) }.Editor(id ?: NotesActivity.NEW, embedded = pane, inPane = pane) {}
    }

    private val typical = """
        # Plan for May

        Ship the **new editor** this week, then *polish* it. Tag it #notes and see [[Roadmap]].

        ## To do
        - [x] Write the spec
        - [ ] Build the rows
        - [ ] Test on a phone

        > Keep it small and calm.

        > [!tip] Press / for blocks
        1. Open a note
        2. Type a slash

        ```
        let ok = true;
        ```
        ---
        Done for now, see the [docs](https://example.org/d) or ==mark== it.
    """.trimIndent()

    @Test fun empty() { clearStore(); shoot("ne-empty", editor(null)) }

    @Test fun typical() {
        clearStore()
        shoot("ne-typical", editor(NotesStore.newNote(ctx, "Plan for May", typical)!!))
    }

    @Test fun long() {
        clearStore()
        val body = (1..40).joinToString("\n\n") { "Line $it of a long note with some words to read." }
        shoot("ne-long", editor(NotesStore.newNote(ctx, "A long note", body)!!))
    }

    @Test fun trashed() {
        clearStore()
        val id = NotesStore.newNote(ctx, "Old plan", "# Old\n\nNothing to see.")!!
        NotesStore.moveToTrash(ctx, id)
        shoot("ne-trashed", editor(id))
    }

    /** The engine and rows with a block focused and "/" typed: the slash popup and the strip, without the screen around them. */
    @Test fun slashAndStrip() {
        shoot("ne-slash") {
            val c = remember {
                val st = EditorState.fromBody("# Heading\n\nSome words here\n\n")
                EditorController(st).also { c ->
                    val last = st.blocks.last()
                    st.update(last.key, TextFieldValue("/", TextRange(1)))
                    c.focusTarget = last.key
                    c.focused = last.key
                }
            }
            Column(Modifier.fillMaxSize().padding(top = 48.dp)) {
                BlockEditor(c, Modifier.weight(1f))
                EditorToolbar(c.tools(), Modifier.padding(horizontal = 8.dp, vertical = 6.dp))
            }
        }
    }
}

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w412dp-h900dp-xxhdpi")
class NoteBlockEditorPhoneShots : NoteBlockEditorShots() { override val form = "p412" }

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w412dp-h900dp-xxhdpi")
class NoteBlockEditorFont20Shots : NoteBlockEditorShots() {
    override val form = "p412-f20"
    @Before fun fontScale() = RuntimeEnvironment.setFontScale(2.0f)
}

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w1100dp-h800dp-xhdpi")
class NoteBlockEditorTabletShots : NoteBlockEditorShots() {
    override val form = "sw840l"
    override val pane = true
}

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "ldrtl-w360dp-h900dp-xhdpi")
class NoteBlockEditorRtlShots : NoteBlockEditorShots() {
    override val form = "rtl"
    override val rtl = true
}

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w412dp-h900dp-xxhdpi")
class NoteBlockEditorHighContrastShots : NoteBlockEditorShots() {
    override val form = "p412-hc"
    override val highContrast = true
}
