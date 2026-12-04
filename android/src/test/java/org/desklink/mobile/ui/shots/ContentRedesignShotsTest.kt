/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.ui.shots

import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import org.desklink.mobile.plugins.folders.BucketEngine
import org.desklink.mobile.plugins.folders.BucketUi
import org.desklink.mobile.plugins.notes.NotesStore
import org.desklink.mobile.plugins.notes.NotesUi
import org.desklink.mobile.ui.compose.screen.tabs.FilesTab
import org.desklink.mobile.ui.compose.screen.tabs.NotesTab
import org.desklink.mobile.ui.compose.screen.transfers.TransferActions
import org.junit.After
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/** The states the redesigned Files and Notes tabs add: loading (shimmer rows), error (one sentence, one action) and the editor pane of a wide window. */
abstract class ContentStatesShots : ShotTest() {
    private val desk = "manas-82xf"
    private val ctx get() = compose.activity
    private val noop = TransferActions({}, {}, {}, {}, {}, {}, {})

    @After fun clear() = BucketEngine.setViewsForTest(emptyMap())

    @Test fun filesLoading() {
        BucketEngine.setViewsForTest(emptyMap())
        shoot("c-files-loading") { FilesTab(BucketUi(ctx, isConnected = { true }), "d1", desk, null, emptyList(), 0, noop, loading = true) }
    }
    @Test fun filesError() {
        BucketEngine.setViewsForTest(emptyMap())
        shoot("c-files-error") { FilesTab(BucketUi(ctx, isConnected = { true }), "d1", desk, null, emptyList(), 0, noop, error = true) }
    }
    @Test fun notesEditorPane() {
        NotesStore.with(ctx) { s -> s.notes.clear(); s.snippets.clear(); Unit to true }
        NotesStore.newNote(ctx, "Meeting 2026-11-20", "Quick sync with the team about the release.\n\n- [x] Attendees\n- [ ] Next steps")?.let { id ->
            NotesStore.editNote(ctx, id) { it.copy(pinned = true) }
            NotesStore.newNote(ctx, "Shopping and errands", "Milk, charger, print tickets")
            shoot("c-notes-pane") {
                val ui = remember { NotesUi(ctx, mutableStateOf(id)) }
                NotesTab(ui, ctx, desk, clipboardOn = true, onClipboard = {}, onSendClipboard = {}, onMessage = {})
            }
        }
        NotesStore.with(ctx) { s -> s.notes.clear(); Unit to true }
    }
}

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w360dp-h900dp-xhdpi")
class Phone360ContentStatesShots : ContentStatesShots() { override val form = "p360" }

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w600dp-h1000dp-mdpi")
class Sw600PortraitContentStatesShots : ContentStatesShots() { override val form = "sw600p" }

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w1024dp-h700dp-mdpi")
class Sw600LandContentStatesShots : ContentStatesShots() { override val form = "sw600l" }

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w840dp-h1280dp-mdpi")
class Sw840PortraitContentStatesShots : ContentStatesShots() { override val form = "sw840p" }

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w1280dp-h800dp-mdpi")
class Sw840LandContentStatesShots : ContentStatesShots() { override val form = "sw840l" }

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w420dp-h640dp-xhdpi")
class FloatingContentStatesShots : ContentStatesShots() { override val form = "float" }

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w360dp-h2300dp-xhdpi")
class Font13ContentStatesShots : ContentStatesShots() {
    override val form = "p360-f13"
    @Before fun fontScale() = RuntimeEnvironment.setFontScale(1.3f)
}

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w360dp-h2000dp-xhdpi")
class Font20ContentStatesShots : ContentStatesShots() {
    override val form = "p360-f20"
    @Before fun fontScale() = RuntimeEnvironment.setFontScale(2.0f)
}

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w360dp-h1000dp-xhdpi")
class RtlContentStatesShots : ContentStatesShots() { override val form = "rtl"; override val rtl = true }

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w360dp-h1000dp-xhdpi")
class HighContrastContentStatesShots : ContentStatesShots() { override val form = "hc"; override val highContrast = true }

// The existing Files and Notes/Terminals shot sets, in more windows and the high-contrast palettes.
@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w360dp-h1700dp-xhdpi")
class HighContrastFilesShots : FilesRedesignShots() { override val form = "hc"; override val highContrast = true }

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w360dp-h1700dp-xhdpi")
class HighContrastNtShots : NotesTerminalsShots() { override val form = "hc"; override val highContrast = true }

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w600dp-h1000dp-mdpi")
class Sw600PortraitFilesShots : FilesRedesignShots() { override val form = "sw600p" }

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w1280dp-h800dp-mdpi")
class Sw840LandFilesShots : FilesRedesignShots() { override val form = "sw840l" }

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w1280dp-h800dp-mdpi")
class Sw840LandNtShots : NotesTerminalsShots() { override val form = "sw840l" }

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w600dp-h1000dp-mdpi")
class Sw600PortraitNtShots : NotesTerminalsShots() { override val form = "sw600p" }
