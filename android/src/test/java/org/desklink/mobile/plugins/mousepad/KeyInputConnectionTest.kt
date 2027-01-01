/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.plugins.mousepad

import android.app.Activity
import android.content.Context
import android.view.KeyCharacterMap
import android.view.KeyEvent
import android.view.inputmethod.EditorInfo
import android.view.inputmethod.InputConnection
import android.view.inputmethod.InputMethodManager
import androidx.test.core.app.ApplicationProvider
import io.mockk.every
import io.mockk.mockk
import org.desklink.mobile.NetworkPacket
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.Robolectric
import org.robolectric.RobolectricTestRunner
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config

/** Replays what keyboards send into the remote-control key view and asserts the exact packets for the desk. */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
class KeyInputConnectionTest {
    private lateinit var view: KeyListenerView
    private lateinit var ic: InputConnection
    private val mods = StickyModifiers()
    private val packets = mutableListOf<NetworkPacket>()

    @Before fun setUp() {
        val activity = Robolectric.buildActivity(Activity::class.java).setup().get()
        view = KeyListenerView(activity, null)
        view.setDeviceId("d")
        view.setStickyModifiers(mods)
        view.setPacketSink { packets += it }
        ic = view.onCreateInputConnection(EditorInfo())
    }

    /** "a" for text, "BS" for Backspace, "ctrl+c" for a shortcut, "#25" for a special key. */
    private fun sent(): List<String> = packets.map { p ->
        val mod = listOf("ctrl", "alt", "shift", "super").filter { p.getBoolean(it, false) }
        val what = when {
            p.has("specialKey") -> if (p.getInt("specialKey") == 1) "BS" else "#" + p.getInt("specialKey")
            else -> p.getString("key")
        }
        (mod + what).joinToString("+")
    }

    @Test fun perLetterComposingSendsEachLetterAtOnce() {
        for (w in listOf("a", "ab", "abc")) ic.setComposingText(w, 1)
        assertEquals(listOf("a", "b", "c"), sent())
    }

    @Test fun committingTheComposedWordSendsNothingAgain() {
        for (w in listOf("a", "ab", "abc")) ic.setComposingText(w, 1)
        ic.commitText("abc", 1)
        ic.finishComposingText()
        assertEquals(listOf("a", "b", "c"), sent())
    }

    @Test fun reComposingTheSameWordSendsNothing() {
        ic.commitText("abc", 1)
        packets.clear()
        ic.setComposingRegion(0, 3)
        ic.setComposingText("abc", 1)
        ic.finishComposingText()
        assertEquals(emptyList<String>(), sent())
    }

    @Test fun reopeningAWordAfterSpaceAndBackspaceSendsOnlyTheNewLetter() {
        ic.commitText("abc", 1)
        ic.commitText(" ", 1)
        packets.clear()
        ic.deleteSurroundingText(1, 0)
        ic.setComposingRegion(0, 3)
        ic.setComposingText("abcd", 1)
        assertEquals(listOf("BS", "d"), sent())
    }

    @Test fun aSuggestionReplacesTheTailOfTheWord() {
        ic.setComposingText("hel", 1)
        packets.clear()
        ic.setComposingText("hello ", 1)
        assertEquals(listOf("lo "), sent())
    }

    @Test fun aCorrectionBacksUpOverTheChangedLetters() {
        ic.setComposingText("teh", 1)
        packets.clear()
        ic.setComposingText("the", 1)
        assertEquals(listOf("BS", "BS", "he"), sent())
    }

    @Test fun aVoicePhraseArrivesExactlyOnce() {
        for (w in listOf("hello w", "hello wor", "hello world")) ic.setComposingText(w, 1)
        ic.commitText("hello world", 1)
        assertEquals("hello world", packets.joinToString("") { it.getString("key") })
    }

    @Test fun deletingMoreThanTheMirrorHoldsStillSendsEveryBackspace() {
        ic.deleteSurroundingText(2, 0)
        assertEquals(listOf("BS", "BS"), sent())
        packets.clear()
        ic.commitText("x", 1)
        ic.deleteSurroundingText(3, 0)
        assertEquals(listOf("x", "BS", "BS", "BS"), sent())
    }

