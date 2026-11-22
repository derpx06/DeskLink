/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.ui.shots

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import org.desklink.mobile.plugins.notes.editor.EditorToolbar
import org.desklink.mobile.plugins.notes.editor.EditorTools
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/** The editor's formatting strip: rest, with tools selected, with undo/redo disabled; scrolls sideways when narrow. */
abstract class EditorToolbarShots : ShotTest() {
    @Test fun strip() = shoot("editor-toolbar") {
        Column(Modifier.fillMaxWidth().padding(vertical = 24.dp, horizontal = 16.dp), verticalArrangement = androidx.compose.foundation.layout.Arrangement.spacedBy(16.dp)) {
            EditorToolbar(EditorTools.of(disabled = setOf("undo", "redo")) {})
            EditorToolbar(EditorTools.of(selected = setOf("h2", "bold", "todo"), disabled = setOf("redo")) {})
            Box(Modifier.align(Alignment.CenterHorizontally)) { EditorToolbar(EditorTools.of(selected = setOf("italic", "strike")) {}) }
        }
    }
}

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w412dp-h900dp-xxhdpi")
class EditorToolbarPhoneShots : EditorToolbarShots() { override val form = "p412" }

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w412dp-h900dp-xxhdpi")
class EditorToolbarFont20Shots : EditorToolbarShots() {
    override val form = "p412-f20"
    @Before fun fontScale() = RuntimeEnvironment.setFontScale(2.0f)
}

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w1100dp-h800dp-xhdpi")
class EditorToolbarTabletShots : EditorToolbarShots() { override val form = "sw840l" }

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "ldrtl-w360dp-h900dp-xhdpi")
class EditorToolbarRtlShots : EditorToolbarShots() {
    override val form = "rtl"
    override val rtl = true
}
