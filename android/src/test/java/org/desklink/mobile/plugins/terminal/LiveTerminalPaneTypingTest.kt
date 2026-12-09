/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.plugins.terminal

import android.view.KeyEvent
import android.view.View
import android.view.ViewGroup
import android.view.inputmethod.EditorInfo
import android.text.InputType
import androidx.activity.ComponentActivity
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.test.ext.junit.runners.AndroidJUnit4
import org.desklink.mobile.ui.compose.DeskLinkFixedTheme
import org.desklink.mobile.webrtc.WebRtcWireBinding
import org.desklink.mobile.webrtc.terminal.*
import org.junit.Assert.*
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.annotation.Config
import java.util.concurrent.Executor

/** Typing through the detail pane's input path ends up as INPUT chunks at the client's sender. */
@RunWith(org.robolectric.RobolectricTestRunner::class)
@org.robolectric.annotation.GraphicsMode(org.robolectric.annotation.GraphicsMode.Mode.NATIVE)
@Config(sdk = [34], qualifiers = "w1280dp-h800dp-xhdpi")
class LiveTerminalPaneTypingTest {
    @get:Rule val compose = createAndroidComposeRule<ComponentActivity>()
    private val wire = WebRtcWireBinding("phone-1", "desktop-1", 7, 1)
    private val host = WebRtcWireBinding("desktop-1", "phone-1", 7, 1)
    private val sent = mutableListOf<Pair<String, ByteArray>>()
    private val client = TerminalClient(
        sender = { type, payload, cb -> sent += type to payload; cb.onSuccess() },
        sinkFactory = { _, r, c, reply -> TerminalScreen(r, c, reply) },
        executor = Executor { it.run() },
    )

    private fun inputs() = sent.filter { it.first == TerminalProtocol.CHUNK_MESSAGE_TYPE }.map { TerminalChunk.decode(it.second) }.filter { it.kind == ChunkKind.INPUT }

    private fun find(v: View): TerminalView? {
        if (v is TerminalView) return v
        if (v is ViewGroup) for (i in 0 until v.childCount) find(v.getChildAt(i))?.let { return it }
        return null
    }

    private fun open(): TerminalView {
        client.onLinkReady(wire)
        client.onControl(wire, TerminalControl.create(TerminalAction.SESSIONS, host).copy(sessions = listOf(TerminalSessionInfo("t1", "bash", 24, 80))).toJson())
        compose.setContent { DeskLinkFixedTheme(compose.activity, true) { LiveTerminalPane(client, "t1") } }
        compose.waitForIdle()
        client.onControl(wire, TerminalControl.create(TerminalAction.ATTACHED, host).copy(terminalId = "t1", offset = 0, rows = 24, cols = 80).toJson())
        return find(compose.activity.window.decorView)!!
    }

    @Test fun softKeyboardTextAndKeysReachTheSession() {
        val view = open()
        val ei = EditorInfo()
        val ic = view.onCreateInputConnection(ei)
        assertEquals(0, ei.inputType and InputType.TYPE_TEXT_VARIATION_PASSWORD)
        ic.commitText("ls", 1)
        ic.commitText("\n", 1)
        assertTrue(view.onKeyDown(KeyEvent.KEYCODE_DEL, KeyEvent(KeyEvent.ACTION_DOWN, KeyEvent.KEYCODE_DEL)))
        assertTrue(view.onKeyDown(KeyEvent.KEYCODE_A, KeyEvent(0, 0, KeyEvent.ACTION_DOWN, KeyEvent.KEYCODE_A, 0, KeyEvent.META_CTRL_ON)))
        val all = inputs().joinToString("") { String(it.data) }
        assertEquals("ls\r\u007f\u0001", all)
    }

    @Test fun aKeyboardThatKeepsTheLastWordComposingStillSendsEveryLetterAtOnce() {
        val view = open()
        val ic = view.onCreateInputConnection(EditorInfo())
        // The tablet's keyboard: each letter is the composing text, nothing is committed until the space.
        for (word in listOf("e", "ec", "ech", "echo")) ic.setComposingText(word, 1)
        assertEquals("echo", inputs().joinToString("") { String(it.data) })
        // The commit of the same word sends nothing twice; the space after it is new.
        ic.commitText("echo", 1)
        ic.commitText(" ", 1)
        ic.setComposingText("hi", 1)
        ic.finishComposingText()
        assertEquals("echo hi", inputs().joinToString("") { String(it.data) })
    }