    @Test fun enterStartsTheMirrorOver() {
        ic.commitText("ls\n", 1)
        assertEquals("", ic.getTextBeforeCursor(10, 0).toString())
        packets.clear()
        ic.setComposingText("x", 1)
        assertEquals(listOf("x"), sent())
    }

    @Test fun theMirrorIsTrimmedWhenItGrowsLong() {
        ic.commitText("a".repeat(210), 1)
        assertEquals("", ic.getTextBeforeCursor(10, 0).toString())
    }

    @Test fun anEmojiIsNeverSplitWhenAWordIsReplaced() {
        ic.setComposingText("a😀", 1)
        packets.clear()
        ic.setComposingText("a😁", 1)
        assertEquals(listOf("BS", "😁"), sent())
    }

    @Test fun aLatchedCtrlThenCSendsCtrlCAtOnceAndReleases() {
        mods.tap(Mod.CTRL, 0)
        ic.setComposingText("c", 1)
        assertEquals(listOf("ctrl+c"), sent())
        assertFalse(mods.ctrl)
        ic.setComposingText("ca", 1)
        assertEquals(listOf("ctrl+c", "a"), sent())
    }

    @Test fun aLatchedShiftAddsShift() {
        mods.tap(Mod.SHIFT, 0)
        ic.commitText("a", 1)
        assertEquals(listOf("shift+a"), sent())
    }

    @Test fun lockedAltStaysAcrossTwoTabPresses() {
        mods.hold(Mod.ALT)
        view.sendSpecial(2)
        view.sendSpecial(2)
        assertEquals(listOf("alt+#2", "alt+#2"), sent())
        assertTrue(mods.alt)
        mods.hold(Mod.ALT)
        view.sendSpecial(2)
        assertEquals("#2", sent().last())
    }

    @Test fun aModifierLatchedAndHeldByTheKeyboardCombine() {
        mods.tap(Mod.CTRL, 0)
        mods.tap(Mod.SHIFT, 0)
        view.sendSpecial(25) // F5
        assertEquals(listOf("ctrl+shift+#25"), sent())
    }

    @Test fun aHardwareShiftOnItsOwnSendsNothingAndALetterKeepsItsModifiers() {
        // Hardware keys go out on key-down (a held key repeats); the key-up only consumes.
        assertTrue(view.onKeyDown(KeyEvent.KEYCODE_SHIFT_LEFT, KeyEvent(KeyEvent.ACTION_DOWN, KeyEvent.KEYCODE_SHIFT_LEFT)))
        assertEquals(emptyList<String>(), sent())
        mods.tap(Mod.ALT, 0)
        val ev = KeyEvent(0, 0, KeyEvent.ACTION_DOWN, KeyEvent.KEYCODE_T, 0, KeyEvent.META_CTRL_ON)
        view.onKeyDown(KeyEvent.KEYCODE_T, ev)
        assertTrue(view.onKeyUp(KeyEvent.KEYCODE_T, KeyEvent(KeyEvent.ACTION_UP, KeyEvent.KEYCODE_T)))
        assertEquals(listOf("ctrl+alt+t"), sent())
    }

    @Test fun inputOffSendsNothing() {
        view.setInputEnabled(false)
        ic.commitText("abc", 1)
        assertEquals(emptyList<String>(), sent())
    }

    @Test fun noPasswordInputType() {
        val ei = EditorInfo()
        view.onCreateInputConnection(ei)
        assertEquals(0, ei.inputType and android.text.InputType.TYPE_TEXT_VARIATION_PASSWORD)
    }

    /** The owner's report: the keyboard came up for no reason. Nothing the view does may ask for it. */
    @Test fun focusTypingAndResettingNeverOpenTheKeyboard() {
        val imm = view.context.getSystemService(Context.INPUT_METHOD_SERVICE) as InputMethodManager
        val activity = view.context as Activity
        activity.setContentView(view)
        view.requestFocus()
        view.resetTextMirror()
        ic.commitText("x", 1)
        ic.commitText("\n", 1)
        assertFalse(shadowOf(imm).isSoftInputVisible)
        // A tap, a resume and a recreate are not requests either.
        view.dispatchTouchEvent(android.view.MotionEvent.obtain(0, 0, android.view.MotionEvent.ACTION_DOWN, 1f, 1f, 0))
        val c = Robolectric.buildActivity(Activity::class.java).setup().pause().resume().get()
        assertFalse(shadowOf(c.getSystemService(Context.INPUT_METHOD_SERVICE) as InputMethodManager).isSoftInputVisible)
    }

