/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.ui.shots

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.runtime.Composable
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.unit.dp
import androidx.compose.ui.viewinterop.AndroidView
import org.desklink.mobile.plugins.notes.NotesActivity
import org.desklink.mobile.plugins.notes.NotesStore
import org.desklink.mobile.plugins.notes.NotesUi
import org.desklink.mobile.plugins.notes.Shelf
import org.desklink.mobile.plugins.terminal.ComposeBar
import org.desklink.mobile.plugins.terminal.KeyBar
import org.desklink.mobile.plugins.terminal.NewTerminalSheetBody
import org.desklink.mobile.plugins.terminal.SessionChips
import org.desklink.mobile.plugins.terminal.Sticky
import org.desklink.mobile.plugins.terminal.TerminalHeader
import org.desklink.mobile.plugins.terminal.TerminalScreen
import org.desklink.mobile.plugins.terminal.TerminalView
import org.desklink.mobile.ui.compose.components.SessionPreview
import org.desklink.mobile.ui.compose.screen.tabs.NotesTab
import org.desklink.mobile.ui.compose.screen.tabs.TerminalsActions
import org.desklink.mobile.ui.compose.screen.tabs.TerminalsContent
import org.desklink.mobile.ui.compose.screen.tabs.TerminalsPanel
import org.desklink.mobile.webrtc.terminal.TerminalClientState
import org.desklink.mobile.webrtc.terminal.TerminalLinkState
import org.desklink.mobile.webrtc.terminal.TerminalSessionState
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/**
 * The Notes and Terminals slice of the redesign: Notes (list, search without a match, empty, snippets, clipboard, the editor and its
 * notices) and Terminals (list, empty, off, locked, gate, loading, disconnected, failed, unavailable, the New terminal sheet and the
 * terminal screen). Review only: every shot is checked for 48 dp targets and for words cut mid-way.
 */
abstract class NotesTerminalsShots : ShotTest() {
    private val desk = "manas-82xf"
    private val ctx get() = compose.activity

    private fun clearStore() = NotesStore.with(ctx) { s -> s.notes.clear(); s.snippets.clear(); Unit to true }
    private fun seedNotes() {
        clearStore()
        NotesStore.newNote(ctx, "Release 0.3 checklist", "- [x] Tag the build\n- [x] Update the changelog\n- [ ] Ship to the beta\n- [ ] Tell the team")
        NotesStore.newNote(ctx, "Quiz prep", "Chapters 4 to 7, then the practice paper. Ask about the viva date.")
        NotesStore.newNote(ctx, "Groceries", "Milk, eggs, rice, tomatoes, coffee")
        NotesStore.newNote(ctx, "Wi-Fi at the flat", "Network name and the long password")
        NotesStore.newNote(ctx, "", "A note with no title starts with this line and goes on and on about nothing in particular.")
        NotesStore.newNote(ctx, "Demo order", "Phone screen first, then Glide, then files")?.let { id -> NotesStore.editNote(ctx, id) { it.copy(pinned = true) } }
    }
    private fun seedSnippets() {
        clearStore()
        NotesStore.pin(ctx, "git push origin main")
        NotesStore.pin(ctx, "ssh deploy@staging.example.net -p 2222")
        NotesStore.pin(ctx, "cargo test -- --nocapture")
    }

    private fun notesTab(on: Boolean = true, segment: Int = 0) = @Composable {
        NotesTab(
            remember { NotesUi(ctx, mutableStateOf(null)) }, ctx, desk, clipboardOn = on, onClipboard = {}, onSendClipboard = {}, onMessage = {},
            segmentRequest = segment.takeIf { it != 0 },
        )
    }

    @Test fun notesList() { seedNotes(); shoot("n-list", notesTab()) }
    @Test fun notesEmpty() { clearStore(); shoot("n-empty", notesTab()) }
    @Test fun notesSnippets() { seedSnippets(); shoot("n-snippets", notesTab(segment = 1)) }
    @Test fun notesSnippetsEmpty() { clearStore(); shoot("n-snippets-empty", notesTab(segment = 1)) }
    @Test fun notesClipboard() { clearStore(); shoot("n-clipboard", notesTab(segment = 2)) }
    @Test fun notesClipboardOff() { clearStore(); shoot("n-clipboard-off", notesTab(on = false, segment = 2)) }
    @Test fun notesFull() {
        clearStore()
        NotesStore.with(ctx) { s ->
            repeat(Shelf.MAX_NOTES) { i -> s.notes["n$i"] = org.desklink.mobile.plugins.notes.Note("n$i", "Note $i", "body $i", created = 1000L + i, modified = 1000L + i) }
            Unit to true
        }
        shoot("n-full", notesTab())
        clearStore()
    }

