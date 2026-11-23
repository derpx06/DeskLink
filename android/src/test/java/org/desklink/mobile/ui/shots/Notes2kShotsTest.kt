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
import org.desklink.mobile.plugins.notes.editor.FindBar
import org.desklink.mobile.plugins.notes.editor.FormatPanel
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/** Notes 2K: a showcase note with every new block, inline mark and page option, the grouped slash menu, find and the format panel. */
abstract class Notes2kShots : ShotTest() {
    private val ctx get() = compose.activity
    open val pane = false

    private val showcase = """
        # Showcase

        Text with **bold**, *italic*, ~~strike~~, <u>underline</u>, ==highlight==, `code` and <span data-c="red">red</span> or <span data-c="blue">blue</span> words, a [link](https://example.org) and [[Roadmap]] on 2026-11-23.

        > [!note] Info callout
        > [!tip] Tip callout
        > [!warning] Warning callout
        > [!danger] Danger callout

        - Bullet one
          - Nested two
            - Nested three
              - Nested four
        - [x] Done
          - [ ] Nested to-do

        ```kotlin
        fun main() = println("hi")
        ```

        | Item | Qty |
        | --- | --- |
        | Tea | 2 |
        | Milk | 1 |

        <details>
        <summary>A toggle</summary>

        Hidden words inside.
        </details>

        ---
        End of the page #notes
    """.trimIndent()

    private fun clearStore() = NotesStore.with(ctx) { s -> s.notes.clear(); s.snippets.clear(); Unit to true }
    private fun editor(id: String) = @Composable {
        remember { NotesUi(ctx, mutableStateOf<String?>(id)) }.Editor(id, embedded = pane, inPane = pane) {}
    }

    private fun made(): String {
        clearStore()
        val id = NotesStore.newNote(ctx, "Showcase note", showcase)!!
        NotesStore.editMeta(ctx, id, "icon", "🔥"); NotesStore.editMeta(ctx, id, "cover", "violet"); NotesStore.editMeta(ctx, id, "font", "serif")
        return id
    }

    @Test fun showcaseNote() { shoot("n2k-showcase", editor(made())) }

    @Test fun showcaseSmallFullWidth() {
        val id = made()
        NotesStore.editMeta(ctx, id, "small", true); NotesStore.editMeta(ctx, id, "width", "full"); NotesStore.editMeta(ctx, id, "font", "mono")
        shoot("n2k-small-full", editor(id))
    }

    /** The blocks alone, the lower half of the showcase (list nesting, code label, table, toggle open and folded). */
    @Test fun lowerBlocks() {
        shoot("n2k-blocks") {
            val c = remember {
                EditorController(EditorState.fromBody(showcase.substringAfter("> [!danger] Danger callout\n\n"))).also { c ->
                    c.folded.add(c.state.blocks.first { it.current is org.desklink.mobile.plugins.notes.editor.Block.Toggle }.key)
                }
            }
            Column(Modifier.fillMaxSize().padding(top = 48.dp)) { BlockEditor(c, Modifier.weight(1f)) }
        }
    }

    @Test fun slashMenuGrouped() {
        shoot("n2k-slash") {
            val c = remember {
                val st = EditorState.fromBody("# Heading\n\nSome words here\n\n")
                EditorController(st).also { c ->
                    val last = st.blocks.last()
                    st.update(last.key, TextFieldValue("/", TextRange(1)))
                    c.focusTarget = last.key; c.focused = last.key
                }
            }
            Column(Modifier.fillMaxSize().padding(top = 48.dp)) {
                BlockEditor(c, Modifier.weight(1f))
                EditorToolbar(c.tools(), Modifier.padding(horizontal = 8.dp, vertical = 6.dp))
            }
        }
    }

    @Test fun findOpenWithMatches() {
        shoot("n2k-find") {
            val c = remember {
                EditorController(EditorState.fromBody("# Find me\n\nThe word note appears in this note twice.\n\n- a Note in a list\n\n```\nnote in code\n```")).also { it.findOpen = true; it.findQuery = "note" }
            }
            Column(Modifier.fillMaxSize().padding(top = 48.dp)) {
                FindBar(c, onStep = {}, onClose = {})
                BlockEditor(c, Modifier.weight(1f))
            }
        }
    }

    @Test fun formatPanel() {
        shoot("n2k-format") {
            val c = remember { EditorController(EditorState.fromBody("Some **bold** words")).also { c -> c.focused = c.state.blocks[0].key } }
            Column(Modifier.fillMaxSize().padding(top = 48.dp, start = 12.dp, end = 12.dp)) {
                FormatPanel(c)
                BlockEditor(c, Modifier.weight(1f))
            }
        }
    }
}

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w412dp-h900dp-xxhdpi")
class Notes2kPhoneShots : Notes2kShots() { override val form = "n2k-p412" }

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w412dp-h900dp-xxhdpi")
class Notes2kFont20Shots : Notes2kShots() {
    override val form = "n2k-p412-f20"
    @Before fun fontScale() = RuntimeEnvironment.setFontScale(2.0f)
}

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w1100dp-h800dp-xhdpi")
class Notes2kTabletShots : Notes2kShots() {
    override val form = "n2k-sw840l"
    override val pane = true
}

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "ldrtl-w360dp-h900dp-xhdpi")
class Notes2kRtlShots : Notes2kShots() {
    override val form = "n2k-rtl"
    override val rtl = true
}
