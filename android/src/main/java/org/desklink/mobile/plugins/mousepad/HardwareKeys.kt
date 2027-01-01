/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.plugins.mousepad

import android.view.KeyCharacterMap
import android.view.KeyEvent

/** What a physical keyboard types with AltGr and with dead keys (an accent, then its letter). One per view: it holds the accent. */
class HardwareKeys {
    private var accent = 0

    /** Another key came between: the accent is let go. */
    fun clear() { accent = 0 }

    /** The text for [unicode] (as `getUnicodeChar` gives it), with the accent held before it; null while an accent waits for its letter. */
    fun compose(unicode: Int): String? {
        val held = accent
        accent = 0
        val typed = unicode and KeyCharacterMap.COMBINING_ACCENT_MASK
        if (held == 0) {
            if (unicode and KeyCharacterMap.COMBINING_ACCENT == 0) return text(typed)
            accent = typed
            return null
        }
        // Twice, or with a space: the accent by itself.
        if (typed == held || typed == ' '.code) return text(held)
        val both = KeyCharacterMap.getDeadChar(held, typed)
        return if (both != 0) text(both) else text(held) + text(typed)
    }

    companion object {
        /** The character AltGr (right Alt) makes of this key, as `getUnicodeChar` gives it; 0 when Alt is a plain Alt here. */
        @JvmStatic
        fun altGr(event: KeyEvent): Int {
            val meta = event.metaState
            if (meta and KeyEvent.META_ALT_RIGHT_ON == 0 || meta and KeyEvent.META_ALT_LEFT_ON != 0) return 0
            if (event.isCtrlPressed || event.isMetaPressed) return 0
            return altGrCharacter(event.getUnicodeChar(meta), event.getUnicodeChar(meta and KeyEvent.META_ALT_MASK.inv()))
        }

        /** [with] when it is another character than the key types [without] right Alt. */
        internal fun altGrCharacter(with: Int, without: Int): Int = if (with != without) with else 0

        private fun text(codePoint: Int) = String(Character.toChars(codePoint))
    }
}