    @Test fun notesTidy() {
        clearStore()
        NotesStore.with(ctx) { s ->
            s.notes["p1"] = org.desklink.mobile.plugins.notes.Note("p1", "Plan", "Version one", created = 1000L, modified = 2000L)
            s.notes["p1~1500"] = org.desklink.mobile.plugins.notes.Note("p1~1500", "Plan (conflicted copy)", "Version two, typed on the computer", created = 1000L, modified = 1500L)
            Unit to true
        }
        shoot("n-tidy", notesTab())
        clearStore()
    }

    private fun editor(id: String?) = @Composable { remember { NotesUi(ctx, mutableStateOf(id)) }.Editor(id ?: NotesActivity.NEW) {} }
    @Test fun editorNote() {
        clearStore()
        val id = NotesStore.newNote(ctx, "Quiz prep", "Chapters 4 to 7, then the practice paper.\n\n- [x] Read chapter 4\n- [ ] Past paper 2019\n\nAsk about the viva date.")!!
        shoot("n-editor", editor(id))
    }
    @Test fun editorNew() { clearStore(); shoot("n-editor-new", editor(null)) }
    @Test fun editorTooLong() {
        clearStore()
        val id = NotesStore.newNote(ctx, "Too long", "short")!!
        org.desklink.mobile.plugins.notes.NoteDrafts.put(id, org.desklink.mobile.plugins.notes.NoteDrafts.Draft("Too long", "word ".repeat(5000), false, NotesStore.note(ctx, id)!!.modified))
        shoot("n-editor-toolong", editor(id))
    }

    // ---- Terminals ----------------------------------------------------------------------------------------------
    private fun session(id: String, title: String, cwd: String? = null, attached: Boolean = false, exit: Long? = null, gone: Boolean = false, elsewhere: Boolean = false) =
        TerminalSessionState(id, title, 24, 80, exit, attached, attached, gone, attachedElsewhere = elsewhere, cwd = cwd, shell = "zsh")

    private val connected = TerminalClientState(link = TerminalLinkState.CONNECTED, listLoaded = true, launchers = listOf("claude", "codex"), folders = listOf("~", "~/code", "~/Documents/phone_connect"))
    private val sessions = listOf(
        session("s1", "", cwd = "~/phone_connect", attached = true),
        session("s2", "", cwd = "~/code/desklink", elsewhere = true),
        session("s3", "claude", cwd = "~", attached = true),
        session("s4", "", cwd = "~", exit = 1),
    )
    private val previews = mapOf(
        "s1" to SessionPreview("s1", "Shell", ">_", true, listOf("Finished test profile in 41.2s", "test result: ok. 1981 passed; 0 failed"), "80×24"),
        "s2" to SessionPreview("s2", "Build", ">_", true, listOf("Compiling desklink v0.3.0", "BUILD SUCCESSFUL in 2m 41s"), "80×24"),
        "s3" to SessionPreview("s3", "Claude Code", "CC", true, listOf("Do you want to proceed?", "❯ 1. Yes"), "80×24", waiting = true),
    )
    private fun terms(panel: TerminalsPanel, state: TerminalClientState, previews: Map<String, SessionPreview> = emptyMap(), labels: Map<String, String> = emptyMap(), busy: Boolean = false) =
        @Composable { TerminalsContent(desk, panel, state, previews, labels, TerminalsActions(askable = panel == TerminalsPanel.NOT_ALLOWED), busy = busy) }

    @Test fun termsList() = shoot("t-list", terms(TerminalsPanel.LIST, connected.copy(sessions = sessions), previews, mapOf("s1" to "Shell", "s2" to "Build")))
    @Test fun termsEmpty() = shoot("t-empty", terms(TerminalsPanel.LIST, connected))
    @Test fun termsOff() = shoot("t-off", terms(TerminalsPanel.NOT_ALLOWED, connected.copy(notAllowed = true)))
    @Test fun termsLocked() = shoot("t-locked", terms(TerminalsPanel.LOCKED, connected.copy(passwordNeeded = org.desklink.mobile.webrtc.SessionPasswordDenial.Required)))
    @Test fun termsGate() = shoot("t-gate", terms(TerminalsPanel.GATE, connected))
    @Test fun termsLoading() = shoot("t-loading", terms(TerminalsPanel.LOADING, TerminalClientState()))
    @Test fun termsDisconnected() = shoot("t-disconnected", terms(TerminalsPanel.DISCONNECTED, TerminalClientState()))
    @Test fun termsFailed() = shoot("t-failed", terms(TerminalsPanel.LOAD_FAILED, connected.copy(listLoaded = false)))
    @Test fun termsUnavailable() = shoot("t-unavailable", terms(TerminalsPanel.UNAVAILABLE, TerminalClientState()))
    @Test fun termsReconnecting() = shoot("t-reconnecting", terms(TerminalsPanel.LIST, connected.copy(link = TerminalLinkState.DISCONNECTED, sessions = sessions.take(2)), previews))
    @Test fun newTerminalSheet() = shoot("t-newterm") {
        androidx.compose.foundation.layout.Box(Modifier.fillMaxSize().background(org.desklink.mobile.ui.compose.tokens.surface2)) { NewTerminalSheetBody(desk, connected.folders) { _, _ -> } }
    }