    @Test fun aCorrectionOfTheComposingWordIsSentAsWhatChanged() {
        val view = open()
        val ic = view.onCreateInputConnection(EditorInfo())
        ic.setComposingText("helo", 1)
        ic.setComposingText("hello", 1)
        ic.commitText("hello", 1)
        // "helo", then Backspace over the "o", then "lo": the shell reads hello.
        assertEquals("helo\u007flo", inputs().joinToString("") { String(it.data) })
    }

    private fun typed() = inputs().joinToString("") { String(it.data) }

    @Test fun aKeyboardReopeningTheLastWordDoesNotSendItAgain() {
        val view = open()
        val ic = view.onCreateInputConnection(EditorInfo())
        // Gboard: "abc", space, Backspace, then the word before the cursor is composing again and "d" extends it.
        ic.setComposingText("abc", 1)
        ic.commitText("abc", 1)
        ic.commitText(" ", 1)
        ic.deleteSurroundingText(1, 0)
        ic.setComposingRegion(0, 3)
        ic.setComposingText("abcd", 1)
        assertEquals("the shell reads abcd, not abcabcd", "abc \u007fd", typed())
    }

    @Test fun aKeyboardResendingItsComposingWordAfterFinishingItSendsNothingTwice() {
        val view = open()
        val ic = view.onCreateInputConnection(EditorInfo())
        ic.setComposingText("abc", 1)
        ic.finishComposingText()
        // Resynchronising: the same word declared composing again and re-sent.
        ic.setComposingRegion(0, 3)
        ic.setComposingText("abc", 1)
        ic.commitText("abc", 1)
        assertEquals("abc", typed())
    }

    @Test fun aSuggestionReplacesTheWordAndBackspaceWithNothingKnownStillDeletes() {
        val view = open()
        val ic = view.onCreateInputConnection(EditorInfo())
        ic.setComposingText("hel", 1)
        ic.commitText("hello ", 1)
        ic.commitText("\n", 1)
        // After Enter the line is new: a keyboard that still deletes is obeyed.
        ic.deleteSurroundingText(1, 0)
        assertEquals("hello \r\u007f", typed())
    }

    @Test fun enterStartsAFreshLineForTheKeyboard() {
        val view = open()
        val ic = view.onCreateInputConnection(EditorInfo())
        ic.commitText("ls", 1)
        assertTrue(view.onKeyDown(KeyEvent.KEYCODE_ENTER, KeyEvent(KeyEvent.ACTION_DOWN, KeyEvent.KEYCODE_ENTER)))
        val ic2 = view.onCreateInputConnection(EditorInfo())
        assertEquals("nothing of the old line is offered to the keyboard", "", ic2.getTextBeforeCursor(10, 0).toString())
        ic2.setComposingText("pwd", 1)
        assertEquals("ls\rpwd", typed())
    }

    @Test fun hardwareKeysThroughTheWindowReachTheSession() {
        val view = open()
        assertTrue("the tap's focus request must succeed", view.requestFocus())
        assertTrue(view.hasFocus())
        compose.activity.dispatchKeyEvent(KeyEvent(KeyEvent.ACTION_DOWN, KeyEvent.KEYCODE_X))
        assertEquals("x", inputs().joinToString("") { String(it.data) })
    }

    @Test fun focusedPaneShot() {
        val view = open()
        client.onChunk(wire, TerminalChunk(ChunkKind.OUTPUT, "t1", 0, "manas@arch-desk:~\$ ls\r\nDocuments  Downloads  notes.txt\r\nmanas@arch-desk:~\$ ".toByteArray()).encode())
        view.requestFocus()
        compose.waitForIdle()
        val v = compose.activity.window.decorView
        val bmp = android.graphics.Bitmap.createBitmap(v.width.coerceAtLeast(1), v.height.coerceAtLeast(1), android.graphics.Bitmap.Config.ARGB_8888)
        v.draw(android.graphics.Canvas(bmp))
        val dir = java.io.File(System.getProperty("desklink.shots") ?: (System.getProperty("user.home") + "/.cache/android-ui/shots")).also { it.mkdirs() }
        java.io.FileOutputStream(java.io.File(dir, "terminal-pane-focused-dark.png")).use { bmp.compress(android.graphics.Bitmap.CompressFormat.PNG, 100, it) }
    }
}