    @Test fun theRemoteScreenOpensTheKeyboardFromItsButtonAndFromATextFieldOnly() {
        val src = java.io.File("src/main/java/org/desklink/mobile/plugins/mousepad/MousePadActivity.kt").readText()
        // setKeyboardShown(true) has two ways in: the button's toggle and the other side's text focus. Never a tap or a resume.
        assertEquals(1, Regex("""setKeyboardShown\(!keyboardVisible\(\)\)""").findAll(src).count())
        assertFalse(Regex("""setKeyboardShown\(true\)""").containsMatchIn(src))
        assertEquals("a focused text field raises it", 1, Regex("""keyboardForTextFocus\(textFocus, input\)""").findAll(src).count())
        val manifest = java.io.File("src/main/AndroidManifest.xml").readText()
        assertFalse(manifest.substringAfter("MousePadActivity").substringBefore("</activity>").contains("stateVisible"))
        assertFalse(manifest.substringAfter("MousePadActivity").substringBefore("</activity>").contains("stateAlwaysVisible"))
    }

    @Test fun theVolumeKeysStayThePhonesAndNothingIsSentForThem() {
        for (key in listOf(KeyEvent.KEYCODE_VOLUME_UP, KeyEvent.KEYCODE_VOLUME_DOWN, KeyEvent.KEYCODE_BACK)) {
            assertFalse(view.onKeyDown(key, KeyEvent(KeyEvent.ACTION_DOWN, key)))
            assertFalse(view.onKeyUp(key, KeyEvent(KeyEvent.ACTION_UP, key)))
        }
        assertEquals(0, packets.size)
    }

    /** A key of a physical keyboard: [plain] by itself, [altGr] with right Alt. */
    private fun hardware(plain: Int, altGr: Int, meta: Int): KeyEvent = mockk(relaxed = true) {
        every { metaState } returns meta
        every { isAltPressed } returns (meta and KeyEvent.META_ALT_ON != 0)
        every { displayLabel } returns 'Q'
        every { getUnicodeChar(any()) } answers { if (firstArg<Int>() and KeyEvent.META_ALT_ON != 0) altGr else plain }
        every { unicodeChar } returns (if (meta and KeyEvent.META_ALT_ON != 0) altGr else plain)
    }

    @Test fun altGrSendsItsCharacterAndAnAltThatMakesNoneStaysAlt() {
        val right = KeyEvent.META_ALT_ON or KeyEvent.META_ALT_RIGHT_ON
        val left = KeyEvent.META_ALT_ON or KeyEvent.META_ALT_LEFT_ON
        view.onKeyDown(KeyEvent.KEYCODE_Q, hardware('q'.code, '@'.code, right))
        view.onKeyDown(KeyEvent.KEYCODE_Q, hardware('q'.code, 'q'.code, right))
        view.onKeyDown(KeyEvent.KEYCODE_Q, hardware('q'.code, 0, right))
        view.onKeyDown(KeyEvent.KEYCODE_Q, hardware('q'.code, '@'.code, left))
        assertEquals(listOf("@", "alt+q", "alt+q", "alt+q"), sent())
    }

    @Test fun aDeadKeyWaitsForItsLetter() {
        val acute = 0xB4 or KeyCharacterMap.COMBINING_ACCENT
        val keys = HardwareKeys()
        fun typed(vararg unicode: Int) = unicode.map(keys::compose)
        assertEquals(listOf(null, "é", "e"), typed(acute, 'e'.code, 'e'.code))
        assertEquals("twice, or with a space: the accent itself", listOf(null, "´", null, "´"), typed(acute, acute, acute, ' '.code))
        assertEquals("no such letter: both", listOf(null, "´1"), typed(acute, '1'.code))
        assertEquals(null, keys.compose(acute))
        keys.clear()
        assertEquals("e", keys.compose('e'.code))
    }
}