    /** The terminal screen's own pieces on the terminal black, as the activity lays them out (session, ended, needs link). */
    private fun screenOf(rows: Int, cols: Int, text: String): TerminalScreen = TerminalScreen(rows, cols, reply = {}).also { it.write(text.toByteArray()) }

    private fun terminalScreen(ended: Boolean = false, composing: Boolean = false, ctrl: Sticky = Sticky.OFF, reconnecting: Boolean = false) = @Composable {
        val screen = remember {
            screenOf(24, 40, "\u001b[32mmanas@manas-82xf\u001b[0m \u001b[34m~/phone_connect\u001b[0m \$ cargo test\r\n   Compiling desklink v0.3.0\r\n    Finished test profile in 41.2s\r\nrunning 1981 tests\r\ntest webrtc::handover::resumes ... \u001b[32mok\u001b[0m\r\ntest file_lane::falls_back ... \u001b[32mok\u001b[0m\r\n\r\ntest result: \u001b[32mok\u001b[0m. 1981 passed; 0 failed\r\n\u001b[32mmanas@manas-82xf\u001b[0m \u001b[34m~/phone_connect\u001b[0m \$ ")
        }
        val state = TerminalClientState(link = if (reconnecting) TerminalLinkState.DISCONNECTED else TerminalLinkState.CONNECTED, listLoaded = true, sessions = sessions.take(3))
        // A phone-high screen, not the tall page the other shots use.
        androidx.compose.foundation.layout.Box(Modifier.fillMaxWidth().height(780.dp).background(androidx.compose.ui.graphics.Color(0xFF0E0F11))) {
            Column(Modifier.fillMaxSize()) {
                TerminalHeader(
                    "Shell", listOf("~/phone_connect", desk, "9 ms"), if (ended) "Exited (1)" else if (reconnecting) "Reconnecting…" else null, "40×24", "Back to terminals", {},
                ) {}
                SessionChips(state, "s1", { it.cwd ?: it.title }, {}, {})
                AndroidView(modifier = Modifier.weight(1f).fillMaxWidth().clipToBounds().background(androidx.compose.ui.graphics.Color(0xFF0E0F11)).padding(horizontal = 8.dp), factory = { c ->
                    TerminalView(c, object : TerminalView.Host {
                        override fun send(bytes: ByteArray) = Unit
                        override fun takeModifiers() = TerminalView.Modifiers(false, false)
                        override fun onGridChanged(rows: Int, cols: Int) = Unit
                        override fun onTap() = Unit
                        override fun onFontSizeChanged(sizePx: Int) = Unit
                        override fun onLinkTapped(url: String) = Unit
                    }).also { it.attach(screen) }
                })
                if (composing) ComposeBar("git status", {}, true) {}
                KeyBar(ctrl, Sticky.OFF, false, composing, {}, {}, {}, {}, {}, {}, { {} }, {}, {}, {}, {}, {})
            }
        }
    }
    @Test fun terminalSession() = shoot("t-session", terminalScreen())
    @Test fun terminalSessionCompose() = shoot("t-session-compose", terminalScreen(composing = true, ctrl = Sticky.ARMED))
    @Test fun terminalEnded() = shoot("t-ended", terminalScreen(ended = true))
    @Test fun terminalReconnecting() = shoot("t-reconnecting-screen", terminalScreen(reconnecting = true))
}

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w412dp-h1700dp-xxhdpi")
class Phone412NtShots : NotesTerminalsShots() { override val form = "p412" }

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w360dp-h1700dp-xhdpi")
class Phone360NtShots : NotesTerminalsShots() { override val form = "p360" }

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w360dp-h2300dp-xhdpi")
class Phone360Font13NtShots : NotesTerminalsShots() {
    override val form = "p360-f13"
    @Before fun fontScale() = RuntimeEnvironment.setFontScale(1.3f)
}

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w360dp-h3400dp-xhdpi")
class Phone360Font20NtShots : NotesTerminalsShots() {
    override val form = "p360-f20"
    @Before fun fontScale() = RuntimeEnvironment.setFontScale(2.0f)
}

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w412dp-h2200dp-xxhdpi")
class Phone412Font13NtShots : NotesTerminalsShots() {
    override val form = "p412-f13"
    @Before fun fontScale() = RuntimeEnvironment.setFontScale(1.3f)
}

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w412dp-h3200dp-xxhdpi")
class Phone412Font20NtShots : NotesTerminalsShots() {
    override val form = "p412-f20"
    @Before fun fontScale() = RuntimeEnvironment.setFontScale(2.0f)
}

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w840dp-h1400dp-xhdpi")
class TabletNtShots : NotesTerminalsShots() { override val form = "tablet" }

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w360dp-h1700dp-xhdpi")
class RtlNtShots : NotesTerminalsShots() {
    override val form = "rtl"
    override val rtl = true
}
