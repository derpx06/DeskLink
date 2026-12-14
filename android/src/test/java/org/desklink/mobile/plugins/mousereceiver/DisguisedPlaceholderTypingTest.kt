/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.plugins.mousereceiver

import android.view.accessibility.AccessibilityNodeInfo
import org.junit.Assert.assertEquals
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.Shadows.shadowOf

/**
 * WhatsApp's empty message box reports its placeholder "Message" as its text, with no hint flag and no caret (read
 * from the real app, 12-15). Typing into it must not keep that word.
 */
@RunWith(RobolectricTestRunner::class)
class DisguisedPlaceholderTypingTest {
    private fun typed(shown: String, caret: Int, lettersOnScreen: Boolean): String {
        var written = ""
        val node = AccessibilityNodeInfo.obtain().apply {
            className = "android.widget.EditText"
            isEditable = true
            text = shown
            setTextSelection(caret, caret)
            if (lettersOnScreen) availableExtraData = listOf(AccessibilityNodeInfo.EXTRA_DATA_TEXT_CHARACTER_LOCATION_KEY)
            addAction(AccessibilityNodeInfo.ACTION_SET_TEXT)
        }
        shadowOf(node).setOnPerformActionListener { action, arguments ->
            if (action == AccessibilityNodeInfo.ACTION_SET_TEXT) {
                written = arguments.getCharSequence(AccessibilityNodeInfo.ACTION_ARGUMENT_SET_TEXT_CHARSEQUENCE).toString()
            }
            true
        }
        AccessibilityTyping.typeIntoNode(node, "h", 0, ctrl = false, shift = false) { false }
        return written
    }

    @Test
    fun aPlaceholderDisguisedAsTextIsNotKept() {
        assertEquals("h", typed("Message", caret = -1, lettersOnScreen = false))
    }

    @Test
    fun realTextIsKept() {
        assertEquals("Messageh", typed("Message", caret = 7, lettersOnScreen = true))
        assertEquals("abch", typed("abc", caret = -1, lettersOnScreen = true))
        assertEquals("abhc", typed("abc", caret = 2, lettersOnScreen = false))
    }
}
