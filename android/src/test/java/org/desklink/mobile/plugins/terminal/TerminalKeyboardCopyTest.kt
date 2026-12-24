/*
 * SPDX-License-Identifier: GPL-3.0-or-later
 */
package org.desklink.mobile.plugins.terminal

import android.content.ClipboardManager
import android.os.SystemClock
import android.view.KeyEvent
import android.view.MotionEvent
import android.view.View.MeasureSpec
import androidx.activity.ComponentActivity
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.Robolectric
import org.robolectric.RobolectricTestRunner
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode
import java.time.Duration

/** Copy and paste as a hand on a keyboard does it: every key on its own, modifiers included. */
@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [34], qualifiers = "w360dp-h740dp-xxhdpi")
class TerminalKeyboardCopyTest {
    private val sent = StringBuilder()
    private val replies = StringBuilder()
    private val host = object : TerminalView.Host {
        override fun send(bytes: ByteArray) { sent.append(bytes.decodeToString()) }
        override fun takeModifiers() = TerminalView.Modifiers(ctrl = false, alt = false)
        override fun onGridChanged(rows: Int, cols: Int) = Unit
        override fun onTap() = Unit
        override fun onFontSizeChanged(sizePx: Int) = Unit
        override fun onLinkTapped(url: String) = Unit
    }

    @Test
    fun aLongPressedWordIsCopiedAndPastedByTheKeyboard() {
        val activity = Robolectric.buildActivity(ComponentActivity::class.java).setup().get()
        val screen = TerminalScreen(10, 30, reply = { replies.append(it.decodeToString()) })
        screen.write("one second three".toByteArray())
        val view = TerminalView(activity, host)
        activity.setContentView(view)
        view.attach(screen)
        view.measure(MeasureSpec.makeMeasureSpec(1080, MeasureSpec.EXACTLY), MeasureSpec.makeMeasureSpec(1200, MeasureSpec.EXACTLY))
        view.layout(0, 0, 1080, 1200)

        val down = SystemClock.uptimeMillis()
        // About the seventh column of the first row, in the middle of "second".
        val x = view.paddingLeft + 6.5f * cell(view)
        val y = view.paddingTop + 12f
        view.onTouchEvent(MotionEvent.obtain(down, down, MotionEvent.ACTION_DOWN, x, y, 0))
        shadowOf(activity.mainLooper).idleFor(Duration.ofMillis(900))
        view.onTouchEvent(MotionEvent.obtain(down, SystemClock.uptimeMillis(), MotionEvent.ACTION_UP, x, y, 0))

        chord(view, KeyEvent.KEYCODE_C)
        val clipboard = activity.getSystemService(ClipboardManager::class.java)
        assertEquals("second", clipboard.primaryClip?.getItemAt(0)?.text?.toString())
        assertEquals("nothing typed by copying", "", sent.toString())

        chord(view, KeyEvent.KEYCODE_V)
        assertEquals("second", sent.toString())
        assertTrue("typed, not an answer to a program", replies.isEmpty())
    }

    private fun cell(view: TerminalView): Float {
        val field = TerminalView::class.java.getDeclaredField("fontWidth").apply { isAccessible = true }
        return field.getInt(view).toFloat()
    }

    private fun chord(view: TerminalView, key: Int) {
        val now = SystemClock.uptimeMillis()
        fun press(code: Int, meta: Int) = view.onKeyDown(code, KeyEvent(now, now, KeyEvent.ACTION_DOWN, code, 0, meta))
        press(KeyEvent.KEYCODE_CTRL_LEFT, KeyEvent.META_CTRL_ON)
        press(KeyEvent.KEYCODE_SHIFT_LEFT, KeyEvent.META_CTRL_ON or KeyEvent.META_SHIFT_ON)
        press(key, KeyEvent.META_CTRL_ON or KeyEvent.META_SHIFT_ON)
    }
}
