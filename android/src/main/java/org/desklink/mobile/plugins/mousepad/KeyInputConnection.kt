/*
 * SPDX-FileCopyrightText: 2015 David Edmundson <kde@davidedmundson.co.uk>
 *
 * SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only OR LicenseRef-KDE-Accepted-GPL
*/
package org.desklink.mobile.plugins.mousepad

import android.view.KeyEvent
import android.view.inputmethod.BaseInputConnection

/**
 * Text from the phone keyboard, forwarded to the remote desktop as it is typed.
 *
 * The connection is a faithful mirror: the keyboard's edits (compose, commit, replace, delete) land in a real
 * [android.text.Editable], so what `getTextBeforeCursor` says is what the keyboard last wrote, and it does not
 * resend or re-compose words it believes are there. After every edit the text before and after is compared and
 * only the difference leaves for the desktop: one Backspace per removed character, then the new tail. A letter
 * therefore arrives when it is typed (so Ctrl, then "c" is Ctrl+C at once), a finished or re-opened word sends
 * nothing again, and a voice phrase composed and then committed arrives exactly once.
 *
 * The mirror is kept short: Enter and a key from the key row start it over ([reset]).
 */
internal class KeyInputConnection(private val view: KeyListenerView, fullEditor: Boolean) :
    BaseInputConnection(view, fullEditor) {

    private val buf: android.text.Editable get() = editable!!

    private inline fun mirrored(edit: () -> Boolean): Boolean {
        val before = buf.toString()
        val ok = edit()
        send(before, buf.toString())
        return ok
    }

    private fun send(before: String, after: String) {
        var prefix = 0
        val max = minOf(before.length, after.length)
        while (prefix < max && before[prefix] == after[prefix]) prefix++
        // Never split a surrogate pair: back off to its start.
        if (prefix > 0 && Character.isHighSurrogate(before[prefix - 1]) && !(prefix == before.length && prefix == after.length)) prefix--
        val removed = before.codePointCount(prefix, before.length)
        repeat(removed) { view.sendSpecial(SPECIAL_BACKSPACE) }
        val tail = after.substring(prefix)
        if (tail.isNotEmpty()) view.sendChars(tail)
        if (tail.contains('\n') || after.length > MAX_MIRROR) reset(restart = true)
    }

    override fun commitText(text: CharSequence, newCursorPosition: Int) = mirrored { super.commitText(text, newCursorPosition) }

    override fun setComposingText(text: CharSequence, newCursorPosition: Int) = mirrored { super.setComposingText(text, newCursorPosition) }

    override fun finishComposingText() = mirrored { super.finishComposingText() }

    override fun setComposingRegion(start: Int, end: Int) = mirrored { super.setComposingRegion(start, end) }

    override fun deleteSurroundingText(beforeLength: Int, afterLength: Int): Boolean {
        val text = buf
        val cursor = android.text.Selection.getSelectionStart(text).coerceAtLeast(0)
        val have = minOf(beforeLength, cursor)
        val deleted = text.subSequence(cursor - have, cursor).toString().let { it.codePointCount(0, it.length) }
        // The keyboard may know text the mirror lost: what it asks for is sent, not what we hold.
        val extra = (beforeLength - have).coerceAtLeast(0)
        val ok = super.deleteSurroundingText(beforeLength, afterLength)
        repeat(deleted + extra) { view.sendSpecial(SPECIAL_BACKSPACE) }
        repeat(afterLength) { view.sendSpecial(SPECIAL_DELETE) }
        return ok
    }

    override fun deleteSurroundingTextInCodePoints(beforeLength: Int, afterLength: Int): Boolean {
        val text = buf
        val ok = super.deleteSurroundingTextInCodePoints(beforeLength, afterLength)
        repeat(beforeLength) { view.sendSpecial(SPECIAL_BACKSPACE) }
        repeat(afterLength) { view.sendSpecial(SPECIAL_DELETE) }
        return ok
    }

    /** A key event from the keyboard goes out through the view; the mirror follows it. */
    override fun sendKeyEvent(event: KeyEvent): Boolean {
        if (event.action == KeyEvent.ACTION_DOWN) {
            when (event.keyCode) {
                KeyEvent.KEYCODE_DEL -> {
                    val at = android.text.Selection.getSelectionStart(buf)
                    if (at > 0) buf.delete(at - Character.charCount(Character.codePointBefore(buf, at)), at)
                }
                KeyEvent.KEYCODE_ENTER -> buf.clear()
            }
        }
        return super.sendKeyEvent(event)
    }

    /** The mirror starts over; the keyboard is told only while it is on screen (never to open it). */
    @JvmOverloads
    fun reset(restart: Boolean = true) {
        if (buf.isEmpty()) return
        buf.clear()
        if (restart) view.restartKeyboardIfShown()
    }

    private companion object {
        const val MAX_MIRROR = 200
        const val SPECIAL_BACKSPACE = 1
        const val SPECIAL_DELETE = 13
    }
}
